/**
 * engine.js: the in-browser sound for BeatScript programs (site/DESIGN.md, "Engine in the browser").
 *
 *   import { createEngine } from './js/engine.js';
 *   const engine = await createEngine({ context, destination });      // after a user gesture started `context`
 *   const run = new BeatscriptRun();                                         // the page owns the runtime and the clock loop
 *   run.eval(text);
 *   setInterval(() => {
 *     engine.apply(JSON.parse(run.service(JSON.stringify(engine.grid()))));   // grid() is null while nothing plays
 *     light(run.marks());
 *   }, 25);
 *
 * The page owns the `BeatscriptRun`, the loop and the markers; the engine owns the sound. `apply` takes the commands
 * `BeatscriptRun.service()` / `stop()` return (parsed):
 *
 *   {op:'load_net', deck, envelope, tempo?}   a raw-nets share envelope. Prepared in a Worker (a second instance of the engine,
 *                                     so the audio thread never compiles), installed in the worklet a few KB per render
 *                                     quantum, and landed on the next bar (at once when the deck is stopped). tempo: the
 *                                     program's on the bar line it lands on, from a program whose tempo moves.
 *   {op:'play', deck, on}             waits for the loads that came with it (see ORDER); a deck that comes in while another plays
 *                                     does so on the next bar line, not at once (the runtime asks a bar early)
 *   {op:'stop_next', deck}            the deck stops on its next bar line (asked for in its last bar; a `play` off follows once
 *                                     the line has gone by, and finds it stopped)
 *   {op:'sound', deck, role, option}  kit:NAME -> setKit, else setRoleVoice
 *   {op:'call', noun, params}         the registry call: engine-calls.js says which are honoured and which are ignored
 *
 * ORDER. On the desktop `load_net` is synchronous, so `load A, play A, load B, play B` starts both decks together.
 * Here a load takes a while, so: commands for one deck run in order; a `play` waits until every load issued in the same
 * `apply` call has landed (so the two decks start together, not a compile apart); the installs of one `apply` batch
 * start together once all are prepared (so a section's decks land on the same bar line); a newer load for a deck
 * replaces an older one that has not started installing. A load that fails is reported (`on('error')`) and the commands
 * after it run anyway.
 *
 * STOP. When every deck is told to stop, what the worklet said before it heard that is of a program that is over: `grid()` is null
 * until a report says the stop was acted on (`turn`). A program put on at once would otherwise find both decks playing, take
 * them for its own and never start them.
 *
 * The clock. `grid()` is `{deck, beat, bpm, playing:{A,B}}`: the beat of the first deck that plays, counted from the
 * downbeat of its net, advanced against the audio clock between the worklet's reports (every ~25 ms) and shifted back by the
 * output latency, so markers light when the sound is heard. It never runs past the next bar line on its own: the
 * runtime counts bars by what it is told, and a bar line is only told when the worklet has seen it.
 *
 * `wasmUrl` replaces where beatscript_bg.wasm is fetched from (default ../wasm/beatscript_bg.wasm beside this file); `module` is an
 * already compiled WebAssembly.Module of it, which skips the fetch and the compile. The glue the worklet and the Worker
 * import is always ../wasm/beatscript.js.
 */

import { AudioCalls, hashOf } from './audio-deck.js';
import { mapCall, mapSound, isPump, WHEEL_WINDS } from './engine-calls.js';
import { parseMixer } from './mixer-model.js';

const DECKS = ['A', 'B'];
const READY_TIMEOUT_MS = 20000;
const STEP_TIMEOUT_MS = 30000;
const MAX_EXTRAPOLATE_S = 0.25;
const GRID_FRESH_S = 0.5; // a worklet report older than this (on the audio clock) is backlog, not news

/** Whether an item is finished with (it will not install or land anything more). */
const TERMINAL = new Set(['done', 'dropped', 'failed', 'superseded']);

