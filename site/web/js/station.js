// The radio (/radio and /boxes/radio/, site/web/radio/index.html): what plays, and nothing of how it looks. The page is an owl
// (boxes/radio/front.js), which turns this radio's knobs, presses its buttons and shows what it says. A station (a BeatScript
// program, station-model.js) and the tab's "up next" queue (queue-model.js, DESIGN.md "Up next") play through one transport.
//
// - The station's answer (its canonical text, CID, the tracks from N and the segue after N) comes from the page wasm's
//   beatscript_station when the module has it, else POST /api/station.
// - The queue lives with this tab's hub session (POST /api/session, SSE events): MCP's `queue` tool writes it, and the
//   editor hands one over (/radio?queue=). Its items play before the station goes on, and they advance only while someone is
//   listening (the same presence rules: the server decides every advance, POST …/queue/next).
// - What plays next is resolved while the current item plays (handoff-model.js): fetched, compiled into a run of its own,
//   or found rendered. A next item that is not ready at the boundary is bridged: a small loop at the outgoing tempo and key,
//   hot-reloaded so it lands on the next bar, until the next item comes in on a bar line. Never dead air.
// - Another genre or tempo is a swap: the bridge at once, and the station's new track on the first bar line it is ready for.
// - A station track is titled by its genre and the name the generator gives its seed ("Techno · Solar Colimit").
// - An item plays from its render when the server has one ready, else live in this tab. The page starts a render only for
//   what is next, and only while someone listens.

import { mayPublish } from './account.js';
import { shortCid, isLoopbackHost } from './util.js';
import { describeError, diagLine, severityKind } from './errors.js';
import { makeApi, RENDER_VERSION } from './api.js';
import { autoMasterOn } from './auto-master.js';
import { ListenerEqStage, listenerEq } from './listener-eq.js';
import { loadBeatscript } from './wasm.js';
import { createEngine } from './engine.js';
import { Driver, EngineSource } from './driver.js';
import { PresenceTracker, pauseReason, pauseMessage, playBars } from './queue-model.js';
import { SessionLink } from './session.js';
import { renderPlan, statusAt, RENDER_LIMITS } from './render-model.js';
import { RenderTracker, playSource, nameOf, genreOf, tempoOf, keyOf, renderToStart, trackTitle, trackName, segueTitle } from './playlist-model.js';
import { Handoff } from './handoff-model.js';
import {
  DEFAULT_STATION, SEEDED_GENRES, initialState, stationRequest, retuneRequest, applyAnswer, stepTo, toggleLock,
  shareUrl, parseShare, parseStation, maxN, playOrder, trackStarted,
} from './station-model.js';

const TICK_MS = 25;
// a live item with no sound this long after it was asked has stalled (Radio.watchLive)
const LIVE_STALL_MS = 5000;
/** The station tracks asked for after the one playing: one that fails is passed over for the one after it (playOrder). */
const AHEAD = 3;
/** How many of the items to come have their render looked up. */
const LOOK = 6;
/**
 * The page is the radio's embed page, in another site's page (/boxes/radio/embed, site/BOXES.md "On another site"): the owl alone. It
 * has no session, no queue, no account and no renders, sends no cookie, and loads the engine at the first press.
 */
const EMBED = document.documentElement.classList.contains('embed');

class Radio {
  constructor() {
    this.api = makeApi(EMBED ? { fetchFn: (url, init) => fetch(url, { ...init, credentials: 'omit' }) } : {});
    this.beatscript = null;
    this.ctx = null;
    this.engine = null;
    this.src = null;
    this.driver = null;
    this.timer = 0;
    this.starting = false;
    this.seq = 0;
    this.auto = 0;
    this.lastAdvanceAt = 0;
    this.state = initialState();
    this.ahead = []; // the station's tracks after N, from the last answer
    this.presence = new PresenceTracker({ doc: document, audio: () => (this.ctx ? this.ctx.state : 'none') });
    this.queue = null; // the queue's view (up_next, paused_reason, ...)
    this.tracker = new RenderTracker();
    this.meta = new Map(); // cid -> {title, genre, bpm, seconds, key, text, report}
    this.texts = new Map(); // cid -> text (fetched queue items)
    this.mode = EMBED ? 'live' : 'auto';
    this.failed = new Set(); // keys of items that failed to resolve (passed over)
    this.coming = null; // {genre, tempo}: a genre or a tempo that was chosen and does not sound yet
    this.picked = null; // the track of it (a descriptor), which plays before anything else
    this.notice = null; // {text, stay}: what the radio last had to say
    this.onSay = null; // (text, stay): the page's line
    this.onChange = null; // the page's look at the radio
    this.listeners = [];
    this.audio = null;
    this.analyser = null;
    this.pos = {};
    this.handoff = new Handoff({
      provider: {
        upcoming: () => this.upcoming(),
        after: (key) => { this.failed.add(key); return this.upcoming(); },
        commit: (d) => this.commit(d),
      },
      sink: {
        play: (p, d) => this.soundPlay(p, d),
        bridge: (text, b) => this.soundBridge(text, b),
        stop: () => this.soundStop(),
        discard: (p) => { if (p && p.run) p.run.free(); },
      },
      verdict: () => this.verdict(),
      onChange: () => this.changed(),
    });
    // the session link wants an app: what it calls, the radio answers
    this.upNext = {
      setView: (v) => this.setQueue(v),
      advance: (reason, item) => this.skip(item),
    };
  }

