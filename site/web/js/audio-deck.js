/**
 * audio-deck.js: a recording from this device on a deck (`let NAME = audio "sha256:..."`, `deck A: NAME @place`;
 * docs/beatscript/audio.md, "In the browser"). Two halves with no DOM and no audio of their own, unit-tested in
 * site/test/local-audio-unit.mjs:
 *
 *   AudioCalls   on the page (engine.js): gathers the runtime's `deck` calls (file, tempo, seek, play, pause) into one start or
 *                stop a deck, says which bar line it is for, and arms it a bar early from `BeatscriptRun.ahead()`.
 *   AudioDecks   on the audio thread (engine-worklet.js): the program's beat clock, and the starts and stops that wait for a
 *                beat of it (`due`). The playing is the engine's own sample deck (djrust src/wasm/audio.rs), the booth's.
 *
 * WHY A CLOCK. The page hears of a bar line after it went by (a report every 25 ms, then a message back). A net does not
 * mind: it is loaded a bar early and lands by itself. A recording has to be started, so the start is sent early with the
 * beat it is for, and the audio thread begins it on that sample. One that comes late all the same (an edit that lands on this very
 * line) starts as far into the recording as it is late: a moment of it is not heard, and what is heard is in time.
 *
 * Beats here count up from the program's start and never go back. While a net plays the count follows it (a net that comes
 * round starts again from 0: the count takes the nearest beat with the same place in the bar); with recordings alone it runs
 * at the program's tempo. A program with no recording has no clock here, and nothing about it changes. Where a net is, what a
 * net does on a bar line and the cutting of a quantum are deck-clock.js's: `DeckClock.render` asks here for the recordings' part.
 */

const DECKS = ['A', 'B'];
const BEATS_PER_BAR = 4;
const EPS = 1e-6;

/** The bar line (in beats) at or before `beat`. */
export function lineOf(beat) {
    return Math.floor(beat / BEATS_PER_BAR + 1e-9) * BEATS_PER_BAR;
}

/** `sha256:HEX` -> HEX. */
export function hashOf(asset) {
    return String(asset || '').replace(/^sha256:/, '').toLowerCase();
}

/** Whether a program may name a recording, from its text alone (an import can bring one): only then is the module asked. */
export function mayHaveAudio(text) {
    return /\b(?:audio|stems)\s+"/.test(text) || /^\s*import\b/m.test(text);
}

/** `seconds` into a file of `duration` seconds that goes round at its end. */
export function wrapSeconds(seconds, duration) {
    if (!(duration > 0)) return Math.max(0, seconds);
    const s = seconds % duration;
    return s < 0 ? s + duration : s;
}

// ---- the page's half ---------------------------------------------------------------------------------------------------------

export class AudioCalls {
    constructor() {
        this.files = new Map(); // hash -> {name, bpm, ...} of the program that plays (BeatscriptRun's text, `beatscript_audio`)
        this.on = false; // a program with a recording is on: the worklet keeps a clock
        this.decks = { A: null, B: null }; // {id, tempo, seconds, playing} of a deck with a recording
        this.armed = new Map(); // deck -> {at, key}: sent for the next line, not asked for by the runtime yet
    }

    /** The program changed: `info` is `beatscript_audio`'s answer (or null). True when the clock has to go on now. */
    program(info) {
        const files = (info && info.files) || [];
        this.files = new Map(files.map((f) => [hashOf(f.sha256), f]));
        if (!files.length || this.on) return false;
        this.on = true;
        return true;
    }

    reset() {
        this.on = false;
        this.files = new Map();
        this.decks = { A: null, B: null };
        this.armed.clear();
    }

    /** Whether these commands are about a recording (so that every other batch goes its old way untouched). */
    concerns(commands) {
        return commands.some((c) => (c.op === 'call' && c.noun === 'deck' && c.params && c.params.action === 'file') || (c.deck && this.decks[c.deck]) || (c.op === 'call' && c.params && this.decks[c.params.deck]));
    }