export async function createEngine({ context, destination, wasmUrl, module: compiled, composer = 'worker', installBudget, perf = false, autoMaster = true } = {}) {
    if (!context) throw new Error('createEngine: a context is needed');
    if (!context.audioWorklet) throw new Error('createEngine: this browser has no AudioWorklet');
    const base = new URL('../wasm/', import.meta.url);
    const href = wasmUrl ? new URL(wasmUrl, globalThis.location ? globalThis.location.href : base) : new URL('beatscript_bg.wasm', base);

    // 1. the module: fetched and compiled once, shared with the worklet and the Worker
    let bytes = null;
    const fetchBytes = async () => {
        const res = await fetch(href);
        if (!res.ok) throw new Error(`createEngine: ${href}: HTTP ${res.status}`);
        return res.arrayBuffer();
    };
    let module = compiled; // a WebAssembly.Module the page already has (the page's own BeatscriptRun module) saves a fetch and a compile
    if (!module) {
        bytes = await fetchBytes();
        module = await WebAssembly.compile(bytes);
    }

    // 2. the audio node
    await context.audioWorklet.addModule(new URL('./engine-worklet.js', import.meta.url));
    const options = { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [2], processorOptions: { installBudget, perf: !!perf } };
    // a context may make the node itself (the player's offline render, beatscript-render.js: the processor in this realm, on
    // its own clock); every real AudioContext gets an AudioWorkletNode
    const makeNode = (opts) => (typeof context.createBeatscriptNode === 'function' ? context.createBeatscriptNode('beatscript-engine', opts) : new AudioWorkletNode(context, 'beatscript-engine', opts));
    let node;
    let viaMessage = false;
    try {
        node = makeNode({ ...options, processorOptions: { ...options.processorOptions, module } });
    } catch {
        // a browser that will not clone a Module into a worklet gets the bytes in a message and compiles there
        node = makeNode(options);
        viaMessage = true;
    }
    const gain = context.createGain();
    node.connect(gain);
    gain.connect(destination || context.destination);

    const listeners = new Map();
    const emit = (type, detail) => { for (const fn of listeners.get(type) || []) { try { fn(detail); } catch (e) { console.error(e); } } };

    const stats = { loads: 0, prepareMs: [], installMs: [], installQuanta: [], inline: 0, slow: [] }; // slow: the worklet's ?perf=1 reports
    const keep = (a, v) => { a.push(v); if (a.length > 200) a.shift(); }; // the last 200 of each
    let grid = null; // the worklet's last report: {t, frame, decks, at: performance.now()}
    let mixer = null; // the worklet's last Dj.mixer() (mixer-model.js), null from a wasm without it
    let disposed = false;
    // ---- a recording from this device on a deck (audio-deck.js): nothing here runs for a program that names none
    const audio = new AudioCalls();
    const sending = new Map(); // hash -> what the worklet's answers about it go to
    const held = new Set(); // the hashes the worklet has
    let audioMemory = null; // {samples, engine} in bytes, as it last said
    let stopped = false; // the program was stopped, and no other is on yet
    let servedBeat = null; // the clock as grid() last gave it to the runtime (null: no clock of a recording's)
    let turn = 0; // counts the stops of every deck (STOP, above)
    let heard = 0; // the last of them a report has to be from for the clock to be read from it
    let served = null; // the decks of the report grid() last answered from: what the runtime's next commands go by
    let readyInfo = null;
    const installs = new Map(); // id -> item
    const prepares = new Map(); // id -> item
    let nextId = 1;

    // ---- the worklet's messages
    let resolveReady, rejectReady;
    const ready = new Promise((res, rej) => { resolveReady = res; rejectReady = rej; });
    const readyTimer = setTimeout(() => rejectReady(new Error('createEngine: the worklet did not start')), READY_TIMEOUT_MS);
    node.port.onmessage = (e) => {
        const m = e.data;
        switch (m.type) {
        case 'ready': clearTimeout(readyTimer); readyInfo = m; resolveReady(m); break;
        case 'grid':
            grid = { t: m.t, frame: m.frame, turn: m.turn || 0, decks: m.decks, clock: m.clock || null, at: performance.now() };
            // The audio thread's own report, delivered as an event (not a timer or a frame), so it keeps coming when the page is
            // hidden and its timers and animation frames are throttled. The page services the runtime from it then (background.js).
            // A report that is already old (a page that was frozen and is delivering its backlog) only updates `grid` above: the
            // newest one of the backlog is the one that counts, and the runtime is not walked through every bar it missed.
            if (context.currentTime - m.t < GRID_FRESH_S) emit('grid', grid);
            break;
        case 'installed': case 'install-failed': {
            const item = installs.get(m.id);
            if (!item) break;
            installs.delete(m.id);
            if (m.type === 'installed') {
                item.installMs = performance.now() - item.installAt;
                keep(stats.installMs, item.installMs);
                keep(stats.installQuanta, m.quanta);
                if (m.inline) stats.inline++;
                finish(item, 'done');
                emit('installed', { deck: item.deck, prepareMs: item.prepareMs, installMs: item.installMs, kb: m.kb, quanta: m.quanta, inline: !!m.inline });
            } else {
                finish(item, 'failed');
                emit('error', { message: `load on deck ${item.deck}: ${m.error}` });
            }
            break;
        }
        case 'audioAck': case 'audioFailed': {
            const f = sending.get(m.id);
            if (m.type === 'audioAck') audioMemory = { samples: m.bytes, engine: m.memory };
            if (f) f(m);
            break;
        }
        case 'perf': for (const b of m.slow) keep(stats.slow, b); break;
        case 'mixer': mixer = parseMixer(m.json) || mixer; break;
        case 'warn': emit('warn', { message: m.message }); break;
        case 'error':
            clearTimeout(readyTimer);
            rejectReady(new Error(m.message));
            emit('error', { message: m.message, fatal: true });
            break;
        }
    };
    if (viaMessage) node.port.postMessage({ type: 'wasm', bytes: (bytes || (await fetchBytes())).slice(0) });

    // ---- the composer: a Worker, else this thread, else the audio thread
    const comp = await makeComposer(composer, module, context.sampleRate, (m) => onComposerMessage(m));

    function onComposerMessage(m) {
        if (m.type === 'wound') { wound(m); return; }
        const item = prepares.get(m.id);
        if (!item) return;
        prepares.delete(m.id);
        if (m.type === 'prepared') {
            item.prepareMs = m.ms;
            keep(stats.prepareMs, m.ms);
            item.bytes = m.bytes;
            if (item.state === 'preparing') { item.state = 'prepared'; advance(item.batch); }
        } else if (item.state === 'preparing') {
            finish(item, 'failed');
            emit('error', { message: `compiling the net for deck ${item.deck}: ${m.error}` });
        }
    }

    // ---- the per-deck queues
    const queues = { A: [], B: [] };

    // ---- messages to the worklet. Plays and knobs that one pass of the page sends go in ONE message, so the worklet acts
    // on them in the same render quantum: two `play`s posted one after the other could otherwise land a quantum or more
    // apart (deck B a step behind deck A for the whole song; test/parity caught it). An install goes at once (it carries a
    // transfer), after whatever is waiting, so the order is kept.
    let outbox = [];
    const flush = () => {
        if (!outbox.length || disposed) { outbox = []; return; }
        const msgs = outbox;
        outbox = [];
        node.port.postMessage(msgs.length === 1 ? msgs[0] : { type: 'batch', msgs });
    };
    const send = (msg) => {
        if (!outbox.length) queueMicrotask(flush);
        outbox.push(msg);
    };
    const sendNow = (msg, transfer) => { flush(); node.port.postMessage(msg, transfer); };

    function finish(item, state) {
        clearTimeout(item.timer);
        item.state = state;
        item.bytes = null;
        advance(item.batch);
        pump();
    }

    /** Start the installs of a batch once every load of it that is still alive has been prepared. */
    function advance(batch) {
        const live = batch.loads.filter((l) => !TERMINAL.has(l.state));
        if (!live.length || live.some((l) => l.state !== 'prepared')) return;
        let repump = false;
        for (const item of live) {
            item.state = 'installing';
            item.installAt = performance.now();
            const id = nextId++;
            item.installId = id;
            installs.set(id, item);
            // an older install of this deck the worklet will drop as this one begins
            for (const [oid, other] of installs) {
                if (other !== item && other.deck === item.deck && other.state === 'installing') {
                    installs.delete(oid);
                    clearTimeout(other.timer);
                    other.state = 'superseded';
                    repump = true;
                }
            }
            if (item.inlineText !== undefined) {
                sendNow({ type: 'load_share', id, deck: item.deck, text: item.inlineText, tempo: item.tempo });
            } else {
                sendNow({ type: 'install', id, deck: item.deck, bytes: item.bytes, tempo: item.tempo }, [item.bytes.buffer]);
            }
            item.bytes = null;
            armTimer(item);
        }
        if (repump) pump();
    }

    function armTimer(item) {
        clearTimeout(item.timer);
        item.timer = setTimeout(() => {
            if (!TERMINAL.has(item.state)) {
                if (item.installId) installs.delete(item.installId);
                prepares.delete(item.prepareId);
                finish(item, 'failed');
                emit('error', { message: `load on deck ${item.deck} did not finish in ${STEP_TIMEOUT_MS / 1000} s` });
            }
        }, STEP_TIMEOUT_MS);
    }

    function startPrepare(item) {
        item.state = 'preparing';
        const id = nextId++;
        item.prepareId = id;
        prepares.set(id, item);
        armTimer(item);
        stats.loads++;
        const text = JSON.stringify(item.envelope);
        item.envelope = null;
        if (comp.kind === 'inline') {
            // no composer: the worklet compiles it itself, on the audio thread (it will glitch)
            item.inlineText = text;
            item.state = 'prepared';
            prepares.delete(id);
            advance(item.batch);
        } else {
            comp.prepare(id, item.deck, text);
        }
    }

    function pump() {
        let moved = true;
        while (moved) {
            moved = false;
            for (const deck of DECKS) {
                const q = queues[deck];
                while (q.length) {
                    const it = q[0];
                    if (it.kind === 'load') {
                        if (TERMINAL.has(it.state)) { q.shift(); moved = true; continue; }
                        if (it.state === 'queued') { startPrepare(it); moved = true; }
                        break; // blocked until it lands
                    }
                    // a play waits for the loads that came with it, on either deck (so the decks start together), but not for a load of its own deck that was asked for after it
                    // (a recording's start goes with them on a cold start; one with a beat of its own goes at once)
                    if ((it.kind === 'play' || (it.kind === 'audio' && it.msg.at === null)) && it.batch.loads.some((l) => !TERMINAL.has(l.state) && !(l.deck === it.deck && l.seq > it.seq))) break;
                    q.shift();
                    moved = true;
                    run(it);
                }
            }
        }
    }

    function run(it) {
        if (disposed) return;
        if (it.kind === 'play') {
            // A deck that comes in while another plays does so on a bar line, not the moment the runtime asks: the runtime hands
            // over the next section's decks a bar ahead ("it lands on the next bar"). Starting every deck at once (the first start)
            // is not quantized, and neither is a stop: one that belongs on a bar line was asked for ahead of it (`stop_next`).
            const others = DECKS.filter((d) => d !== it.deck && live() && grid.decks[d] && grid.decks[d].playing);
            const msg = { type: 'play', deck: it.deck, on: it.on, atBar: false };
            if (it.on) {
                // (nor is there another deck to wait for where a recording rests: the program's own clock has the line)
                msg.atBar = (others.length > 0 || (audio.on && live() && !!grid.clock)) && !it.batch.startedNow;
                if (!msg.atBar) it.batch.startedNow = true;
            } else if (it.batch.turn && --it.batch.offs === 0) msg.turn = it.batch.turn;
            send(msg);
        }
        else if (it.kind === 'audio') send(it.msg);
        else if (it.kind === 'stop_next') send({ type: 'play', deck: it.deck, on: false, atBar: true });
        else if (it.kind === 'live') send(it.op);
        else if (it.kind === 'sound') post(mapSound(it.deck, it.role, it.option), false);
    }

    /** Whether the worklet's last report is of the decks as they were last told to be (STOP, above). */
    function live() { return !!grid && grid.turn >= heard; }

    const noted = new Set();
    const lastSent = new Map();
    let touched = false; // a live op (the vocoder) or a move was sent: resetLive() puts it back
    const inserted = new Set(); // the strips whose insert filter the program touched (`inserts` live ops): resetLive() switches them off
    let crushed = false; // the program touched the master's insert crush: resetLive() puts it back
    const pumped = new Set(); // the decks the program ducked (`trick` kind pump): resetLive() lets them go
    function post(op, dedupe) {
        if (disposed) return;
        if (op.type === 'move') {
            // a move (engine-calls.js MoveScheduler) is never deduped, and what it will move on the audio thread (a strip's mute and
            // low EQ, the crossfader) is forgotten here, so the program's put-back (`mixer {mute: false}`) is sent even when it is
            // the value this page last sent
            for (const k of ['param:A:mute', 'param:B:mute', 'param:A:eqLow', 'param:B:eqLow', 'crossfader::']) lastSent.delete(k);
            touched = true;
            send(op);
            return;
        }
        // the program's tempo is for the net the runtime was told about: the worklet leaves it if another has begun since
        if (op.type === 'tempo') { send({ ...op, nets: served && served[op.deck] ? served[op.deck].nets : null }); return; }
        // a spoken sample's play or stop is an event, not a knob: never deduped
        if (op.type === 'speech') { send(op); return; }
        // a knob that has not moved is not sent again (a ramp calls on every pass)
        if (dedupe) {
            let key = `${op.type}:${op.deck || ''}:${op.name || ''}`;
            let val = String(op.value);
            if (op.type === 'perform') { const j = JSON.parse(op.json); key += `:${j.op}:${j.key || ''}`; val = op.json; }
            // a live op: one key per method and set of params, so a ramp's same value is not sent again, and a swap
            // (no value of its own) is never deduped
            if (op.type === 'live') {
                const j = JSON.parse(op.params);
                // a macro (`effects`) or a trick fires each time its line comes round, the same params every time (a `duck` in two
                // sections is the same `on` twice, with an `off` between them): never deduped
                if (j.swap || j.remove || op.phrase || op.method === 'effects' || op.method === 'trick') {
                    touched = true;
                    if (op.method === 'trick' && isPump(j.kind)) {
                        pumped.add(j.deck);
                        // a deck on its way in (its play waits for the nets) takes its pump after it starts, as in the render: a
                        // pump starts on the next beat of a deck that plays, and at once on one that does not
                        const q = queues[j.deck];
                        if (q && q.some((x) => x.kind === 'play' && x.on)) { q.push({ kind: 'live', deck: j.deck, op }); return; }
                    }
                    send(op);
                    return;
                }
                key += `:${op.method}:${j.instance ?? 0}:${Object.keys(j).sort().join(',')}`;
                // an insert knob or switch is its own key per strip and knob, so a sweep and a resonance ramping together each dedupe
                if (op.method === 'inserts') { key += `:${j.target}:${j.param ?? j.effect}`; inserted.add(j.target); if ((j.param ?? j.effect).startsWith('crush')) crushed = true; }
                val = op.params;
                touched = true;
            }
            if (lastSent.get(key) === val) return;
            lastSent.set(key, val);
        }
        send(op);
    }

    // ---- the Wheel (engine-calls.js `wheel`). Its calls go in the order the program gave them: a load, key, sequence or
    // brightness is wound in the composer (a few ms to a few tens of ms, never on the audio thread) and its result
    // installed in the worklet's voice before the calls after it are sent; the rest go to the voice as they are. With no
    // composer the worklet winds them itself. A `level` is told to the composer as well, which keeps it for the next wind.
    const wheelQ = [];
    let wheelWinding = null; // {id, timer} while a wind is out
    let wheelSeq = 0;
    let wheelTouched = false;
    function wheel(op) {
        wheelTouched = true;
        wheelQ.push(op);
        pumpWheel();
    }
    function pumpWheel() {
        while (!disposed && !wheelWinding && wheelQ.length) {
            const op = wheelQ.shift();
            if (!comp.wind) { send({ type: 'wheel', params: op.params, wind: WHEEL_WINDS.has(op.action) }); continue; }
            if (WHEEL_WINDS.has(op.action)) {
                const id = ++wheelSeq;
                wheelWinding = { id, timer: setTimeout(() => wound({ id, error: 'the composer did not answer' }), STEP_TIMEOUT_MS) };
                comp.wind(id, op.params);
                return;
            }
            if (op.action === 'level') comp.wind(0, op.params);
            send({ type: 'wheel', params: op.params });
        }
    }
    function wound(m) {
        if (!wheelWinding || m.id !== wheelWinding.id) return;
        clearTimeout(wheelWinding.timer);
        wheelWinding = null;
        if (m.error) emit('error', { message: `the wheel: ${m.error}` });
        else if (m.bytes && m.bytes.length) sendNow({ type: 'wheel', install: m.bytes }, [m.bytes.buffer]);
        pumpWheel();
    }

    function call(noun, params) {
        const r = mapCall(noun, params);
        for (const op of r.ops) {
            if (op.type === 'wheel') { wheel(op); continue; }
            // (a recording's own calls were gathered in `apply`: this one is for a deck that has none)
            if (op.type === 'audio') { r.ignored = `deck ${params.action}`; continue; }
            post(op, true);
            // the program's master reaches the wheel as it reaches the decks: deck A's share of a master op, given to the wheel too,
            // and the master's insert crush (the wheel is added after the engine's master, so it has a crush of its own)
            const p = params || {};
            if (op.type === 'live' && op.method === 'inserts') {
                const j = JSON.parse(op.params);
                if (j.target === 'master' && j.effect === 'crush') post({ type: 'wheelMaster', name: 'crush.on', value: j.on ? 1 : 0 }, true);
                else if (j.target === 'master' && j.param && j.param.startsWith('crush.')) post({ type: 'wheelMaster', name: j.param, value: j.value }, true);
            } else if (op.deck === 'A' && ((noun === 'inserts' && p.target === 'Master') || (noun === 'mixer' && p.master !== undefined))) {
                const j = op.type === 'perform' ? JSON.parse(op.json) : null;
                if (j && j.op === 'master') post({ type: 'wheelMaster', name: 'level', value: j.value }, true);
                else if (op.type === 'param' && op.name === 'reverbWet') post({ type: 'wheelMaster', name: 'reverbWet', value: op.value }, true);
            }
        }
        if (r.ignored && !noted.has(r.ignored)) {
            noted.add(r.ignored);
            console.info(`BeatScript engine: ignoring ${r.ignored} (the in-browser engine does not have it; see js/engine-calls.js)`);
            emit('ignored', { what: r.ignored });
        }
    }

    const engine = {
        ready: ready.then(() => engine),
        node,
        /** What the worklet said about itself: {version}. */
        get info() { return readyInfo; },
        stats,
        composer: comp.kind,

        /**
         * Spoken samples for the worklet (js/speech.js): `{name: Float32Array}` at this context's rate. The buffers are
         * transferred (the caller keeps its own copy if it needs one).
         */
        speechClips(clips) {
            if (disposed || !clips) return;
            const transfer = Object.values(clips).filter((x) => x instanceof Float32Array).map((x) => x.buffer);
            sendNow({ type: 'speechClips', clips }, transfer);
        },

        /** The commands `BeatscriptRun.service()` / `stop()` return, parsed. */
        apply(commands) {
            if (disposed || !Array.isArray(commands) || !commands.length) return;
            let starts = [];
            if (audio.on || audio.concerns(commands)) {
                // (a program the page did not announce, in a player that has no files: its place is kept, in silence)
                if (!audio.on) { audio.on = true; send({ type: 'audioClock', bpm: 0 }); }
                const g = audio.gather(commands);
                // (a net's stop on the line its deck's recording starts on, from an edit: the start took the deck already)
                commands = g.rest.filter((c) => !(c.op === 'play' && !c.on && g.starts.some((s) => s.on && s.deck === c.deck)));
                starts = audio.asked(g.starts, servedBeat);
                for (const s of g.starts) if (s.on && !held.has(s.id) && !sending.has(s.id)) emit('audio-missing', { id: s.id, name: (audio.files.get(s.id) || {}).name || null });
            }
            // every deck stopped, and none told to play: from here to the report that says so there is no clock
            const offs = commands.filter((c) => c.op === 'play');
            // (a program with a recording has one where nothing plays too: only a stop of both decks is the end of it)
            const going = audio.on && !!grid && !!grid.clock;
            const over = offs.length > 0 && !starts.some((s) => s.on) && offs.every((c) => !c.on) && DECKS.every((d) => offs.some((c) => c.deck === d) || !(live() && (going || (grid.decks[d] && grid.decks[d].playing))));
            const batch = { loads: [], startedNow: false, turn: 0, offs: 0 };
            const dropped = [];
            if (over) {
                batch.turn = heard = ++turn;
                batch.offs = offs.filter((c) => queues[c.deck]).length;
            }
            let seq = 0;
            const tricks = []; // after the decks these commands start (post, above)
            for (const c of commands) {
                seq++;
                if (c.op === 'call' && c.noun === 'trick') { tricks.push(c); continue; }
                if (c.op === 'call') { call(c.noun, c.params); continue; }
                const deck = c.deck;
                if (!queues[deck]) continue;
                if (c.op === 'load_net') {
                    // the newest load wins: an older one that has not begun to install is dropped
                    for (const old of queues[deck]) {
                        if (old.kind === 'load' && (old.state === 'queued' || old.state === 'preparing' || old.state === 'prepared')) {
                            if (old.prepareId) prepares.delete(old.prepareId);
                            old.state = 'dropped';
                            clearTimeout(old.timer);
                            old.envelope = null;
                            old.bytes = null;
                            if (!dropped.includes(old.batch)) dropped.push(old.batch);
                        }
                    }
                    const item = { kind: 'load', deck, envelope: c.envelope, tempo: c.tempo, batch, state: 'queued', seq };
                    batch.loads.push(item);
                    queues[deck].push(item);
                } else if (c.op === 'play') {
                    queues[deck].push({ kind: 'play', deck, on: !!c.on, batch, seq });
                } else if (c.op === 'stop_next') {
                    queues[deck].push({ kind: 'stop_next', deck, batch, seq });
                } else if (c.op === 'sound') {
                    queues[deck].push({ kind: 'sound', deck, role: c.role, option: c.option, batch });
                }
            }
            for (const c of tricks) call(c.noun, c.params);
            for (const msg of starts) queues[msg.deck].push({ kind: 'audio', deck: msg.deck, msg, batch, seq: ++seq });
            // a batch that lost a load may now be waiting only for the ones left
            for (const b of dropped) advance(b);
            pump();
        },

        /**
         * The program about to play, for its recordings: `beatscript_audio`'s answer ({tempo, files}), or null. Before its first
         * commands: the audio thread's clock has to run from its first beat.
         */
        audioProgram(info) {
            const fresh = stopped;
            stopped = false;
            if (disposed || !audio.program(info)) return;
            send({ type: 'audioClock', bpm: Number(info.tempo) || 120, fresh });
        },
        /** A program with a recording is on: the driver tells of the next bar's calls (audioAhead). */
        get audioOn() { return audio.on; },
        /** What the next bar line will ask (`BeatscriptRun.ahead()`), armed on the audio thread a bar early. */
        audioAhead(info) {
            if (disposed || !audio.on) return;
            for (const m of audio.ahead(info, servedBeat)) send(m);
        },
        /** The program ended: its recordings stop and its clock goes. */
        audioEnd() {
            if (disposed || !audio.on) return;
            audio.reset();
            servedBeat = null;
            // (the last report is from before the end: its recordings do not play any more)
            if (grid) {
                grid.clock = null;
                for (const k of DECKS) if (grid.decks[k] && grid.decks[k].audio) grid.decks[k].playing = false;
            }
            send({ type: 'audioEnd' });
        },
        /** The recordings the engine holds, by hash, and the memory they take: {ids, samples, engine} (bytes; null before the first). */
        audioHeld() { return { ids: [...held], samples: 0, engine: null, ...(audioMemory || {}) }; },
        /**
         * Give the engine a decoded recording: `channels` one or two Float32Arrays at this context's rate. In pieces of a second, a
         * few on the way at a time, so that no block of the audio thread takes in a whole song. Resolves when it can be played.
         */
        audioFile(id, channels) {
            id = hashOf(id);
            if (disposed) return Promise.reject(new Error('the engine is gone'));
            if (held.has(id)) return Promise.resolve();
            const [left, right] = channels;
            const frames = left.length;
            const piece = Math.round(context.sampleRate);
            return new Promise((resolve, reject) => {
                let at = 0;
                let n = 0;
                const next = () => {
                    if (at < frames) {
                        const l = left.slice(at, at + piece);
                        const r = right ? right.slice(at, at + piece) : null;
                        at += l.length;
                        sendNow({ type: 'audioWrite', id, n: ++n, left: l, right: r }, r ? [l.buffer, r.buffer] : [l.buffer]);
                    } else if (at !== Infinity) {
                        at = Infinity;
                        sendNow({ type: 'audioFinish', id, n: ++n, frames });
                    }
                };
                sending.set(id, (m) => {
                    if (m.type === 'audioFailed') { sending.delete(id); reject(new Error(m.error)); return; }
                    if (m.done) { sending.delete(id); held.add(id); resolve(); return; }
                    next();
                });
                sendNow({ type: 'audioBegin', id, n: 0, frames, stereo: !!right });
                next();
                next();
            });
        },
        /** Let a recording go: silent where it plays, its memory free. */
        audioDrop(id) {
            id = hashOf(id);
            if (disposed || !held.delete(id)) return;
            send({ type: 'audioDrop', id });
        },

        /** What the listener hears, as the engine last said (mixer-model.js), or null. */
        mixer() {
            return mixer;
        },

        /** Where the clock is: {deck, beat, bpm, playing:{A,B}} for the first deck that plays, else null. */
        grid() {
            served = null;
            servedBeat = null;
            if (!live()) return null;
            served = grid.decks;
            if (audio.on && grid.clock) {
                // a program with a recording: one count of beats for the whole program, whichever deck keeps it (audio-deck.js)
                const c = grid.clock;
                servedBeat = c.beat;
                return { deck: c.deck, beat: c.beat, bpm: c.bpm, playing: Object.fromEntries(DECKS.map((k) => [k, !!(grid.decks[k] && grid.decks[k].playing)])) };
            }
            const d = DECKS.find((k) => grid.decks[k] && grid.decks[k].playing);
            if (!d) return null;
            const g = grid.decks[d];
            let beat = g.beat;
            if (g.bpm > 0) {
                const dt = Math.max(0, Math.min(MAX_EXTRAPOLATE_S, heardTime() - grid.t));
                beat += (dt * g.bpm) / 60;
                // not past the next bar line: that is for the worklet to say
                const line = (Math.floor(g.beat / 4 + 1e-9) + 1) * 4;
                if (beat >= line) beat = line - 1e-3;
            }
            const playing = {};
            for (const k of DECKS) playing[k] = !!(grid.decks[k] && grid.decks[k].playing);
            return { deck: d, beat, bpm: g.bpm, playing };
        },

        /** The raw state of both decks at the worklet's last report (for a display): {A:{loaded,playing,beat,bpm,bar,section}, B} | null. */
        decks() { return grid ? grid.decks : null; },

        /** Resolves when nothing is loading: every queued load has landed (or failed). */
        idle() {
            return new Promise((resolve) => {
                const check = () => {
                    if (disposed || DECKS.every((d) => queues[d].length === 0)) resolve();
                    else setTimeout(check, 20);
                };
                check();
            });
        },

        /** Loads and commands still waiting. */
        get pending() { return DECKS.reduce((n, d) => n + queues[d].length, 0); },

        /** Forget which ignored calls were noted, so a new program's are emitted ('ignored') again. */
        resetNotes() { noted.clear(); },

        /** The program stopped: the vocoders it used go off and the extra instances away, the insert filters it used off, the pump of its ducks off, and its moves in flight are let go (the next program starts clean). */
        resetLive() {
            if (audio.on) engine.audioEnd();
            stopped = true;
            if (wheelTouched && !disposed) {
                // the program stopped: the wheel goes back to none loaded, held (the next program starts clean)
                wheelTouched = false;
                wheelQ.length = 0;
                if (wheelWinding) { clearTimeout(wheelWinding.timer); wheelWinding = null; }
                for (const [k] of lastSent) if (k.startsWith('wheelMaster:')) lastSent.delete(k);
                if (comp.windReset) comp.windReset();
                send({ type: 'wheel', reset: true });
            }
            if (!touched || disposed) return;
            touched = false;
            for (const [k] of lastSent) if (k.startsWith('live:')) lastSent.delete(k);
            // the insert filter goes off (it fades), its resonance back to the chain's default, so the next program starts as a fresh chain does
            for (const target of inserted) {
                send({ type: 'live', method: 'inserts', params: JSON.stringify({ effect: 'filter', on: false, target }) });
                send({ type: 'live', method: 'inserts', params: JSON.stringify({ param: 'filter.res', target, value: 0.3 }) });
            }
            inserted.clear();
            // a pump goes off now: the runtime's own put-back is on the deck's next beat, and one switched on by name has none
            // (one still waiting for its deck's nets never goes out)
            for (const deck of pumped) if (queues[deck]) queues[deck] = queues[deck].filter((x) => x.kind !== 'live');
            for (const deck of pumped) send({ type: 'live', method: 'trick', params: JSON.stringify({ action: 'off', deck, kind: 'pump', quant: 'now' }) });
            pumped.clear();
            if (crushed) {
                crushed = false;
                for (const p of [{ effect: 'crush', on: false }, { param: 'crush.mix', value: 1 }, { param: 'crush.bits', value: 0.6 }, { param: 'crush.rate', value: 0.3 }]) {
                    send({ type: 'live', method: 'inserts', params: JSON.stringify({ ...p, target: 'master' }) });
                    // (and the wheel's, which a program with no wheel line set too)
                    const name = p.param || 'crush.on';
                    lastSent.delete(`wheelMaster::${name}`);
                    send({ type: 'wheelMaster', name, value: p.param ? p.value : 0 });
                }
            }
            send({ type: 'live', method: 'vocoder', params: JSON.stringify({ on: false, swap: false }), reset: true });
        },

        /** Loads the composer is compiling now (an offline render waits on these between steps: test/parity). */
        get preparing() { return prepares.size; },

        /** The listener's auto master switch: false holds the stage off, whatever a program says, until it is true again. */
        autoMaster(on) {
            if (!disposed) send({ type: 'live', method: 'master_bus', params: JSON.stringify({ auto_bypass: !on }) });
        },

        setLevel(v) {
            const x = Math.max(0, Math.min(1, Number(v)));
            if (Number.isFinite(x)) gain.gain.setTargetAtTime(x, context.currentTime, 0.015);
        },

        on(type, fn) {
            if (!listeners.has(type)) listeners.set(type, new Set());
            listeners.get(type).add(fn);
            return () => listeners.get(type).delete(fn);
        },

        dispose() {
            if (disposed) return;
            flush();
            disposed = true;
            clearTimeout(readyTimer);
            for (const d of DECKS) for (const it of queues[d]) { clearTimeout(it.timer); it.state = 'dropped'; }
            if (wheelWinding) clearTimeout(wheelWinding.timer);
            DECKS.forEach((d) => { queues[d].length = 0; });
            try { node.port.postMessage({ type: 'dispose' }); } catch { /* gone */ }
            try { node.disconnect(); gain.disconnect(); } catch { /* gone */ }
            comp.dispose();
        },
    };

    /** The context time of the sound that is coming out of the speakers now. */
    function heardTime() {
        try {
            if (context.getOutputTimestamp) {
                const ts = context.getOutputTimestamp();
                if (ts.contextTime > 0 && ts.performanceTime > 0) {
                    const t = ts.contextTime + (performance.now() - ts.performanceTime) / 1000;
                    if (Math.abs(t - context.currentTime) < 1) return t;
                }
            }
        } catch { /* fall through */ }
        return context.currentTime - (context.outputLatency || 0) - (context.baseLatency || 0);
    }

    await ready;
    if (!autoMaster) engine.autoMaster(false);
    return engine;
}