  // ---- what the browser tests read (the page before the player had these) ----------------------------------------------------

  get playing() { return this.isPlaying() && !this.handoff.paused; }
  get item() { const c = this.handoff.current; return c ? { kind: c.desc.kind, n: c.desc.n, key: c.desc.key, source: this.playingFrom } : null; }

  // ---- what SessionLink calls -----------------------------------------------------------------------------------------------

  on(fn) { this.listeners.push(fn); }
  emit(type) { for (const f of this.listeners) f(type); }
  get user() { return null; }
  isPlaying() { return !!this.handoff.current; }
  stop() { this.stopAll(); }
  toast(text) { this.say(text); }
  showError(e) { this.say(describeError(e).title); }
  setProgram(text) { this.playText(text, 'from an assistant'); }
  async loadByCid(cid) { const t = await this.textOf({ cid }); this.playText(t, null, cid); }
  async loadExample(name) { const t = await this.api.exampleText(name); this.playText(t, name); }
  async openAny(url) { this.say(`An assistant sent a link, which the radio does not open: ${url.slice(0, 60)}`); }
  async play() { if (!this.isPlaying()) await this.start(); }

  reportState() {
    const c = this.handoff.current;
    const d = c && c.desc;
    const f = this.driver && this.driver.last;
    const st = (f && f.status) || {};
    return {
      text: (d && d.text) || '',
      cid: (d && d.cid) || '',
      playing: this.isPlaying(),
      source: c ? (c.prepared.source === 'render' ? 'stream' : 'engine') : '',
      section: this.pos.section || '',
      bar: this.pos.songBar || 0,
      bars_in_section: this.pos.sectionBars || 0,
      phase: st.bar_in_phrase ?? 0,
      presence: this.presence.snapshot(),
      ts: new Date().toISOString(),
    };
  }

  async init() {
    const q = new URLSearchParams(location.search);
    // the JS stand-in for the module is for development on this machine only, as the editor's
    this.mock = q.get('mock') === '1' && isLoopbackHost(location.hostname);
    if (!EMBED) this.load();
    this.pos = {};
    this.presence.attach(window);
    this.presence.onMediaKey = (a) => {
      if (a === 'play') this.start();
      else if (a === 'pause' || a === 'stop') this.stopAll();
      else if (a === 'nexttrack') this.skip();
      else if (a === 'previoustrack') this.prev();
    };
    const share = parseShare(q);
    let text = share.text || DEFAULT_STATION;
    if (share.cid) {
      this.wantCid = share.cid;
      try {
        text = (await this.api.getProgram(share.cid)).text;
      } catch (e) {
        this.say(`The station ${shortCid(share.cid)} is not stored here (${describeError(e).title}): this is the default station.`);
        this.wantCid = null;
      }
    }
    this.state = initialState({ text, n: share.n });
    this.keys();
    this.changed();
    if (EMBED) {
      // a station that does not check is the default one, so that the box still plays
      if (!await this.ask() && text !== DEFAULT_STATION) { this.state = initialState(); await this.ask(); }
      return;
    }
    // the tab's session: the queue lives with it
    this.session = new SessionLink(this);
    this.session.start();
    // a queue handed over from the editor's "Up next" (/radio?queue=<cid>,<cid>)
    const handed = (q.get('queue') || '').split(',').map((s) => s.trim()).filter(Boolean).slice(0, 20);
    if (handed.length) this.whenSession(() => this.queueWrite({ action: 'add', items: handed.map((cid) => ({ cid })) }, `Added ${handed.length} from the editor's queue.`));
    clearInterval(this.pollTimer);
    this.pollTimer = setInterval(() => this.pollRenders(), 500);
    await this.beatscriptP;
    const ok = await this.ask();
    if (ok && this.wantCid && this.state.cid !== this.wantCid) this.say(`Careful: the link names ${shortCid(this.wantCid)}, but its text is the station ${shortCid(this.state.cid)}.`);
  }

  /** The engine's module, asked for once. */
  load() {
    this.beatscriptP = this.beatscriptP || loadBeatscript({ mock: this.mock }).then((b) => { this.beatscript = b; return b; }).catch((e) => {
      this.beatscriptError = e;
      console.warn('beatscript: the module did not load', e);
      return null;
    });
    return this.beatscriptP;
  }

  whenSession(fn) {
    if (this.session && this.session.id) return fn();
    const t = setInterval(() => { if (this.session && this.session.id) { clearInterval(t); fn(); } }, 200);
    setTimeout(() => clearInterval(t), 15000);
    return null;
  }

  // ---- the station's answer ------------------------------------------------------------------------------------------------