    /**
     * Take the calls about recordings out of `commands`: {rest, starts: [{deck, on, id, seconds, rate}]}, at most one a deck (the
     * last word of the batch). `decks` is where it keeps what each deck holds.
     */
    gather(commands, decks = this.decks) {
        const rest = [];
        const starts = new Map();
        for (const c of commands) {
            if (c.op === 'load_net' && decks[c.deck]) decks[c.deck] = null; // a net takes the deck
            const p = (c.op === 'call' && c.params) || null;
            const deck = p && p.deck;
            if (!p || !DECKS.includes(deck) || (c.noun !== 'deck' && c.noun !== 'key')) { rest.push(c); continue; }
            if (c.noun === 'deck' && p.action === 'file' && typeof p.asset === 'string') {
                decks[deck] = { id: hashOf(p.asset), tempo: null, seconds: 0, playing: false };
                continue;
            }
            const d = decks[deck];
            if (!d) { rest.push(c); continue; }
            if (p.action === 'tempo') d.tempo = Number(p.bpm) || null;
            if (c.noun === 'key') { rest.push(c); continue; } // the key lock is not played here, and the page says so
            if (p.action === 'seek') d.seconds = Math.max(0, Number(p.seconds) || 0);
            else if (p.action === 'play') { d.playing = true; starts.set(deck, { deck, on: true, id: d.id, seconds: d.seconds, rate: this.rate(d) }); }
            else if (p.action === 'pause' || p.action === 'stop') { d.playing = false; starts.set(deck, { deck, on: false }); }
            else if (p.action !== 'tempo') rest.push(c);
        }
        return { rest, starts: [...starts.values()] };
    }

    /** How fast the recording turns: the tempo the program set the deck to over the recording's own (1 when either is not said). */
    rate(d) {
        const f = this.files.get(d.id);
        return d.tempo > 0 && f && f.bpm > 0 ? d.tempo / f.bpm : 1;
    }

    /**
     * The runtime's calls, now asked for: the messages to send. `beat` is the clock as the runtime was just given it (null: no
     * clock yet, so they are for now). One already armed for this line has been sent.
     */
    asked(starts, beat) {
        const at = beat === null ? null : lineOf(beat);
        const out = [];
        for (const s of starts) {
            const a = this.armed.get(s.deck);
            this.armed.delete(s.deck);
            // (armed for an earlier line and only now asked for: the page was held up past a bar. It started on its line)
            if (a && at !== null && a.at <= at && a.key === JSON.stringify(s)) continue;
            out.push({ type: 'audioAt', at, ...s });
        }
        return out;
    }

    /**
     * What the next bar line will ask (`BeatscriptRun.ahead()`: {bar, calls} or null), a bar early: the messages that arm it, and
     * take back what was armed and is not wanted any more.
     */
    ahead(info, beat) {
        const out = [];
        if (beat === null) return out;
        const here = lineOf(beat);
        const next = here + BEATS_PER_BAR;
        const copy = { A: this.decks.A && { ...this.decks.A }, B: this.decks.B && { ...this.decks.B } };
        const want = new Map(info && info.calls ? this.gather(info.calls, copy).starts.map((s) => [s.deck, s]) : []);
        for (const [deck, a] of [...this.armed]) {
            const w = want.get(deck);
            if (a.at === next && w && a.key === JSON.stringify(w)) { want.delete(deck); continue; }
            this.armed.delete(deck);
            // its line went by and the program did not ask for it (an edit took its place): what it started is not the program's
            out.push(a.at < next ? { type: 'audioAt', at: here, deck, on: !!(this.decks[deck] && this.decks[deck].playing), ...this.now(deck) } : { type: 'audioCancel', deck });
        }
        for (const [deck, s] of want) {
            this.armed.set(deck, { at: next, key: JSON.stringify(s) });
            out.push({ type: 'audioAt', at: next, ...s });
        }
        return out;
    }

    now(deck) {
        const d = this.decks[deck];
        return d && d.playing ? { id: d.id, seconds: d.seconds, rate: this.rate(d) } : {};
    }
}