/** The thing that turns an envelope into bytes the worklet can install. */
async function makeComposer(kind, module, sampleRate, onMessage) {
    if (kind === 'worker' && typeof Worker !== 'undefined') {
        try {
            const w = new Worker(new URL('./engine-composer.js', import.meta.url), { type: 'module' });
            await new Promise((resolve, reject) => {
                const t = setTimeout(() => reject(new Error('composer worker did not start')), READY_TIMEOUT_MS);
                w.onmessage = (e) => { if (e.data.type === 'ready') { clearTimeout(t); resolve(); } else if (e.data.type === 'error') { clearTimeout(t); reject(new Error(e.data.message)); } };
                w.onerror = (e) => { clearTimeout(t); reject(new Error(e.message || 'composer worker failed')); };
                w.postMessage({ type: 'init', module, sampleRate });
            });
            w.onmessage = (e) => onMessage(e.data);
            return {
                kind: 'worker',
                prepare: (id, deck, text) => w.postMessage({ type: 'prepare', id, deck, text }),
                wind: (id, params) => w.postMessage({ type: 'wind', id, params }),
                windReset: () => w.postMessage({ type: 'wind-reset' }),
                dispose: () => w.terminate(),
            };
        } catch (err) {
            console.warn('BeatScript engine: no composer worker, compiling on the page thread:', err && err.message);
        }
    }
    if (kind !== 'inline') {
        try {
            // the page thread: blocks it for the length of a compile, but never the audio
            const glue = await import('../wasm/beatscript.js');
            glue.initSync({ module });
            const c = new glue.DjComposer(sampleRate);
            let winder = null;
            return {
                kind: 'main',
                wind: (id, params) => {
                    setTimeout(() => {
                        try {
                            if (!winder) winder = new glue.WheelWinder();
                            const bytes = winder.call(params);
                            if (id) onMessage({ type: 'wound', id, bytes });
                        } catch (err) {
                            if (id) onMessage({ type: 'wound', id, error: String((err && err.message) || err) });
                        }
                    }, 0);
                },
                windReset: () => { try { if (winder) winder.free(); } catch { /* gone */ } winder = null; },
                prepare: (id, deck, text) => {
                    setTimeout(() => {
                        const t0 = performance.now();
                        try {
                            const bytes = c.prepare_share(deck, text, '[]');
                            onMessage({ type: 'prepared', id, deck, bytes, ms: performance.now() - t0 });
                        } catch (err) {
                            onMessage({ type: 'prepare-failed', id, deck, error: String((err && err.message) || err) });
                        }
                    }, 0);
                },
                dispose: () => { try { c.free(); } catch { /* gone */ } },
            };
        } catch (err) {
            console.warn('BeatScript engine: no composer on the page thread either; compiling on the audio thread:', err && err.message);
        }
    }
    return { kind: 'inline', prepare() { throw new Error('inline'); }, dispose() {} };
}