  /** The wasm's beatscript_station when the module has it, else the server's (the same JSON either way). */
  async call(req) {
    if (this.beatscript && this.beatscript.station) return this.beatscript.station(req);
    return this.api.station(req);
  }

  /**
   * Ask for the station at the state's N (and apply a retune, if `request` carries one): track N, a few after it, and the
   * segue after N. The latest ask wins. `restart`: what plays swaps to the answer's track N (a retune, a new position);
   * otherwise the playing item plays on and only what is next is looked at again.
   */
  async ask({ request = null, restart = false } = {}) {
    const req = request || stationRequest(this.state, { count: AHEAD + 1 });
    if (request) req.count = Math.min(AHEAD + 1, maxN((this.state.knobs && this.state.knobs.step)) - req.n + 1) || 1;
    const seq = ++this.seq;
    this.waiting = true;
    this.changed();
    let ans;
    try {
      ans = await this.call(req);
    } catch (e) {
      const d = describeError(e);
      ans = { ok: false, error: e && e.status === 404 ? 'this server does not answer for stations yet (POST /api/station)' : d.title, diagnostics: (e && e.details && e.details.diagnostics) || [] };
    }
    if (seq !== this.seq) return false;
    const { state, error } = applyAnswer(this.state, ans);
    this.state = state;
    this.waiting = false;
    if (error) {
      this.say([error.message, ...error.diagnostics.slice(0, 1).map(diagLine)].join(': '));
    } else {
      this.ahead = (Array.isArray(ans.tracks) ? ans.tracks : []).filter((t) => t.n > this.state.n);
      for (const t of [this.state.now, ...this.ahead]) if (t && t.cid) this.learn(t.cid, t.text);
      this.updateUrl();
      if (restart) this.failed.clear(); // (the keys of the station before)
      if (restart && this.state.now && this.isPlaying()) this.swap(this.stationDesc(this.state.now));
      else if (restart && this.starting) this.restart = true;
      else this.handoff.refresh();
    }
    this.changed();
    return !error;
  }

  /** What plays gives way to `desc`: over the bridge, on a bar line (Handoff.swap); after a pause it starts. */
  swap(desc) {
    if (this.handoff.paused) return this.start(desc);
    this.picked = desc;
    return this.handoff.swap(desc);
  }

  /**
   * A retune ({knob: value | "+1" | "-1"}): refused here first when it turns a locked knob; N stays. What was chosen is in
   * `coming` before anything is worked out, so that the page can show it at once.
   */
  async tune(changes) {
    this.presence.touch();
    const r = retuneRequest(this.state, changes, { genres: this.genres() });
    if (!r.ok) { this.say(r.error); return false; }
    const coming = this.coming = { genre: r.knobs.genre, tempo: r.knobs.tempo };
    this.changed();
    await painted();
    const ok = await this.ask({ request: r.request, restart: true });
    if (this.coming === coming && (!ok || !(this.isPlaying() || this.starting))) { this.coming = null; this.changed(); }
    return ok;
  }

  /** The genres to choose from: the generator's own list (the engine's, for the version the station says), and the station's own. */
  genres() {
    const engine = this.beatscript && this.beatscript.genres;
    const at = `${!!engine}|${this.state.text}`;
    if (this.genresAt !== at) {
      const p = parseStation(this.state.text);
      const list = p.ok && engine ? engine(Number(p.generator.slice(4))) : [];
      const all = Array.isArray(list) && list.length ? list : SEEDED_GENRES;
      this.genresAt = at;
      this.genreList = p.ok && !all.includes(p.knobs.genre) ? [p.knobs.genre, ...all] : [...all];
    }
    return this.genreList;
  }

  /** Another genre: the station next door, at the same position (or this one, when a queued item of another genre plays). */
  async pickGenre(genre) {
    const k = this.state.knobs;
    if (!k || !genre || genre === (this.coming || this.sign).genre) return null;
    if (genre !== k.genre) return this.tune({ genre });
    this.presence.touch();
    this.coming = { genre, tempo: k.tempo };
    this.changed();
    return this.ask({ restart: true });
  }

  toggleLockOf(knob) {
    this.presence.touch();
    this.state = { ...this.state, locks: toggleLock(this.state.locks, knob) };
    this.changed();
  }

  goto(n) {
    this.presence.touch();
    const s = stepTo(this.state, n);
    if (s === this.state) return null;
    this.state = s;
    this.changed();
    return this.ask({ restart: true });
  }

  updateUrl() {
    if (EMBED) return; // the frame's address is its page's
    try { history.replaceState(null, '', this.href()); } catch { /* a sandboxed frame */ }
  }

  href() {
    const url = shareUrl(this.state);
    // the same page is the radio's box (/boxes/radio/): an address there stays there, inside the installed app
    return `${location.pathname.startsWith('/boxes/radio') ? url.replace(/^\/radio/, '/boxes/radio/') : url}${this.mock ? '&mock=1' : ''}`;
  }

  // ---- what plays next (handoff-model's provider) -------------------------------------------------------------------------