// ---- the audio thread's half ---------------------------------------------------------------------------------------------------

export class AudioDecks {
    /**
     * host: {net(deck) -> {pos (ticks), bpm} | null while its net does not play, taken(deck): a recording has the deck now,
     * post(msg)}. `dj` is given to each call: the engine's audio_* methods and set_playing.
     */
    constructor(sampleRate, host) {
        this.sr = sampleRate;
        this.host = host;
        this.use = false;
        this.bpm = 120; // the program's, until a net says
        this.clock = null; // {beat, lead}: running
        this.decks = { A: null, B: null }; // {id, on, silent, seconds, rate, from}: the deck holds a recording
        this.waits = []; // the starts and stops that wait for a beat
        this.files = new Map(); // id -> seconds
        this.since = 0;
    }

    /** The page's audio messages. */
    message(dj, m) {
        switch (m.type) {
        case 'audioClock':
            // (after a stop: a net whose own stop is still on its way would start the new program's clock at its old place)
            if (m.fresh) { this.end(dj); for (const d of DECKS) { dj.set_playing(d, false); this.host.taken(d); } }
            this.use = true;
            if (m.bpm > 0 && !this.clock) this.bpm = m.bpm;
            break;
        case 'audioAt':
            this.waits = this.waits.filter((d) => d.deck !== m.deck);
            this.follow(dj, true);
            // (for now, or for a line gone by: at once, in the quantum that is about to be rendered)
            if (m.at === null || m.at === undefined || !this.clock || m.at <= this.clock.beat + EPS) this.act(dj, m, m.at);
            else this.waits.push(m);
            break;
        case 'audioCancel': this.waits = this.waits.filter((d) => d.deck !== m.deck); break;
        case 'audioEnd': this.end(dj); break;
        case 'audioBegin': case 'audioWrite': case 'audioFinish': this.file(dj, m); break;
        case 'audioDrop':
            for (const d of DECKS) if (this.decks[d] && this.decks[d].id === m.id) this.decks[d].silent = true;
            this.files.delete(m.id);
            dj.audio_drop(m.id);
            break;
        }
    }

    /** A file on its way in, a piece at a time, each piece answered (the page sends a few at once and no more). */
    file(dj, m) {
        try {
            if (typeof dj.audio_begin !== 'function') throw new Error('this page\'s engine predates audio files: reload the page');
            if (m.type === 'audioBegin') dj.audio_begin(m.id, m.frames, m.stereo);
            else if (m.type === 'audioWrite') dj.audio_write(m.id, m.left, m.right || new Float32Array(0));
            else {
                dj.audio_finish(m.id);
                this.files.set(m.id, m.frames / this.sr);
                // a deck that was playing its place in silence for want of it comes in where it would be
                for (const d of DECKS) {
                    const s = this.decks[d];
                    if (s && s.on && s.silent && s.id === m.id) this.act(dj, { deck: d, on: true, id: s.id, seconds: s.seconds, rate: s.rate }, s.from);
                }
            }
            this.host.post({ type: 'audioAck', id: m.id, n: m.n, done: m.type === 'audioFinish', bytes: dj.audio_bytes(), memory: dj.memory() });
        } catch (err) {
            try { dj.audio_drop(m.id); } catch { /* it was not there */ }
            this.host.post({ type: 'audioFailed', id: m.id, error: String((err && err.message) || err) });
        }
    }