  /** The play order from here: the queue's items, else the segue after a station track, else the station's next track. */
  plan() {
    // station-model.js playOrder: the same order <beatscript-radio> (the player package) plays
    const cur = this.handoff.current && this.handoff.current.desc;
    const queue = this.queue && !this.queue.paused_reason ? this.queue.up_next || [] : [];
    return playOrder(this.state, { current: cur, ahead: this.ahead, queue, started: this.stationStarted }).map((e) => (
      e.kind === 'queue' ? this.queueDesc(e.item) : e.kind === 'segue' ? this.segueDesc(e.segue) : this.stationDesc(e.track)));
  }

  upcoming() {
    if (this.picked && !this.failed.has(this.picked.key)) return this.picked;
    return this.plan().find((d) => !this.failed.has(d.key)) || null;
  }

  learn(cid, text, extra = {}) {
    if (!cid) return;
    const m = this.meta.get(cid) || {};
    if (text && !m.text) {
      m.text = text;
      m.title = m.title || nameOf(text);
      m.genre = m.genre || genreOf(text);
      m.bpm = m.bpm || tempoOf(text);
      m.key = m.key || keyOf(text);
    }
    Object.assign(m, extra);
    this.meta.set(cid, m);
  }

  stationDesc(t) {
    const k = this.state.knobs || {};
    return this.desc({ key: `s:${t.n}`, kind: 'track', n: t.n, cid: t.cid, text: t.text, title: trackTitle({ genre: k.genre }, t), name: trackName(k.genre, t.name), genre: k.genre, tempo: k.tempo, keyName: k.key });
  }

  segueDesc(s) {
    const k = this.state.knobs || {};
    const into = [this.state.now, this.state.next, ...this.ahead].find((t) => t && t.n === s.to);
    return this.desc({ key: `g:${s.from}`, kind: 'segue', n: s.from, cid: s.cid, text: s.text, title: segueTitle({ genre: k.genre }, s, into), name: `into ${trackName(k.genre, into && into.name) || 'the next track'}`, genre: k.genre, tempo: k.tempo, keyName: k.key });
  }

  queueDesc(it, { pick = false } = {}) {
    const m = this.meta.get(it.cid) || {};
    return this.desc({ key: `q:${it.id}`, kind: 'queue', id: it.id, cid: it.cid, example: it.example, title: it.title || m.title || shortCid(it.cid || ''), item: it, pick, bars: it.bars, minutes: it.minutes });
  }

  /** A descriptor: what it is, and prepare(), which resolves it (the render when it plays from one, else a compiled run). */
  desc(d) {
    const self = this;
    d.prepare = async () => {
      const text = d.text || await self.textOf(d);
      d.text = text;
      await self.calm();
      self.learn(d.cid, text);
      const m = self.meta.get(d.cid) || {};
      d.tempo = d.tempo || m.bpm;
      d.musicKey = d.keyName || m.key;
      d.genre = d.genre || m.genre;
      const report = self.reportOf(d.cid, text);
      const render = d.cid ? self.tracker.get(d.cid) : { state: 'none' };
      const from = playSource(self.mode, render);
      if (from === 'render') return { source: 'render', url: render.url, report, text };
      await self.ready();
      const run = self.beatscript.newRun();
      const res = run.eval(text);
      if (!res || !res.ok) {
        run.free();
        // the reason is an error: a warning or a note (info, hint, style) never stops a program
        const e = ((res && res.diagnostics) || []).find((x) => severityKind(x.severity) === 'error');
        throw new Error(`${d.title || 'the next item'} does not play here${e ? `: ${diagLine(e)}` : ''}`);
      }
      return { source: 'live', run, res, report, text };
    };
    return d;
  }

  /**
   * Compiling holds the page up for a tenth of a second or so. What comes after an item that has just been started waits until that
   * one sounds (the engine needs the page to start it); what the bridge is playing for does not wait.
   */
  async calm() {
    const w = this.liveWatch;
    while (w && w === this.liveWatch && !w.heard && !this.handoff.bridging) await new Promise((r) => setTimeout(r, TICK_MS));
  }

  /** A queue item's text: an example's by name, else the stored program's by CID (cached). */
  async textOf(d) {
    if (d.cid && this.texts.has(d.cid)) return this.texts.get(d.cid);
    let text;
    if (d.example) text = await this.api.exampleText(d.example);
    else text = (await this.api.getProgram(d.cid)).text;
    if (d.cid) this.texts.set(d.cid, text);
    return text;
  }

  /** The check report of a program (tempo, seconds, sections, loops), once per CID. */
  reportOf(cid, text) {
    const m = (cid && this.meta.get(cid)) || {};
    if (m.report) return m.report;
    let rep = null;
    try { rep = this.beatscript ? this.beatscript.check(text) : null; } catch { rep = null; }
    if (rep && cid) {
      const plan = this.planOf(text, rep);
      this.learn(cid, text, { report: rep, bpm: rep.tempo || m.bpm, plan });
    }
    return rep;
  }

  /**
   * One pass of a program on its clock (render-model.js renderPlan, on the engine's: its BeatscriptTimeline's, the tempo map the
   * server's render is timed on too): its length, and the clock a render's place in the song and the queue's minutes read. null when the
   * engine will not build the program's Timeline (then the radio knows no section, never a guess).
   */
  planOf(text, rep) {
    const bs = this.beatscript;
    let tl = null;
    try { tl = bs && bs.newTimeline && typeof text === 'string' ? bs.newTimeline(text) : null; } catch { tl = null; }
    if (!tl) return null;
    try {
      return renderPlan(rep, RENDER_LIMITS, tl.clock());
    } catch {
      return null; // a module from before the engine's clock (its JS and wasm deployed apart)
    } finally {
      tl.free();
    }
  }
  /** An item starts: the station's N moves on; a queue item is taken from the queue (the server decides, by presence). */
  commit(d) {
    this.failed.delete(d.key);
    this.coming = null;
    this.picked = null;
    this.lastAdvanceAt = this.presence.now();
    if (d.kind === 'track') {
      this.stationStarted = true;
      if (d.n !== this.state.n) {
        this.state = trackStarted(this.state, d.n);
        this.updateUrl();
        this.ask();
      }
    } else if (d.kind === 'queue' && this.session && this.session.id) {
      const reason = d.pick ? 'pick' : 'ended';
      this.api.queueNext(this.session.id, { reason, presence: this.presence.snapshot(), item: d.id }).then((r) => {
        if (r && r.queue) this.setQueue(r.queue);
        if (r && !r.item && r.queue && r.queue.paused_reason) {
          this.halt();
          this.say(pauseMessage(r.queue.paused_reason), true);
        }
      }).catch((e) => this.say(`The queue did not answer: ${describeError(e).title}`));
    }
    this.changed();
  }

  verdict() {
    const interacted = this.presence.lastInteraction > this.lastAdvanceAt;
    if (interacted) this.auto = 0;
    const why = pauseReason(this.presence.snapshot(), { auto: this.auto, interactedSinceAdvance: interacted });
    if (why) this.say(pauseMessage(why), true);
    else this.auto++;
    return why;
  }

  listening() {
    return !pauseReason(this.presence.snapshot(), { auto: 0, interactedSinceAdvance: true });
  }

  // ---- the sound ------------------------------------------------------------------------------------------------------------

  /** The module and the engine, once: the engine only after a click (the browser's autoplay rule). */
  async ready() {
    await this.load();
    if (!this.beatscript) throw new Error('the player did not load here: the station can be read but not played');
    if (!this.ctx) throw new Error('press play first');
    if (!this.analyser) {
      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 256;
      this.analyser.smoothingTimeConstant = 0.7;
      this.analyser.connect(this.ctx.destination);
      // every sound of the station (the engine's, a render's, a segue's) meets here; the listener's EQ is on all of it
      this.mix = this.ctx.createGain();
      this.mix.connect(this.analyser);
      if (!this.mock) {
        this.eqStage = new ListenerEqStage({
          context: this.ctx, source: this.mix, destination: this.analyser,
          module: async () => WebAssembly.compile(await (await fetch(this.beatscript.wasmUrl)).arrayBuffer()),
          onState: (s) => { if (s === 'unavailable' && this.onNoEq) this.onNoEq(); },
        });
        this.eqStage.set(listenerEq());
      }
    }
    if (!this.engine) {
      const engine = this.mock
        ? await (await import('./wasm-mock.js')).createMockEngine({ context: this.ctx })
        : await createEngine({ context: this.ctx, wasmUrl: this.beatscript.wasmUrl, destination: this.mix });
      await engine.ready;
      if (engine.autoMaster) engine.autoMaster(autoMasterOn());
      if (engine.on) {
        engine.on('error', (e) => { if (e && e.message) this.say(e.message); });
        // the worklet's own report keeps the runtime serviced while timers are throttled (a hidden tab)
        engine.on('grid', () => this.tick());
      }
      this.engine = engine;
      this.src = new EngineSource(engine);
      this.driver = new Driver(this.beatscript);
    }
  }

  audioEl() {
    if (!this.audio) {
      const a = new Audio();
      a.preload = 'auto';
      a.addEventListener('error', () => { if (this.playingFrom === 'render') this.say('The render did not play here: going on live.'); });
      try { this.ctx.createMediaElementSource(a).connect(this.mix); } catch { /* no Web Audio route: it plays on its own */ }
      this.audio = a;
    }
    return this.audio;
  }

  soundPlay(p, d) {
    this.pos = {};
    this.startedAt = this.ctx ? this.ctx.currentTime : 0;
    if (p.source === 'render') {
      if (this.driver) this.driver.stopSound();
      const a = this.audioEl();
      a.src = p.url;
      a.currentTime = 0;
      a.play().catch((e) => this.say(`The render did not start: ${e.message}`));
      this.playingFrom = 'render';
    } else {
      if (this.audio) this.audio.pause();
      this.driver.adopt(p.run, p.text, p.res, this.src);
      p.run = null; // the driver has it now
      this.playingFrom = 'live';
    }
    // a live item is watched until the engine plays it (watchLive)
    this.liveWatch = p.source === 'render' ? null : { key: d.key, since: Date.now(), heard: false, tries: 0 };
    const rep = p.report || {};
    const known = d.cid && this.meta.get(d.cid);
    this.plan_ = (known && known.plan) || this.planOf(p.text, rep);
    const clock = this.plan_ ? this.plan_.clock : null;
    this.target = d.kind === 'queue' ? playBars(d.item, rep, clock) : playBars(null, rep, clock);
    this.quiet();
    this.changed();
  }