    /** Start or stop a deck's recording now; `at` is the beat it was for (a start that is late begins as far into the file). */
    act(dj, m, at) {
        if (!m.on) {
            const d = this.decks[m.deck];
            if (d) { if (!d.silent) dj.set_playing(m.deck, false); d.on = false; }
            return;
        }
        // (the net this deck had, an edit ago: a file that is not here leaves the deck silent, not on the net)
        if (!this.decks[m.deck] && this.host.net(m.deck)) dj.set_playing(m.deck, false);
        this.host.taken(m.deck);
        if (!this.clock) this.clock = { beat: 0, lead: m.deck };
        const from = at === null || at === undefined ? this.clock.beat : at;
        const late = Math.max(0, ((this.clock.beat - from) * 60) / this.bpm);
        const s = this.decks[m.deck] = { id: m.id, on: true, silent: !this.files.has(m.id), seconds: m.seconds, rate: m.rate, from };
        if (s.silent) return;
        try {
            dj.audio_put(m.deck, m.id);
            dj.audio_start(m.deck, wrapSeconds(m.seconds + late * m.rate, this.files.get(m.id)), m.rate);
        } catch (err) {
            s.silent = true;
            this.host.post({ type: 'warn', message: `audio on deck ${m.deck}: ${String((err && err.message) || err)}` });
        }
    }

    /** A net has landed on `deck`: it is not a recording's any more. */
    leave(deck) {
        this.decks[deck] = null;
        this.waits = this.waits.filter((d) => d.deck !== deck);
    }

    has(deck) { return !!this.decks[deck]; }

    /** A deck with a recording as the grid wants a deck, or null when it has none. */
    state(deck) {
        const d = this.decks[deck];
        if (!d) return null;
        const beat = this.clock ? this.clock.beat : 0;
        return { playing: d.on && !d.silent, pos: beat * 4, bpm: this.bpm, beat };
    }

    /**
     * What deck-clock.js `place` says of a deck: undefined when it has no recording, null when its recording rests, else the
     * program's clock (a file that is not here keeps its place in silence, and the time with it).
     */
    place(deck) {
        const d = this.decks[deck];
        return d ? (d.on ? this.program() : null) : undefined;
    }

    /** The program's clock as a deck's place, {pos (ticks), bpm}, or null. */
    program() { return this.use && this.clock ? { pos: this.clock.beat * 4, bpm: this.bpm } : null; }

    /** The program's clock for the page, or null. */
    grid() { return this.clock ? { deck: this.clock.lead, beat: this.clock.beat, bpm: this.bpm } : null; }

    /** The program ended or stopped: the recordings stop, the clock goes. (The files stay: the next play wants them.) */
    end(dj) {
        for (const d of DECKS) if (this.decks[d] && this.decks[d].on) this.act(dj, { deck: d, on: false });
        this.waits = [];
        this.clock = null;
        this.use = false;
    }

    /** Set the clock by the net that plays, if one does. It starts with the first net or recording that sounds. */
    follow(dj, now) {
        if (!this.use) return;
        if (!now && this.clock && this.since < 4 * 128) return;
        this.since = 0;
        for (const d of DECKS) {
            if (this.decks[d]) continue;
            const s = this.host.net(d);
            if (!s) continue;
            if (s.bpm > 0) this.bpm = s.bpm;
            const beat = s.pos / 4;
            if (!this.clock) { this.clock = { beat, lead: d }; return; }
            const c = this.clock.beat;
            const same = beat + BEATS_PER_BAR * Math.round((c - beat) / BEATS_PER_BAR);
            if (same > c) this.clock.beat = same;
            return;
        }
    }

    /**
     * Do what is due at the next frame, and say how many of the `n` frames to come can be rendered before the next thing is.
     * `now`: a deck's bar line is near, so the net is asked where it is whatever the time since.
     */
    due(dj, n, now) {
        const frames = (d) => Math.round(((d.at - this.clock.beat) * 60 * this.sr) / this.bpm);
        this.follow(dj, now || (this.clock !== null && this.waits.some((d) => frames(d) < 1024)));
        let next = n;
        if (!this.clock) return next;
        for (const d of [...this.waits]) {
            const k = frames(d);
            if (k <= 0) { this.waits = this.waits.filter((x) => x !== d); this.act(dj, d, d.at); } else if (k < next) next = k;
        }
        return next;
    }

    /** `n` frames were rendered. */
    advance(n) {
        if (this.clock) this.clock.beat += (n * this.bpm) / (60 * this.sr);
        this.since += n;
    }
}