  /** A bridge: hot-reloaded into the running program (it lands on the next bar), or started fresh after a render. */
  soundBridge(text) {
    if (this.audio && this.playingFrom === 'render') this.audio.pause();
    if (!this.driver) return;
    const res = this.driver.evaluate(text, this.src);
    if (!res || !res.ok) console.warn('beatscript radio: the bridge did not compile', res && res.diagnostics);
    this.playingFrom = 'live';
    this.target = null;
    this.startedAt = this.ctx ? this.ctx.currentTime : 0;
    this.changed();
  }

  soundStop() {
    if (this.driver) this.driver.stopSound();
    if (this.audio) this.audio.pause();
    this.playingFrom = null;
    this.liveWatch = null;
    this.pos = {};
  }

  /**
   * Never dead air: a live item the engine has not started LIVE_STALL_MS after it was asked (no grid: nothing sounds, the
   * clock stays at 0:00) is not left there. Its render when it is ready (and the mode allows one), else it is started again
   * on a fresh run, once; else the player goes on to what is next. Says so, on the page and in the console. True when it acted.
   */
  watchLive(f) {
    const w = this.liveWatch;
    if (!w || w.heard || this.handoff.bridging) return false;
    if (f && f.grid) { w.heard = true; return false; }
    if (Date.now() - w.since < LIVE_STALL_MS) return false;
    const c = this.handoff.current;
    if (!c || c.desc.key !== w.key) { this.liveWatch = null; return false; }
    const d = c.desc;
    const text = c.prepared.text;
    const report = c.prepared.report;
    const r = d.cid ? this.tracker.get(d.cid) : { state: 'none' };
    console.warn(`beatscript radio: ${d.title || d.key} has not started on the live engine after ${LIVE_STALL_MS} ms`);
    if (this.mode !== 'live' && r.state === 'ready' && r.url) {
      this.say('That was slow to start: playing the recording of it.');
      c.prepared = { source: 'render', url: r.url, report, text };
      this.soundPlay(c.prepared, d);
      return true;
    }
    if (w.tries < 1 && this.beatscript && text) {
      const run = this.beatscript.newRun();
      const res = run.eval(text);
      if (res && res.ok) {
        this.say('Slow to start. Trying again.');
        // stopped first, so the new run starts on an engine with nothing playing
        this.driver.stopSound();
        c.prepared = { source: 'live', run, res, report, text };
        this.soundPlay(c.prepared, d);
        this.liveWatch.tries = w.tries + 1;
        return true;
      }
      run.free();
    }
    this.say('That one did not start: going on to the next.');
    this.liveWatch = null;
    this.driver.stopSound();
    this.handoff.boundary();
    return true;
  }

  // ---- the transport ------------------------------------------------------------------------------------------------------

  toggle() {
    if (this.starting) return;
    if (this.isPlaying() && !this.handoff.paused) this.stopAll();
    else this.start();
  }

  async start(desc = null) {
    this.presence.touch();
    this.starting = true;
    // in a frame another box may be started while this one loads: a stop then ends the start too, so that it does not come up over it
    const go = this.go = {};
    const off = () => EMBED && this.go !== go;
    // the context is made and resumed inside the click
    if (!this.ctx) this.ctx = new AudioContext({ latencyHint: 'playback' });
    const resumed = this.ctx.resume();
    this.say('Loading…', true);
    try {
      await resumed;
      await this.ready();
      if (off()) return;
      this.auto = 0;
      this.lastAdvanceAt = this.presence.now();
      clearInterval(this.timer);
      this.timer = setInterval(() => this.tick(), TICK_MS);
      // "Still listening?": the queue's pause is lifted by this interaction, and the next item plays
      if (EMBED && !this.state.now) await this.ask(); // it had no answer when the page opened
      if (off()) return;
      const d = desc || this.resumeDesc();
      if (!d) { this.say('Waiting for the station…', true); return; }
      await this.handoff.start(d);
      if (off()) { if (!this.go) this.halt(); return; }
      this.quiet();
      // tuned while it started: what was chosen is what plays
      if (this.restart && this.state.now) this.swap(this.stationDesc(this.state.now));
    } catch (e) {
      this.say(String((e && e.message) || e), true);
    } finally {
      this.restart = false;
      if (!off() || !this.go) this.starting = false;
      this.changed();
    }
  }

  /** What Play plays: the item a pause stopped before, else the queue's next, else the station's track N. */
  resumeDesc() {
    if (this.handoff.paused && this.handoff.next && this.handoff.next.state !== 'failed') return this.handoff.next.desc;
    if (this.queue && (this.queue.up_next || []).length) return this.queueDesc(this.queue.up_next[0]);
    return this.state.now ? this.stationDesc(this.state.now) : null;
  }

  /** Next: what is next now (a ready one swaps at once; one still resolving is bridged to). */
  skip(item) {
    this.presence.touch();
    if (!this.isPlaying()) return;
    if (item && this.queue) {
      const it = (this.queue.up_next || []).find((x) => x.id === item || x.cid === item);
      if (it) return this.start(this.queueDesc(it, { pick: true }));
    }
    this.handoff.boundary();
  }

  prev() {
    this.presence.touch();
    const cur = this.handoff.current && this.handoff.current.desc;
    if (cur && cur.kind === 'track' && cur.n > 0) return this.goto(cur.n - 1);
    if (this.state.n > 0) return this.goto(this.state.n - 1);
    return null;
  }

  /** Stop the sound, keep the radio's place. */
  halt() {
    clearInterval(this.timer);
    this.timer = 0;
    this.handoff.stop();
  }

  stopAll() {
    this.go = null;
    if (EMBED) this.starting = false;
    this.halt();
    this.coming = null;
    this.picked = null;
    this.quiet();
    this.changed();
  }

  /** A program sent by an assistant (MCP eval or load): it plays now, a one-off; the queue and the station go on after it. */
  playText(text, title, cid = null) {
    const c = cid || (this.beatscript && this.beatscript.check(text) || {}).cid || null;
    this.learn(c, text);
    this.start(this.desc({ key: `x:${c || Date.now()}`, kind: 'one', cid: c, text, title: title || nameOf(text) || 'from an assistant' }));
  }
  tick() {
    if (!this.isPlaying()) return;
    let bar = 0;
    let ended = false;
    if (this.playingFrom === 'render' && this.audio) {
      const plan = this.plan_;
      // the engine's status words at the audio's second (its tempo map, its sections); no plan: no song position
      const st = plan ? statusAt(this.audio.currentTime || 0, plan) : { song_bar: 1 };
      bar = st.song_bar - 1;
      ended = this.audio.ended;
      this.pos = { section: st.section || '', sectionBars: st.section_bars, songBar: st.song_bar };
    } else if (this.driver) {
      const f = this.driver.tick();
      if (!f) return;
      if (this.watchLive(f)) return;
      const st = f.status || {};
      bar = Math.max(0, st.bar || 0);
      ended = !!st.ended;
      this.pos = { section: st.section || '', sectionBars: st.section_bars, songBar: st.song_bar ?? bar + 1 };
    }
    this.handoff.frame({ bar });
    if (!this.handoff.bridging && this.handoff.current) {
      if (ended || (this.target != null && bar >= this.target)) this.handoff.boundary();
    }
  }

  // ---- render statuses: asked sparingly; one render started, for what is next, while someone listens ------------------------------

  async pollRenders() {
    const now = Date.now();
    const tracker = this.tracker;
    const plan = this.plan().filter((d) => d.cid).slice(0, LOOK);
    tracker.want(plan.map((d) => d.cid));
    for (const cid of tracker.due(now, { hidden: document.visibilityState === 'hidden' })) {
      this.api.renderStatus(cid, autoMasterOn()).then((answer) => tracker.settle(cid, Date.now(), { answer }), (error) => tracker.settle(cid, Date.now(), { error }));
    }
    if (this.isPlaying()) {
      const r = renderToStart(plan.map((d) => ({ cid: d.cid, kind: d.kind, render: tracker.get(d.cid) })), { listening: this.listening() });
      if (r) {
        // a queued program is stored (its CID is its URL); a station track is not, so its URL carries its text
        const m = this.meta.get(r.cid) || {};
        if (r.kind === 'queue') this.startRender(r.cid, null);
        else if (m.text) this.startRender(r.cid, m.text);
      }
    }
  }

  /** Whether this page's visitor may store a program: signed in, with a confirmed email. Asked once a page load. */
  mayStore() {
    this.storeAsked = this.storeAsked || (async () => {
      const me = await this.api.me();
      return !!(me && me.user) && mayPublish(await this.api.email());
    })().catch(() => false);
    return this.storeAsked;
  }

  /**
   * Start a render on the server: GET the Opus stream and read it to its end (the server renders as it streams, and stops
   * when its last reader goes). A station track is not stored, so its URL carries its text (`<cid>.<packed>`).
   */
  async startRender(cid, text) {
    if (this.rendering && this.rendering.has(cid)) return;
    if (text && !(await this.mayStore())) return; // a station's track is stored to be rendered: without that right the engine plays it
    if (this.rendering && this.rendering.has(cid)) return;
    this.rendering = this.rendering || new Set();
    this.rendering.add(cid);
    this.tracker.mark(cid, { state: 'queued', mine: true });
    const master = autoMasterOn();
    const tracker = this.tracker; // (the switch turned while it renders: this render is the old setting's)
    let url = this.api.renderUrl(cid, 'opus', 44100, master);
    try {
      if (text && this.beatscript) {
        const sh = this.beatscript.share(text);
        const packed = sh && sh.ok && typeof sh.url === 'string' ? (sh.url.split('#')[1] || '').split('~')[0].split('.').slice(1).join('.') : '';
        if (packed && sh.cid === cid) url = `/api/render/${cid}.${packed}?format=opus&v=${RENDER_VERSION}${master ? '' : '&master=off'}`;
      }
      const res = await fetch(url);
      if (!res.ok) throw Object.assign(new Error(`render: HTTP ${res.status}`), { status: res.status });
      this.tracker.mark(cid, { state: 'rendering', mine: true, seconds: Number(res.headers.get('X-Btw-Seconds')) || null });
        const reader = res.body.getReader();
      for (;;) { const { done } = await reader.read(); if (done) break; }
      tracker.mark(cid, { state: 'ready', mine: false, url: this.api.renderUrl(cid, 'opus', 44100, master) });
    } catch (e) {
      // a 429 (busy) is not a failure: it stays queued and is asked again later
      if (e && e.status === 429) this.tracker.mark(cid, { state: 'none', mine: false });
      // (signed out since it was asked, or the address was taken off)
      else if (text && e && (e.status === 401 || e.status === 403)) { this.storeAsked = Promise.resolve(false); this.tracker.mark(cid, { state: 'none', mine: false }); }
      else this.tracker.mark(cid, { state: 'failed', mine: false, error: String((e && e.message) || e) });
    } finally {
      this.rendering.delete(cid);
      }
  }

  // ---- the queue ------------------------------------------------------------------------------------------------------------

  setQueue(v) {
    if (!v || typeof v !== 'object') return;
    this.queue = v;
    for (const it of v.up_next || []) if (it.cid && !this.meta.has(it.cid)) this.fetchMeta(it);
    this.handoff.refresh();
    this.changed();
  }

  /** What the page says of a queued program: its title, genre, tempo and key (its text, fetched once). */
  async fetchMeta(it) {
    this.meta.set(it.cid, this.meta.get(it.cid) || { title: it.title || '' });
    try {
      const text = await this.textOf(it);
      this.learn(it.cid, text);
    } catch { /* it is shown by what is known */ }
    this.changed();
  }

  async queueWrite(body, done) {
    if (!this.session || !this.session.id) return this.say('The tab has no session yet: try again in a moment.');
    this.presence.touch();
    try {
      const r = await fetch(`/api/session/${encodeURIComponent(this.session.id)}/queue`, { method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
      const j = await r.json().catch(() => null);
      if (!r.ok) throw Object.assign(new Error((j && j.error && j.error.message) || (j && j.message) || `HTTP ${r.status}`), { status: r.status });
      if (j && j.queue) this.setQueue(j.queue);
      if (done) this.say(done);
      return true;
    } catch (e) {
      this.say(String(e.message || e));
      return false;
    }
  }

  // ---- what the page reads ----------------------------------------------------------------------------------------------------

  /** What plays, or what a press would play: {genre, title, name, tempo, key, text}. */
  get sign() {
    const c = this.handoff.current;
    const k = this.state.knobs || {};
    const d = (c && c.desc) || (this.state.now ? this.stationDesc(this.state.now) : null);
    if (!d) return { genre: k.genre || '', title: '', name: '', tempo: k.tempo, key: k.key || '', text: '' };
    return { genre: d.genre || '', title: d.title || '', name: d.name || trackName(d.genre, d.title), tempo: d.tempo, key: d.musicKey || d.keyName || '', text: d.text || '' };
  }

  /** What is queued, by title. */
  get queued() {
    return ((this.queue && this.queue.up_next) || []).map((it) => it.title || (this.meta.get(it.cid) || {}).title || it.example || shortCid(it.cid || ''));
  }

  clearQueue() { return this.queueWrite({ action: 'clear' }, 'The queue is clear: the station plays on.'); }

  /** Something to tell the listener, on the page's line: for a few seconds, or `stay`, until it is no longer so (quiet). */
  say(text, stay = false) {
    this.notice = { text, stay };
    if (this.onSay) this.onSay(text, stay);
  }

  quiet() {
    if (this.notice && this.notice.stay) this.say('');
  }

  changed() {
    if (this.session) this.session.dirty = true;
    if (this.onChange) this.onChange();
  }

  /** Escape stops, the space bar starts and stops (a dialog and a control keep their own keys). */
  keys() {
    document.addEventListener('keydown', (e) => {
      if (e.target.closest && e.target.closest('input, textarea, select')) return;
      if (e.key === 'Escape' && this.isPlaying()) this.stopAll();
      else if (e.key === ' ' && !e.target.closest('button, a')) { e.preventDefault(); this.toggle(); }
    });
    document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible' && !EMBED) this.pollRenders(); });
  }
}

/** The page has drawn what changed (or is hidden, and draws nothing). */
const painted = () => new Promise((done) => { requestAnimationFrame(() => setTimeout(done)); setTimeout(done, 80); });

const radio = new Radio();
window.__radio = radio; // the owl's, and the browser tests'
radio.init().catch((e) => {
  console.error('beatscript radio:', e);
  radio.say(String((e && e.message) || e), true);
});
