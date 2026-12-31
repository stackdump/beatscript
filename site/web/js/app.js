// The page. One App wires the editor, the checker, the driver (BeatscriptRun + a clock), the marker painter,
// the header, the transport and the server. The same renderFrame(now) paints every frame: in the page
// it is called from requestAnimationFrame with the wall clock, in record mode (?clock=manual) from
// window.__beatscript.frame() (also window.__btw) with a fake clock, and nothing in it depends on which.

import { activeMode, MODE_TABS } from './modes-model.js';
import { wireDrawerSize } from './drawer-size.js';
import { loadBeatscript } from './wasm.js';
import { makeApi } from './api.js';
import { Editor } from './editor.js';
import { MarkerPainter } from './markers.js';
import { deriveModel } from './markers-model.js';
import { Follow } from './follow.js';
import { Driver, EngineSource, VirtualSource, ManualClock } from './driver.js';
import { StreamPlayer } from './stream-player.js';
import { RenderPlayer, RenderSource, RenderCache } from './render-player.js';
import { autoMasterOn, autoMasterSwitch } from './auto-master.js';
import { EqWrites, ListenerEqStage, clampDb, eqBandsSet, eqIsFlat, eqText, listenerEq, listenerEqControls } from './listener-eq.js';
import { headerModel, programName, arrangePlay, arrangeLabel } from './header-model.js';
import { readProgramView, defineProgramView } from './program-ld.js';
import { reportedMixer } from './mixer-model.js';
import { chooseSource, renderEndedMessage, storedSource, stuttering, STUTTER_HINT, transportStatus, transportTempo, sourceNote } from './source-model.js';
import { describeError, diagLine, diagDetails, diagMessage, collapse, summary, ApiError, severityKind, isProblem, problemBadge } from './errors.js';
import { suggestionsFor } from './suggest.js';
import { h, debounce, fmtTime, shortCid, accountKind, mapCaret, clamp, CID_RE, MAX_LOAD_TEXT, trunc, cleanName, isLoopbackHost, marksPrivate, namesAudio, notForDistribution } from './util.js';
import { fragmentOf, guardLink } from './link.js';
import { Resolver } from './closure.js';
import { ClockSource } from './clock-client.js';
import { lineStarts, lineOf, makeByteMapper, spanRange } from './geometry.js';
import { early, install } from './record.js';
import { pageMode } from './stage-model.js';
import { installStage } from './stage.js';
import { openShared, installPwa } from './pwa.js';
import { Background } from './background.js';
import { installKeyHint } from './keyhint.js';
import { PresenceTracker, UpNext, pauseMessage } from './queue-model.js';
import { Assist } from './assist.js';
import { BlocksView } from './blocks.js';
import { TimelineView } from './timeline.js';
import { Fit } from './fit.js';
import { Scrubber } from './scrub.js';
import { prefGet, prefSet, prefRemove } from './prefs.js';
import { STARTER } from './starter.js';
import { Hero } from './landing.js';
import { heroShows } from './landing-model.js';
import { LANDING_TRACK } from './landing-track.js';
import { groupExamples, exampleGroup, exampleLabel } from './examples-model.js';
import { storedText } from './provenance-model.js';
import { LocalAudio, pickFile } from './local-audio.js';
import { insertion, missingWords } from './local-audio-model.js';
import { mayHaveAudio } from './audio-deck.js';
import { Library, lineAtBeat, sectionLine } from './library.js';
import { mayPublish } from './account.js';
import { barBeat, markLabel, markBeat, programMeta, parseBarHash, shortCid as libCid } from './library-model.js';

/** Whether a program's text has spoken samples (`sample NAME from say "..."`): the same test as speech.js `mentions`, here so a
 *  program without them never loads that module. */
const speaks = (text) => typeof text === 'string' && /\bfrom\s+say\s+"/.test(text);

/** What a program with spoken samples gets where they do not play (every public site): the rest of it plays. */
const SPEECH_LOCAL_ONLY = 'Spoken samples (from say "…") are local only: this site does not play them. The rest of the program plays. For a voice that plays here, use the formant voice: deck B: sing "hands up" on melody';

const $ = (id) => document.getElementById(id);

export class App {
  constructor() {
    const q = new URLSearchParams(location.search);
    this.q = q;
    // the JS stand-in for the module (no real CIDs, a line-shape check) is for development: a link cannot switch it on elsewhere
    this.mock = q.get('mock') === '1' && isLoopbackHost(location.hostname);
    // record mode (?record=1) and the stage view (?view=stage) are one chrome-less mode with two entry points (stage-model.js)
    const mode = pageMode(q);
    this.record = mode.record;
    this.stage = mode.stage;
    this.manual = mode.manual;
    this.reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
    this.api = makeApi();
    this.beatscript = null;
    this.driver = null;
    this.follow = new Follow();
    this.follow.on = prefGet('follow', '1') !== '0';
    this.ctx = null; this.master = null; this.analyser = null;
    this.engine = null; this.engineSrc = null; this.engineState = 'idle'; this.engineError = '';
    this.sourcePref = storedSource(prefGet('source', 'auto')); // the person's choice, kept per browser
    this.renderCache = new RenderCache(); // renders by CID: a program plays again without rendering until its CID changes
    this.wasmModule = null; // the compiled beatscript_bg.wasm the render worker is handed (compiled on the first render)
    this._renderEpoch = 0;
    this.info = null; this.examples = [];
    this.report = null; // the check of the text in the editor
    this.engineNotes = new Set(); // what the in-browser engine ignored of the program it plays (engine-calls.js): shown with the problems
    this.evalReport = null; // the check of the text the running program was evaluated from
    this.cid = null; this.name = ''; this.stored = new Set();
    this.user = null;
    this.mail = null; // the account's email state (account.js): what says whether this page may store a program
    this.player = null;
    this.clock = null; // ManualClock in record mode
    this.runId = 0; this._lastRun = null;
    this.busy = false;
    // bumped by every play request and every stop: a play (or a generation, generate.js) still on its way when it moves on is
    // no longer wanted, and lets go without a sound or an error (play)
    this.playSeq = 0;
    this._playRun = null; // the play under way: {seq, done}
    this._playNext = null; // the press waiting for that one to let go (its seq)
    this.timeScale = 1;
    this.edgesSig = '';
    this._last = {};
    this.listeners = new Set();
    this.bg = null; // the page in the background (background.js): not made in record mode's manual clock
    // the up-next queue (queue-model.js): written over MCP only, shown read-only, advanced under the presence rules
    this.presence = new PresenceTracker({ doc: typeof document !== 'undefined' ? document : null, audio: () => (this.ctx ? this.ctx.state : 'none') });
    this.upNext = new UpNext({
      presence: this.presence,
      request: (body) => (this.session && this.session.id ? this.api.queueNext(this.session.id, body) : Promise.resolve(null)),
      play: (item) => this.playQueued(item),
      paused: (why, err) => this.queuePaused(why, err),
      onChange: () => this.renderUpNext(),
    });
    this._queuedItem = null;
    // the drafts built here and the marks made while listening (library.js): this browser's copy, synced to the account when signed in
    this.library = new Library(this);
    // the person's own audio files, in this browser only (local-audio.js)
    this.localAudio = new LocalAudio(this);
    this._playTrigger = null;
    // the landing (landing.js): a new visitor on `/` with nothing to open hears a track before reading any code. Decided before
    // anything is drawn, so the editor never shows first; the code view is one press away (See the code)
    this.heroWanted = heroShows({ pathname: location.pathname, search: location.search, hash: location.hash, codeSeen: prefGet('codeSeen'), record: this.record, stage: this.stage });
    this.hero = null;
    this.wasmReady = null; // loadWasm's promise: the landing's Play waits for it when pressed before the module is here
    this.opening = null; // while the page opens what it was asked for (the module, then the link's program): playWhenOpen
  }

  // ---- boot --------------------------------------------------------------------------------------------

  async start() {
    document.documentElement.classList.toggle('record', this.record);
    document.documentElement.classList.toggle('hero-on', this.heroWanted);
    defineProgramView();
    early(this);
    this.dom();
    const mod = $('k-mod');
    if (mod && !/Mac|iPhone|iPad/.test(navigator.platform || '')) mod.textContent = 'Ctrl';
    installKeyHint(document.documentElement); // a touch screen: the ⌘↵ / Esc hint waits for a hardware keyboard's first key
    this.editor = new Editor($('ed'), {
      onInput: (t, o) => this.onInput(t, o),
      onEval: () => this.play('eval'),
      onStop: () => this.stop(),
      onCursor: (l, c, d) => this.onCursor(l, c, d),
      // an open list of the assistant's keeps its keys; then the scrubber (Alt+↑/↓ on a number), then the assistant
      onKey: (e) => !!(this.assist && this.assist.list ? this.assist.onKey(e) : (this.scrub && this.scrub.onKey(e)) || (this.assist && this.assist.onKey(e))),
      onHoverInfo: (l, c) => (this.assist ? this.assist.hoverAt(l, c) : null),
      // a shown expansion's note says its own hover; the notes move when the text wraps again
      onHoverTarget: (el) => (this.assist ? this.assist.hoverTarget(el) : null),
      onLayout: () => this.assist && this.assist.onLayout(),
    });
    this.painter = new MarkerPainter(this.editor);
    // the Code | Blocks toggle (blocks.js): the same text, shown as pieces; not in record or stage mode, whose editor is the picture
    // and the read-only Timeline (timeline.js): its sections, lanes and blocks from the check, a playhead from the runtime
    if (!this.record && !this.stage) {
      const tl = $('tl') ? new TimelineView(this, $('tl')) : null;
      this.blocks = new BlocksView(this, $('blk'), { code: $('view-code'), blocks: $('view-blocks'), timeline: tl ? $('view-timeline') : null }, tl);
      this.timeline = tl;
      if (!tl && $('view-timeline')) $('view-timeline').hidden = true;
    }
    else { const seg = $('view-seg'); if (seg) seg.hidden = true; }
    this.wire();
    if (this.stage) installStage(this);
    if (!this.record) this.presence.attach(window);
    if (!this.manual) { this.bg = new Background(this); this.bg.start(); }
    // the landing's player (not in record mode or the stage view): shown now for a new visitor, else behind `hide code`
    if (!this.record) this.hero = new Hero(this, { shown: this.heroWanted });
    // the landing plays the curated track, in the page (landing-track.js): its name shows at once, before the module is here
    if (this.heroWanted) this.setProgram(LANDING_TRACK.text, { name: LANDING_TRACK.title, quiet: true, keepHash: true, example: true });
    else this.setProgram(STARTER, { name: 'starter', quiet: true, keepHash: true });
    this.renderHeader(null, true);
    this.updateTransport();

    this.wasmReady = this.loadWasm();
    const boot = [this.wasmReady, this.loadInfo()];
    if (!this.record) boot.push(this.loadAuth());
    this.opening = Promise.all(boot).then(() => this.loadInitial()).finally(() => { this.opening = null; });
    await this.opening;
    if (this.blocks) await this.blocks.init();
    if (!this.manual) this.loop();
    await install(this);
    installPwa(this); // the service worker, update offer, offline notice, storage (js/pwa.js); not in record mode
    if (!this.manual) this.startSession();
  }

  dom() {
    const ids = ['top', 'hdr', 'h-sec', 'h-sec-txt', 'h-bar', 'h-phrase', 'h-gen', 'h-state', 'h-prog-fill', 'btn-follow', 'banner', 'problems', 'pr-sum', 'pr-sum-txt', 'pr-first', 'pr-dot', 'pr-list', 'decks', 'transport', 'btn-play', 'btn-decks', 't-source', 'st-long', 'st-short', 't-prob', 't-prob-dot', 't-prob-n', 'src-auto', 'src-engine', 'src-stream', 'src-render', 'btn-sound', 't-set', 't-src-note', 't-detail', 'auto-master', 'listener-eq', 'rd-ctl', 'rd-pause', 'rd-seek', 'rd-loop', 't-status', 't-bpm', 't-time', 'level', 'meter', 'examples', 'h-name', 'toasts', 'btn-fmt', 'btn-fmt-m', 'btn-share', 'btn-open', 'btn-export', 'btn-generate', 'btn-mcp', 'btn-phone', 'btn-beta', 'btn-feedback', 'btn-user', 'btn-marks', 'btn-audio', 'btn-mark', 'user-lbl', 'drawer', 'drawer-grip', 'drawer-title', 'drawer-body', 'drawer-close', 't-hint', 'btn-menu', 'tools', 'tools-more'];
    this.el = {};
    for (const id of ids) this.el[id] = $(id);
    this.lights = [...this.el['h-phrase'].children];
  }

  wire() {
    const el = this.el;
    el['btn-play'].addEventListener('click', () => this.togglePlay('eval'));
    el['btn-fmt'].addEventListener('click', () => this.fmt());
    el['btn-fmt-m'].addEventListener('click', () => this.fmt()); // the same action, in the menu on a phone
    el['btn-share'].addEventListener('click', () => this.panel('share'));
    el['btn-export'].addEventListener('click', () => this.panel('export'));
    el['btn-open'].addEventListener('click', () => this.panel('open'));
    el['btn-generate'].addEventListener('click', () => this.panel('generate'));
    // radio is another page: leave no drawer open behind it, and a page restored from the back button (bfcache) shows no stale tab
    const radio = document.getElementById('lnk-radio');
    if (radio) radio.addEventListener('click', () => { this.closePanel(); this.syncModes(); });
    window.addEventListener('pageshow', (e) => { if (e.persisted) this.closePanel(); this.syncModes(); });
    el['btn-mcp'].addEventListener('click', () => this.panel('mcp'));
    el['btn-phone'].addEventListener('click', () => this.panel('phone'));
    el['btn-beta'].addEventListener('click', () => this.panel('beta'));
    el['btn-feedback'].addEventListener('click', () => this.panel('feedback'));
    el['btn-user'].addEventListener('click', () => this.panel('user'));
    el['btn-marks'].addEventListener('click', () => this.panel('marks'));
    el['btn-audio'].addEventListener('click', () => this.panel('audio'));
    this.wireDrop();
    el['btn-mark'].addEventListener('click', () => this.markNow().catch((e) => this.showError(e)));
    // signed in (now, or on load): the library syncs with the account; back online, it tries again
    this.on((type) => { if (type === 'user' && this.user && !this.record) this.library.scheduleSync(800); });
    window.addEventListener('online', () => { if (this.user) this.library.scheduleSync(500); });
    el['drawer-close'].addEventListener('click', () => this.closePanel());
    wireDrawerSize(el.drawer, el['drawer-grip']);
    // the menu (always in the bar) holds every tool but generate and share, and those too when they do not fit (fit.js moves
    // them): picking one closes it, as do Esc and a click elsewhere
    el['btn-menu'].addEventListener('click', () => this.setMenu(el['btn-menu'].getAttribute('aria-expanded') !== 'true'));
    el['tools-more'].addEventListener('click', (e) => { if (e.target.closest('.tb')) this.setMenu(false, false); });
    document.addEventListener('pointerdown', (e) => {
      if (el['btn-menu'].getAttribute('aria-expanded') === 'true' && !el['tools-more'].contains(e.target) && !el['btn-menu'].contains(e.target)) this.setMenu(false, false);
    }, { capture: true });
    // the top bar and the transport fit their width by measuring (priority-plus tools, the transport's collapse steps)
    this.fit = new Fit(el, { narrow: () => window.matchMedia('(max-width: 480px)').matches });
    this.fit.start();
    el['btn-follow'].addEventListener('click', () => this.setFollow(!this.follow.on));
    el['btn-decks'].addEventListener('click', () => {
      const open = el.decks.hidden;
      el.decks.hidden = !open;
      el['btn-decks'].setAttribute('aria-expanded', String(open));
      el.transport.classList.toggle('open', open); // on a phone the caret also opens the sheet: the source and the level
    });
    el['pr-sum'].addEventListener('click', () => this.toggleProblems());
    el['t-prob'].addEventListener('click', () => this.toggleProblems());
    // the drawer and the toasts sit above the bar, whatever height it has (a phone's bar grows when its sheet is open)
    if (typeof ResizeObserver === 'function') {
      new ResizeObserver(() => document.getElementById('app').style.setProperty('--bar-h', `${el.transport.offsetHeight}px`)).observe(el.transport);
    }
    el.examples.addEventListener('change', () => {
      const name = el.examples.value;
      // a lesson is read as much as heard: Learn the language opens the code view; a track plays where it is (examples-model.js)
      if (name && exampleGroup(name) === 'learn') this.showCode({ remember: false });
      this.loadExample(name);
    });
    // the sound settings: the gear opens them over the bar; a click elsewhere or Esc closes them
    // (a choice of one: the chosen button again changes nothing; setSourcePref's toggle is for the hints that offer a source)
    for (const b of el['t-source'].querySelectorAll('button')) b.addEventListener('click', () => { if (b.dataset.src !== this.sourcePref) this.setSourcePref(b.dataset.src); });
    el['btn-sound'].addEventListener('click', () => this.setSoundSettings(el['t-set'].hidden));
    document.addEventListener('pointerdown', (e) => {
      if (!el['t-set'].hidden && !el['t-set'].contains(e.target) && !el['btn-sound'].contains(e.target)) this.setSoundSettings(false, false);
    }, { capture: true });
    // the render's own transport: pause, a seek bar, loop (shown while a render plays)
    el['rd-pause'].addEventListener('click', () => {
      const p = this.player;
      if (!p || p.kind !== 'render') return;
      if (p.paused || p.state === 'ended') p.resume().catch((e) => this.showError(e)); else p.pause();
      this.updateTransport();
    });
    el['rd-seek'].addEventListener('input', () => { this._seeking = true; });
    el['rd-seek'].addEventListener('change', () => {
      this._seeking = false;
      const p = this.player;
      if (p && p.kind === 'render') p.seek(Number(el['rd-seek'].value));
    });
    el['rd-loop'].addEventListener('change', () => {
      const p = this.player;
      if (p && p.kind === 'render') p.setLoop(el['rd-loop'].checked);
    });
    autoMasterSwitch(el['auto-master'], (on) => { if (this.engine && this.engine.autoMaster) this.engine.autoMaster(on); });
    this.eqControls = listenerEqControls(el['listener-eq'], () => this.applyEq(), { onWrite: (v) => this.writeEq(v) });
    this.eqWrites = new EqWrites();
    el.level.value = prefGet('level', '0.8');
    el.level.addEventListener('input', () => {
      prefSet('level', el.level.value);
      this.applyLevel();
    });
    // the user's scrolling pauses the follow
    this.editor.scroller.addEventListener('scroll', () => {
      if (!this.record && this.follow.observe(this.editor.scroller.scrollTop, this.clockNow())) this.updateFollowButton();
    }, { passive: true });
    // the first gesture makes the AudioContext (it may not start before one)
    const gesture = () => { if (!this.manual && !this.ctx && this.audioWanted()) this.ensureAudio(); };
    document.addEventListener('pointerdown', gesture, { capture: true });
    document.addEventListener('keydown', (e) => this.globalKey(e), { capture: true });
    window.addEventListener('focus', () => this.recheckMail());
    window.addEventListener('hashchange', () => this.openHash().catch((e) => this.showError(e)));
    window.addEventListener('resize', () => this.editor.measureNow());
    this.updateFollowButton();
  }

  audioWanted() {
    return true;
  }

  /**
   * The play button (the transport's and the landing's: one action, two buttons kept in step). Stop while anything plays or a
   * render is on its way; a queue paused by "Still listening?" goes on with its next item; else play with `trigger`.
   */
  togglePlay(trigger = 'eval') {
    // a play under way is stopped too (nothing plays yet, but a stream or a render is on its way)
    if (this.isPlaying() || this.isStarting()) return this.stop();
    // "Still listening? Press play to continue": a paused queue goes on with its next item
    if (this.upNext.pausedReason && this.upNext.wants()) return this.upNext.resume();
    if (this.opening && !this.record && this.editor.text === STARTER) return this.playWhenOpen(trigger);
    return this.play(trigger);
  }

  /**
   * Play pressed while the starter still stands in for what the page opens (a shared link's program, the curated track): that is
   * played once it is here, never the starter (a link pressed at once played the starter under the link's name, and before the
   * module was here nothing at all: 2026-12-31). A second press, or a stop, lets go; a link that was refused plays nothing.
   */
  async playWhenOpen(trigger) {
    const seq = ++this.playSeq;
    this._playNext = seq; // starting already (isStarting): the button says Stop from the press
    this.ensureAudio(); // in the press itself: a browser lets sound start only from one
    this.updateTransport();
    try {
      await this.opening;
    } finally {
      if (this._playNext === seq) this._playNext = null;
      this.updateTransport();
    }
    if (seq !== this.playSeq || this.editor.text === STARTER) return;
    return this.play(trigger);
  }

  /**
   * The code view (the editor, with Code | Blocks | Timeline) in place of the landing's player. `remember`: the person chose it
   * (See the code), so the next visit opens on the code too; a link, a shared program, an assistant's push, a draft or a mark
   * opens it without that.
   */
  showCode({ remember = true } = {}) {
    if (remember) prefSet('codeSeen', '1');
    if (this.hero && this.hero.shown) this.hero.setShown(false);
  }

  /** The landing's player in place of the code view (`hide code`): the next visit opens on the player again. */
  showHero() {
    prefRemove('codeSeen');
    if (this.hero) this.hero.setShown(true);
  }

  /** Open or close the menu; on open the focus goes to its first item, on close (by key) back to the button. */
  setMenu(open, refocus = true) {
    const b = this.el['btn-menu'];
    const more = this.el['tools-more'];
    b.setAttribute('aria-expanded', String(open));
    this.el.top.classList.toggle('menu-open', open);
    if (open) {
      const first = [...more.querySelectorAll('.tb')].find((t) => !t.hidden);
      if (first) first.focus({ preventScroll: true });
    } else if (refocus && more.contains(document.activeElement)) b.focus({ preventScroll: true });
  }

  /** Open or close the sound settings (the gear); on open the focus goes to the chosen source, on close (by key) back to the gear. */
  setSoundSettings(open, refocus = true) {
    const set = this.el['t-set'];
    const b = this.el['btn-sound'];
    set.hidden = !open;
    b.setAttribute('aria-expanded', String(open));
    if (open) {
      this.updateTransport();
      const cur = set.querySelector('button[aria-pressed="true"]:not(:disabled)') || set.querySelector('button:not(:disabled)');
      if (cur) cur.focus({ preventScroll: true });
    } else if (refocus && set.contains(document.activeElement)) b.focus({ preventScroll: true });
  }

  /** Fit the transport to its width again (its status words changed): on the next frame, or now. */
  fitTransport(now = false) {
    if (!this.fit) return;
    if (now) this.fit.fitBar(); else this.fit.schedule('bar');
  }

  globalKey(e) {
    const typing = e.target && (e.target.tagName === 'TEXTAREA' || e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT' || e.target.isContentEditable);
    const mod = e.metaKey || e.ctrlKey;
    if (!this.ctx && !this.manual && (mod || e.key === 'Enter')) this.ensureAudio();
    if (e.target === this.editor.ta) return; // the editor handles its own keys
    if (mod && e.key === 'Enter') {
      e.preventDefault();
      this.play('eval');
    } else if (e.key === 'Escape') {
      // in Blocks, Escape on a focused piece steps back out of it (blocks.js), and nothing else
      if (this.blocks && this.blocks.shown && this.blocks.focus != null && e.target === this.blocks.canvas) return;
      if (!this.el['t-set'].hidden) this.setSoundSettings(false);
      else if (this.el['btn-menu'].getAttribute('aria-expanded') === 'true') this.setMenu(false);
      else if (!this.el.drawer.hidden || this.pop) this.closePanel();
      else this.stop();
    } else if (mod && e.key === '.') {
      e.preventDefault();
      this.stop();
    } else if (!typing && !mod && !e.altKey && (e.key === 'l' || e.key === 'L')) {
      this.setFollow(!this.follow.on);
    } else if (!typing && !mod && !e.altKey && (e.key === 'm' || e.key === 'M') && this.isPlaying()) {
      e.preventDefault();
      this.markNow().catch((err) => this.showError(err)); // the heart: Mark this
    } else if (!typing && !mod && !e.altKey && (e.key === 'g' || e.key === 'G')) {
      e.preventDefault();
      this.panel('generate'); // the seeded generator (generate.js): G opens and closes it
    }
  }

  // ---- wasm, server info, auth ----------------------------------------------------------------------------

  async loadWasm() {
    try {
      if (this.q.get('wasm') === 'off') throw new Error('the module is switched off by ?wasm=off');
      this.beatscript = await loadBeatscript({ mock: this.mock });
      // the programs a text draws on (an `import`): fetched once by CID and told to the module, which never fetches (closure.js)
      this.resolver = new Resolver({
        fetchProgram: async (cid) => { const p = await this.api.getProgram(cid); this.stored.add(cid); return p; },
        // a program told to the module: the language service's analysis of this text may have lacked it (assist.js)
        know: this.beatscript.know ? (cid, text) => { const r = this.beatscript.know(cid, text); if (this.assist) this.assist.onKnown(); return r; } : null,
        onChange: () => this.checkSoon(),
      });
      // the program's clock (the engine's tempo map), made in a Worker from the text (clock-client.js): pressing Play never
      // checks a program on this thread, and a clock that comes while a stream plays gives it its song position then
      this.clocks = new ClockSource({
        module: () => this.compiledModule(),
        fromData: this.beatscript.clockFromData,
        known: () => (this.resolver ? [...this.resolver.texts] : []),
        // no Worker in this page: the Timeline's clock, made here once the page is idle (only when something waits for it)
        build: (text) => { const tl = this.programTimeline(text); return tl ? tl.clock() : null; },
        onKeep: (text) => { if (text === this.reportText) this.updateTransport(); },
      });
      this.driver = new Driver(this.beatscript);
      this.driver.onCommands = (cmds, kind) => { if (kind === 'engine' && this.eqWrites.landed(eqBandsSet(cmds))) this.applyEq(); };
      this.editor.setHighlighter((t) => this.beatscript.highlight(t));
      // completion, hover, fixes, the outline (assist.js): off in record mode, and where the module has no language service
      if (!this.record) {
        this.assist = new Assist(this.editor, this.beatscript, (m, k) => this.toast(m, k));
        if (!this.assist.on) this.assist = null;
        // number and range scrubbing (scrub.js): it asks the same language service what a literal is
        if (this.assist) {
          this.scrub = new Scrubber(this.editor, this.assist, {
            check: (t) => this.beatscript.check(t),
            baseline: () => (this.report ? { text: this.reportText, report: this.report } : null),
            evaluate: (t, r) => this.scrubEvaluate(t, r),
          });
        }
      }
      this.wasmOk = true;
      this.updateTransport();
    } catch (e) {
      this.wasmOk = false;
      console.warn('beatscript: the module did not load', e);
      this.banner({ kind: 'error', text: 'The BeatScript module could not be loaded, so checking, formatting and sound are off. You can still edit text.', detail: String(e && e.message ? e.message : e) });
      this.showCode({ remember: false }); // the landing has no sound to offer: the editor still works
      this.el['btn-play'].disabled = true;
      this.el['btn-fmt'].disabled = true;
      this.el['btn-fmt-m'].disabled = true;
      this.el['btn-share'].disabled = true;
    }
  }

  /** The site has moved (the server says moved_to): offer the new address once it names the same site. */
  movedBanner() {
    const site = this.info && this.info.site;
    const to = site && site.moved_to;
    if (!to) return;
    const go = async () => {
      try {
        const r = await fetch(`${to}/.well-known/btw-site`, { mode: 'cors' });
        const d = await r.json();
        if (d.site_id !== site.site_id) throw new Error('not the same site');
        location.href = `${to}${location.pathname}${location.search}${location.hash}`;
      } catch { this.toast(`${to} did not confirm it is this site. Open it by hand if you trust it.`, 'warn'); }
    };
    this.banner({ kind: 'info', html: [h('span', { class: 'grow' }, `This site has moved to ${to}. Your programs are links, so they open there unchanged. Signed-in browser keys do not move: export first if you use one.`)], actions: [{ label: 'Go to the new address', primary: true, run: go }] });
  }

  // The Android beta button in the toolbar follows /api/info.android_beta (the server's -android-beta-url flag); off = hidden.
  showBetaLink() {
    const b = this.el && this.el['btn-beta'];
    if (b) b.hidden = !(this.info && this.info.android_beta);
  }

  async loadInfo() {
    try {
      this.info = await this.api.info();
      this.serverOk = true;
      this.showBetaLink();
      this.movedBanner();
    } catch {
      this.serverOk = false;
    }
    try {
      this.examples = (await this.api.examples()) || [];
      if (!Array.isArray(this.examples)) this.examples = this.examples.examples || [];
    } catch { this.examples = []; }
    // two groups: Tracks to listen to, then Learn the language; each named with a capital, as the landing names it (examples-model.js)
    const sel = this.el.examples;
    for (const g of groupExamples(this.examples)) {
      sel.append(h('optgroup', { label: g.label }, ...g.items.map((ex) => h('option', { value: ex.name, title: ex.description || '' }, exampleLabel(ex)))));
    }
    // the curated track is in the editor before the list came: the picker names it
    if (this.editor && this.editor.text === LANDING_TRACK.text && this.examples.some((e) => e.name === LANDING_TRACK.name)) sel.value = LANDING_TRACK.name;
    this.updateTransport();
  }

  async loadAuth() {
    try {
      const r = await this.api.me();
      this.user = (r && r.user) || null;
    } catch { this.user = null; }
    await this.loadMail();
    this.updateUser();
  }

  /** Back from the mail (confirmed in another tab, perhaps): ask again while the address is not confirmed. */
  async recheckMail() {
    if (!this.user || !this.mail || this.mail.open === false || this.mail.confirmed) return;
    await this.loadMail();
    if (mayPublish(this.mail)) { this.updateUser(); this.toast('Your email address is confirmed. This account can store programs now.', 'ok'); }
  }

  /** The signed-in account's email state; null when signed out (or the server did not say). */
  async loadMail() {
    this.mail = null;
    if (this.user) { try { this.mail = await this.api.email(); } catch { /* the server says so when something is stored */ } }
    return this.mail;
  }

  updateUser() {
    const u = this.user;
    this.el['user-lbl'].textContent = u ? 'account' : 'sign in';
    this.el['btn-user'].title = u ? `Account: signed in with ${accountKind(u)} as ${u.id}` : 'Sign in';
    this.emit('user');
  }

  // ---- loading programs ---------------------------------------------------------------------------------

  async loadInitial() {
    const q = this.q;
    // shared into the installed app (manifest share_target: ?share_url=, share_text=, share_title=): open what was shared, in the
    // code view (so does the text kept across an update)
    if (await openShared(this)) { this.showCode({ remember: false }); return; }
    // /?cid=<CID>#bar=<N>: a mark's link (docs/MARKS.md) opens the program with the caret at that bar
    const atBar = parseBarHash(location.hash);
    try {
      // the server put the program in the page (<beatscript-view data-editor>, /?cid=<CID>): load it from there
      const embedded = readProgramView(document);
      if (embedded && !q.get('example')) { await this.loadEmbedded(embedded); return this.openAtBar(atBar); }
      if (q.get('example')) { await this.loadExample(q.get('example'), { quiet: true }); return this.openAtBar(atBar); }
      if (q.get('cid')) { await this.loadByCid(q.get('cid')); return this.openAtBar(atBar); }
    } catch (e) {
      this.showError(e);
      return;
    }
    if (location.hash.length > 1) return this.openHash();
    // no link: the track a new visitor hears first (landing-track.js), from the page itself, so nothing waits on the server
    if (!this.record) this.loadLanding();
  }

  /** The curated track in the editor (checked, now that the module is here), and named in the examples picker. */
  loadLanding() {
    const t = LANDING_TRACK;
    if (this.editor.text !== t.text) this.setProgram(t.text, { name: t.title, quiet: true, example: true });
    else {
      this.name = t.title;
      this.runCheckNow();
      this.cid = (this.report && this.report.cid) || this.cid;
      this.updateName();
    }
    if (this.examples.some((e) => e.name === t.name)) this.el.examples.value = t.name;
  }

  /** Put `text` in the editor. It does not play: sound waits for an eval. */
  setProgram(text, { name, cid, quiet, keepHash, example } = {}) {
    if (typeof text !== 'string') throw new ApiError({ code: 'bad_request', message: 'there was no program text' });
    if (text.length > MAX_LOAD_TEXT) throw new ApiError({ code: 'bad_request', message: `that program is ${text.length.toLocaleString('en-US')} characters; the page loads programs of at most ${MAX_LOAD_TEXT.toLocaleString('en-US')} from a link, the server or an assistant (type or paste it in to work on something larger)` });
    // a link in the address bar names the program that was opened or shared, not the one loaded now
    if (!keepHash && location.hash.length > 1) history.replaceState(null, '', location.pathname + location.search);
    this.editor.setText(text);
    if (this.assist) this.assist.onLoad(); // its popups and shown expansions were the old program's
    if (!example) this.el.examples.value = '';
    this.editor.scroller.scrollTop = 0;
    this.follow.reset();
    this.name = name || '';
    this.runCheckNow();
    this.cid = (this.report && this.report.cid) || cid || null;
    this.updateName();
    if (!quiet) this.emit('program');
  }

  updateName() {
    const n = this.name && this.name !== 'starter' ? cleanName(this.name) : programName(this.editor.text, this.cid);
    this.el['h-name'].textContent = n;
    this.progName = n;
    if (this.bg) this.bg.sync();
    if (this.hero) this.hero.syncName();
    document.title = this.name && this.name !== 'starter' ? `${n} · BeatScript` : 'BeatScript: write a whole track as text';
  }

  async loadExample(name, { play, quiet } = {}) {
    if (!name) return;
    const text = await this.api.exampleText(name);
    const ex = this.examples.find((e) => e.name === name);
    this.setProgram(String(text), { name: (ex && ex.title) || name, cid: ex && ex.cid, quiet, example: true });
    this.el.examples.value = name;
    if (play) await this.play('load');
  }

  async loadByCid(cid, { play } = {}) {
    if (!CID_RE.test(cid)) throw new ApiError({ code: 'bad_request', message: `${trunc(JSON.stringify(String(cid)), 80)} is not a CID` });
    const p = await this.api.getProgram(cid);
    const text = p.text;
    this.setProgram(text, { name: (p.meta && p.meta.name) || '', cid });
    await this.settleClosure();
    if (!this.report || !this.report.ok || this.report.cid !== cid) {
      const got = this.report && this.report.cid;
      this.banner({ kind: 'error', text: `Refused: the server's text for ${shortCid(cid)} is a different program${got ? ` (${shortCid(got)})` : ''}. It was not loaded to play.` });
      throw new Error('cid mismatch');
    }
    this.stored.add(cid);
    if (play) await this.play('load');
  }

  /** A program from the page's own <beatscript-view> block: loaded only when its text checks to its @id (program-ld.js). */
  async loadEmbedded(p, { play } = {}) {
    this.setProgram(p.text, { name: p.name || '', cid: p.cid });
    if (!this.beatscript) {
      // nothing to check it with: say so, rather than call a program we could not read a different one
      this.banner({ kind: 'error', text: `The page's program ${shortCid(p.cid)} is in the editor, but it could not be checked (the language module did not load), so it does not play.` });
      throw new Error('no module to check with');
    }
    if (!this.report || !this.report.ok || this.report.cid !== p.cid) {
      const got = this.report && this.report.cid;
      this.banner({ kind: 'error', text: `Refused: the page's program block for ${shortCid(p.cid)} is a different program${got ? ` (${shortCid(got)})` : ''}. It was not loaded to play.` });
      throw new Error('cid mismatch');
    }
    this.stored.add(p.cid);
    if (play) await this.play('load');
  }

  /** #<CID>.<packed> (decode and verify, never play by itself) or a bare #<CID> (fetch it). */
  async openHash() {
    // #bar=<N>: the caret to that bar of the program in the editor (a mark's link), not a program link
    const bar = parseBarHash(location.hash);
    if (bar != null) {
      history.replaceState(null, '', location.pathname + location.search); // used: the same link again opens there again
      return this.openAtBar(bar);
    }
    const frag = fragmentOf(location.hash); // a malformed %-escape (#%) is a mangled link, not a crash
    if (!frag) return;
    await this.openAny(frag, { from: 'link' });
  }

  async openAny(input, { from } = {}) {
    const s = String(input || '').trim();
    if (!s) return;
    this.showCode({ remember: false }); // a link opens in the code view, with its banner
    try {
      if (CID_RE.test(s)) {
        const p = await this.api.getProgram(s);
        this.setProgram(p.text, { name: (p.meta && p.meta.name) || '', cid: s, keepHash: true });
        await this.settleClosure();
        if (!this.report.ok || this.report.cid !== s) {
          this.banner({ kind: 'error', text: `Refused: the server's program for ${shortCid(s)} hashes to ${shortCid(this.report.cid || 'nothing')}. Not loaded.` });
          return;
        }
        this.openedBanner(s, 'fetched by CID and checked');
        return;
      }
      if (!this.beatscript) throw new Error('the module is not loaded, so a link cannot be opened');
      // what a link inflates to is looked at before the module checks it: a few KB can say a megabyte of program
      const g = await guardLink(s);
      if (!g.ok) {
        this.banner({ kind: 'error', text: `Refused: ${g.error}.` });
        return;
      }
      const r = this.beatscript.open(s);
      if (!r.ok || !r.verified) {
        this.banner({ kind: 'error', text: `Refused: ${String(r.error || 'the link does not match its own CID').replace(/^refused:\s*/i, '')}.` });
        return;
      }
      // the programs the link carried are kept (each hashed by the module), so the text checks, and edits check, with nothing fetched
      if (this.resolver) this.resolver.keepBundle(r.bundle);
      // the formatted program (comments kept) when the module gives it, else the canonical text
      this.setProgram(r.text || r.canonical, { cid: r.cid, keepHash: true });
      this.openedBanner(r.cid, 'link verified: its text hashes to its CID', r.warnings);
    } catch (e) {
      this.showError(e);
    } finally {
      void from;
    }
  }

  openedBanner(cid, how, warnings) {
    this.banner({
      kind: 'ok',
      html: [h('span', { class: 'grow' }, h('b', {}, 'Opened. '), `${how} · `, h('code', {}, shortCid(cid, 8, 8)), ' · nothing is playing until you press Play.', warnings && warnings.length ? ` (${warnings.join('; ')})` : '')],
      actions: [{ label: 'Play', primary: true, run: () => this.play('load') }, { label: 'Dismiss', run: () => this.banner(null) }],
    });
  }

  // ---- editor events ----------------------------------------------------------------------------------------

  onInput(_text, opts) {
    // the address bar named the program that was opened or shared; once the text is edited it names a different one
    if (!(opts && opts.programmatic) && location.hash.length > 1) history.replaceState(null, '', location.pathname + location.search);
    this.eqEdited(_text);
    this.checkSoon();
    if (this.assist) this.assist.onInput(!!(opts && opts.programmatic));
    this.updateName();
    this.updateStale();
    this.emit('edit');
  }

  checkSoon() {
    if (!this._checkSoon) this._checkSoon = debounce(() => this.runCheckNow(), 220);
    this._checkSoon();
  }

  runCheckNow() {
    if (this._checkSoon) this._checkSoon.cancel();
    if (!this.beatscript) return null;
    const text = this.editor.text;
    let r;
    try {
      r = this.beatscript.check(text);
      // a program the text draws on is fetched if it is not had; a "not here" at one on its way is not shown yet
      if (this.resolver && this.resolver.on) {
        this.resolver.want(text);
        r = this.resolver.settle(r, text);
      }
    } catch (e) { console.warn('beatscript: check failed', e); return null; }
    // the same finding twice at one place (a template's line in two sections) is one, wherever the page lists or counts them
    r = collapse(r);
    this.report = r;
    this.reportText = text;
    if (this.eqControls) this.eqControls.writable(!this.beatscript.writeEq ? 'Reload the page to write the EQ to the code.' : r.ok ? '' : 'The program has errors: fix them to write the EQ to the code.');
    this.editor.setDiagnostics(r.diagnostics || []);
    this.renderProblems();
    if (this.assist) this.assist.onChecked();
    // its clock, ahead of a Play, off this thread; and the transport's tempo is this text's from now (none until its clock is here)
    if (r.ok && this.clocks) this.clocks.prefetch(text);
    this.updateTransport();
    this.emit('check');
    return r;
  }

  onCursor(line, vcol, diag) {
    if (this.assist) this.assist.onCursor();
    const rows = this.el['pr-list'].children;
    const diags = (this.report && this.report.diagnostics) || [];
    for (let i = 0; i < rows.length; i++) rows[i].firstChild && rows[i].firstChild.classList.toggle('cur', diags[i] === diag);
  }

  /** Open or close the list of problems (the strip's button, or the bar's dot and count on a phone). */
  toggleProblems() {
    const list = this.el['pr-list'];
    if (list.hidden && !list.children.length) {
      this.toast(this.report && this.report.ok === false ? 'No problems to list.' : 'No problems.', 'ok');
      return;
    }
    // the list is under the code: from the landing's player (a phone's bar ⓘ or count) it opens the code view, this once
    if (list.hidden && this.hero && this.hero.shown) this.showCode({ remember: false });
    list.hidden = !list.hidden;
    for (const b of [this.el['pr-sum'], this.el['t-prob']]) b.setAttribute('aria-expanded', String(!list.hidden));
  }

  /** Apply one suggestion: a single undoable edit (Ctrl/Cmd+Z restores), then re-check at once. */
  applySuggestion(f) {
    if (this.reportText !== this.editor.text) return;
    this.editor.applyEdit(f.from, f.to, f.replacement);
    this.runCheckNow();
  }

  renderProblems() {
    const r = this.report;
    const ds = (r && r.diagnostics) || [];
    const notes = [...this.engineNotes];
    // only errors and warnings are problems; the check's and the generator's notes (severity info, note, hint, style) are listed
    // in their own colour and counted apart (errors.js severityKind)
    const infos = ds.filter((d) => !isProblem(d)).length;
    const sumEl = this.el['pr-sum-txt'];
    sumEl.textContent = r ? `${summary(r)}${notes.length ? ` · ${notes.length} not played here` : ''}${infos ? ` · ${infos} note${infos === 1 ? '' : 's'}` : ''}` : '';
    const badge = problemBadge(r, notes.length);
    const dotClass = `pr-dot ${badge.dot}`;
    this.el['pr-dot'].className = dotClass;
    this.el['t-prob-dot'].className = dotClass;
    // the count is hidden at 0 and says what it counts otherwise: `1 problem`, `3 problems`
    this.setText(this.el['t-prob-n'], badge.label);
    this.el['t-prob-n'].hidden = !badge.label;
    // the bar's indicator (a phone's; a wide page has the strip above the bar): nothing at all when there is nothing to list (a
    // green dot beside the status's green dot read as noise), a quiet ⓘ for notes only, the dot and the count for problems
    this.el['t-prob'].hidden = !badge.count && !infos;
    this.el['t-prob'].classList.toggle('info', !badge.count && !!infos);
    const said = `${r ? summary(r) : 'no problems'}${notes.length ? `, ${notes.length} not played here` : ''}${infos ? `, ${infos} note${infos === 1 ? '' : 's'}` : ''}`;
    this.el['t-prob'].setAttribute('aria-label', badge.count ? `${said}: open the list of problems` : infos ? `No problems, ${infos} note${infos === 1 ? '' : 's'}: open the list` : 'No problems');
    this.el['t-prob'].title = badge.count || infos ? said : 'No problems';
    const first = ds.find((d) => severityKind(d.severity) === 'error') || ds.find(isProblem);
    // the summary already counts the skipped lines ("1 not played here"); the slot beside it names them, once
    this.el['pr-first'].textContent = first ? `${first.line}:${first.col} ${diagMessage(first)}` : notes.length ? notes.join(', ') : '';
    const list = this.el['pr-list'];
    list.replaceChildren(...ds.map((d) => {
      const b = h('button', { type: 'button', class: 'pr-row', title: 'Jump to this' }, h('span', { class: 'pos' }, `${d.line}:${d.col}`), h('span', { class: `sev-${severityKind(d.severity)}` }, `${d.severity || 'error'}: `), diagMessage(d),
        ...diagDetails(d).map((t) => h('span', { class: `more${/^(did you mean|help:)/i.test(t) ? ' help' : ''}` }, t)));
      // in Blocks, the piece the problem is on comes into view; in Code (or with no piece for it) the caret goes there
      b.addEventListener('click', () => { if (!(this.blocks && this.blocks.shown && this.blocks.reveal(d.line, d.col))) this.editor.jumpTo(d.line, d.col, d.end_col); });
      // one Apply button per candidate, only while the report still matches the text (a stale span is never edited)
      const fixes = this.reportText === this.editor.text ? suggestionsFor(d, this.reportText) : [];
      const apply = fixes.map((f) => {
        const a = h('button', { type: 'button', class: 'pr-apply', 'aria-label': `Apply: ${f.label} at line ${f.line}, column ${f.col}`, title: f.label }, `Apply \`${f.replacement}\``);
        a.addEventListener('click', () => this.applySuggestion(f));
        return a;
      });
      return h('li', {}, b, ...(apply.length ? [h('div', { class: 'pr-fixes' }, ...apply)] : []));
    }), ...notes.map((what) => h('li', {}, h('div', { class: 'pr-row pr-note' }, h('span', { class: 'sev-note' }, 'not played here: '), what,
      h('span', { class: 'more' }, 'the in-browser engine does not have this, so it is skipped (the program still checks). Stream mode plays no control lines at all.')))));
    if (!ds.length && !notes.length && !list.hidden) {
      list.hidden = true;
      this.el['pr-sum'].setAttribute('aria-expanded', 'false');
      this.el['t-prob'].setAttribute('aria-expanded', 'false');
    }
  }

  // ---- audio ------------------------------------------------------------------------------------------------

  ensureAudio() {
    if (this.manual) return null;
    if (this.ctx) {
      if (this.ctx.state === 'suspended') this.ctx.resume().catch(() => {});
      return this.ctx;
    }
    const Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return null;
    try {
      // A tenth of a second of output buffer (the default; it was 'interactive', ~10 ms). The engine renders a quantum in ~0.3 ms,
      // but when a section's track lands (Dj.install_step's last step) one quantum takes 20-26 ms on the audio thread, and a
      // 10 ms buffer, or 'playback''s 23 ms, has no room for it: every section change was an audible drop-out (test/audio-perf.mjs:
      // ~2 underruns a landing). Nothing here needs a short path from a key to the speaker (an edit lands on the next bar), and the
      // markers follow the output latency (engine.js heardTime), so the longer buffer only shows as a stop that takes that long.
      // ?latency=interactive|balanced|playback|<seconds> to compare.
      const lq = this.q.get('latency');
      const hint = lq && /^[0-9.]+$/.test(lq) ? Number(lq) : ['interactive', 'balanced', 'playback'].includes(lq) ? lq : 0.1;
      this.ctx = new Ctx({ latencyHint: hint });
    } catch (e) {
      console.warn('beatscript: no audio', e);
      return null;
    }
    this.master = this.ctx.createGain();
    this.analyser = this.ctx.createAnalyser();
    this.analyser.fftSize = 512;
    this.master.connect(this.analyser);
    this.analyser.connect(this.ctx.destination);
    // the listener's EQ, after the level: not in a recording of the page (record.js taps the master), nor on the module's stand-in
    if (!this.record && !this.mock) {
      this.eqStage = new ListenerEqStage({ context: this.ctx, source: this.master, destination: this.analyser, module: () => this.compiledModule(), onState: (s) => { if (s === 'unavailable' && this.eqControls) this.eqControls.unavailable(); } });
      this.applyEq();
    }
    this.applyLevel();
    this.ctx.resume().catch(() => {});
    this.loadEngine();
    return this.ctx;
  }

  /**
   * While the live engine plays, watch for stutter: the context's underrun events where the browser counts them
   * (playbackStats / playoutStats), nets compiled on the audio thread, the worklet's slow blocks (?perf=1). Two in a
   * few seconds and the page says, once, "Audio stuttering? Try render."
   */
  watchStutter(engine) {
    if (this.manual || this.record || this._stutterTimer) return;
    const read = () => {
      const c = this.ctx;
      const ps = c && (c.playbackStats || c.playoutStats);
      const st = engine.stats || {};
      return {
        underruns: ps ? Number(ps.underrunEvents ?? ps.fallbackFramesEvents ?? 0) || 0 : 0,
        inline: Number(st.inline) || 0,
        slow: Array.isArray(st.slow) ? st.slow.length : 0,
      };
    };
    let was = read();
    this._stutterTimer = setInterval(() => {
      const now = read();
      const live = this.isPlaying() && this.driver.kind === 'engine';
      if (live && !this._stutterTold && stuttering(now, was)) this.stutterHint();
      was = now;
    }, 3000);
  }

  stutterHint() {
    // a program with the person's own audio plays on the engine only: there is no render to offer
    if (namesAudio(this.driver.evalText)) return;
    this._stutterTold = true;
    this.emit('stutter');
    this.banner({ kind: 'info', html: [h('span', { class: 'grow' }, STUTTER_HINT)], actions: [{ label: 'Use render', primary: true, run: () => { this.banner(null); if (this.sourcePref !== 'render') this.setSourcePref('render'); } }] });
  }

  /** The listener's EQ as it is kept, on what sounds now. A render on an <audio> element is sent through the page's Web Audio for it. */
  applyEq() {
    if (!this.eqStage) return;
    const v = this.eqNow();
    this.eqStage.set(v);
    if (eqIsFlat(v)) return;
    for (const p of [this.player, this.pendingPlayer]) if (p && p.kind === 'render') p.route();
  }

  /** The page's EQ: the sliders, and what of a written setting what plays now has not got yet (or still has: EqWrites). */
  eqNow() {
    const add = this.eqWrites.offset();
    return listenerEq().map((v, i) => clampDb(v + add[i]));
  }

  /**
   * "Write to code": the sliders' dB into the program as `master: low / mid / high`, as one edit (one undo takes it back), and the
   * sliders to flat. The live engine, playing the text as it was, takes the new one at once; a render or a stream has it at the
   * next Play. Until what plays has it, the page's EQ goes on adding it, so the press itself is not heard.
   */
  writeEq(db) {
    const before = this.editor.text;
    const r = this.beatscript && this.beatscript.writeEq ? this.beatscript.writeEq(before, db) : { ok: false, error: 'Reload the page to write the EQ to the code.' };
    if (!r.ok) {
      this.toast(r.error, 'warn');
      return;
    }
    const playing = this.isPlaying();
    const live = playing && this.driver.kind === 'engine' && this.driver.evalText === before;
    // (no `edited` of its own: the write is recorded after the text has changed)
    const key = document.activeElement;
    this.editor.applyEdit(r.from16, r.to16, r.insert);
    // the edit is typed into the text, which takes the focus: back to the key, so a phone's keyboard stays down and a Tab goes on from it
    if (key && key !== this.editor.ta && key !== document.body) key.focus({ preventScroll: true });
    this.eqWrites.wrote(before, this.editor.text, db, playing);
    this.eqControls.set([0, 0, 0]);
    const report = this.runCheckNow();
    if (live) this.scrubEvaluate(this.editor.text, report);
    const more = [];
    for (const l of r.limited) more.push(`${l.band} would be ${eqText(l.wanted)}: limited to ${eqText(l.written)}.`);
    if (r.left) more.push(`${r.left === 1 ? 'One value is' : `${r.left} values are`} set inside a def, a repeat or an import, and stayed as written.`);
    if (r.held.length) more.push(`A held line (for N bars) sets ${r.held.join(' and ')}: when it ends the band goes to 0 dB.`);
    this.toast(`EQ written to the code, and the sliders are flat. Undo takes both back.${playing && !live ? ' Press Play to hear the new program.' : ''}${more.length ? ` ${more.join(' ')}` : ''}`, r.limited.length || r.left ? 'warn' : 'ok');
  }

  /** The text changed: when that undid (or redid) a "Write to code", the sliders take the setting back (or give it up). */
  eqEdited(text) {
    const move = this.eqWrites.edited(text);
    if (!eqIsFlat(move)) this.eqControls.set(this.eqControls.get().map((v, i) => v + move[i]));
  }

  applyLevel() {
    if (!this.master) return;
    const v = Number(this.el.level.value);
    this.master.gain.value = v * v;
    // a render on an <audio> element does not go through the context: its own volume
    if (this.player && this.player.kind === 'render') this.player.setVolume(v * v);
  }

  async loadEngine() {
    if (this.engineState !== 'idle') return;
    this.engineState = 'loading';
    this.updateTransport();
    try {
      let engine;
      if (this.mock) {
        const m = await import('./wasm-mock.js');
        engine = await m.createMockEngine({ context: this.ctx, destination: this.master });
      } else {
        const m = await import('./engine.js');
        engine = await m.createEngine({ context: this.ctx, destination: this.master, wasmUrl: this.beatscript && this.beatscript.wasmUrl, perf: this.q.get('perf') === '1' });
      }
      await engine.ready;
      if (engine.autoMaster) engine.autoMaster(autoMasterOn());
      if (engine.on) engine.on('error', (e) => { if (e && e.message) this.toast(`Engine: ${e.message}`, 'error'); });
      // a line the engine cannot play (a trick, a delay, a filter's resonance ...) is not a problem of the text, but it is not
      // heard either: say so beside the problems, so the strip does not read "no problems" over a program that plays without it
      if (engine.on) engine.on('ignored', (e) => { if (e && e.what && !this.engineNotes.has(e.what)) { this.engineNotes.add(e.what); this.renderProblems(); } });
      // a deck started with no file to play: whatever way the program came on (or a first load that failed), the page looks again
      if (engine.on) engine.on('audio-missing', () => this.findAudio());
      this.engine = engine;
      if (this.speech) this.speech.send(engine);
      this.watchStutter(engine);
      if (this.bg) this.bg.attachEngine(engine);
      this.engineSrc = new EngineSource(engine);
      this.engineState = 'ready';
    } catch (e) {
      this.engineState = 'failed';
      this.engineError = e && e.message ? e.message : String(e);
      console.warn('beatscript: the engine did not load', e);
    }
    this.updateTransport();
  }

  // ---- playing ------------------------------------------------------------------------------------------------

  isPlaying() {
    return !!(this.driver && this.driver.src);
  }

  /** Play was pressed and is still wanted, but its sound is not here yet (a stream's first byte, a render, a store). */
  isStarting() {
    const s = this.playSeq;
    return !!this.pendingPlayer || (!!this._playRun && this._playRun.seq === s) || this._playNext === s;
  }

  /** Whether the server has this program, or would take it from this page: storing one needs an account with a confirmed email. */
  serverMay(report) {
    return !!report && (this.stored.has(report.cid) || this.examples.some((e) => e.cid === report.cid) || (!!this.user && mayPublish(this.mail)));
  }

  canStream(report) {
    return this.streamable(report) && this.serverMay(report);
  }

  /** A program the server could play, once it is stored there. */
  streamable(report) {
    return !!(report && report.ok && !report.restricted && !report.uses_assets && !marksPrivate(this.editor.text) && !notForDistribution(this.editor.text, report) && !speaks(this.editor.text) && this.serverOk !== false && !this.manual);
  }

  /** A program that must stay in this page: restricted, uses sample/loop assets, or says `#! visibility: private`. */
  isPrivate(text, report) {
    return marksPrivate(text) || namesAudio(text) || !!(report && (report.restricted || report.uses_assets));
  }

  /** A program that plays here only: private, or not for distribution (its licence: `#! distribution: none`, nfd or unknown). */
  staysHere(text, report) {
    return this.isPrivate(text, report) || notForDistribution(text, report);
  }

  /** Which source plays this program: 'engine' | 'stream' | null. `trigger`: 'eval' (an edit, Cmd+Enter) or 'load' (open, generate). */
  pickSource(trigger, report) {
    return chooseSource({ engine: !!this.engineSrc, stream: this.canStream(report), render: this.canRender(report), pref: this.sourcePref, trigger, loops: !!(report && report.loops) });
  }

  /** A render here needs the real module (not the mock) and a program with no asset files (the bundled engine has none). */
  canRender(report) {
    return !!(this.beatscript && this.beatscript.wasmUrl && !this.mock && !this.manual && (!report || !report.uses_assets) && !speaks(this.editor.text));
  }

  async play(trigger = 'eval') {
    if (!this.beatscript) {
      this.toast(this.wasmOk === false ? 'The language module did not load, so nothing can play.' : 'Still loading the language module (about 6 MB). Try again in a moment.', 'warn');
      return;
    }
    // the newest press wins: a play still on its way (a stream's first byte, a render) lets go quietly, and this one plays once
    // it has (a second press of the same button is a stop: togglePlay)
    const seq = ++this.playSeq;
    if (this._playRun) {
      this._playNext = seq; // waiting for that one to let go is starting already (isStarting): no `stopped` in between
      if (this.pendingPlayer) { this.pendingPlayer.stop(); this.pendingPlayer = null; }
      this.updateTransport();
      await this._playRun.done;
      if (this._playNext === seq) this._playNext = null;
      if (seq !== this.playSeq) return; // a newer press, or a stop, came while that one let go
    }
    if (this.busy) return; // a scrub's value is being evaluated (scrubEvaluate): a moment, and the newest value goes next
    const run = { seq, done: this.runPlay(trigger, seq) };
    this._playRun = run;
    this.updateTransport(); // Stop and `loading` from the press, not from the first sound (isStarting)
    try {
      await run.done;
    } finally {
      if (this._playRun === run) this._playRun = null;
      this.updateTransport();
    }
  }

  /** play's work, for one press: `seq` is the press (playSeq); once it moves on, this one lets go without a sound or an error. */
  async runPlay(trigger, seq) {
    const live = () => seq === this.playSeq;
    this.busy = true;
    this._playTrigger = trigger;
    try {
      this.ensureAudio();
      this.watchAudio();
      // what the text draws on is on its way at most a moment: wait for it rather than refuse a program that is about to check
      if (this.resolver && this.resolver.on) {
        this.resolver.want(this.editor.text);
        await this.resolver.settled();
        if (!live()) return;
      }
      const text = this.editor.text;
      const report = this.runCheckNow();
      if (!report || !report.ok) {
        const n = report ? report.errors : 0;
        this.toast(`Not applied: ${n} error${n === 1 ? '' : 's'}. The last good program keeps playing.`, 'warn');
        const first = (report.diagnostics || []).find((d) => severityKind(d.severity) === 'error');
        if (first) this.editor.jumpTo(first.line, first.col, first.end_col);
        return;
      }
      // spoken samples are made before the program starts (speech.js); a program without `from say` never waits here
      if (speaks(text) && !this.mock && !this.manual) {
        await this.prepareSpeech(text, live);
        if (!live()) return;
      }
      // a recording from this device goes to the engine before the program starts; one that is not here is asked for, and the rest plays
      let missing = [];
      if (mayHaveAudio(text) && !this.mock && !this.manual) {
        missing = await this.prepareAudio(text, live);
        if (!live()) return;
      }
      let want = this.pickSource(trigger, report);
      if (!want && this.engineState === 'loading') { // no stream for this caller (serverMay): the engine plays it once it is up
        for (const t0 = Date.now(); this.engineState === 'loading' && live() && Date.now() - t0 < 60000;) await new Promise((res) => setTimeout(res, 50));
        if (!live()) return;
        want = this.pickSource(trigger, report);
      }
      if (want === 'engine') await this.playEngine(text, report);
      else if (want === 'stream') await this.playStream(text, report, live);
      else if (want === 'render') await this.playRender(text, report, live);
      else if (this.sourcePref === 'stream' && this.streamable(report)) this.showError(new ApiError({ code: this.user ? 'confirm_email' : 'auth_required' }));
      else if (this.engineState === 'loading') this.toast(this.staysHere(text, report) ? 'The engine is still loading. This program is private (it never goes to the server to stream), so it plays on the engine only: try again in a moment.' : 'The engine is still loading. Try again in a moment.', 'warn');
      else this.toast(this.staysHere(text, report) ? 'This program stays in this page (restricted sounds, assets, #! visibility: private, or not for distribution: its licence is nfd or unknown) and is never sent to the server to stream, so it plays on the engine only.' : 'No sound source is available: the engine did not load and the server is not reachable.', 'warn');
      // (after the start, which clears the strip)
      if (live()) this.askForAudio(missing);
    } catch (e) {
      // stopped (or replaced by a newer press) while it started: the abort that follows is not an error to show
      if (live()) this.showError(e);
    } finally {
      this.busy = false;
      this._playTrigger = null;
    }
  }

  /**
   * The program's spoken samples (docs/beatscript/ext-say.md), on a local site that opted in (localSpeechOn; elsewhere the page says
   * they are local only and the rest plays): made by speech.js in its Worker, the first time with the voice
   * model's download shown (and asked for on a device that saves data), then handed to the engine. Never throws: a program
   * whose clips cannot be made plays without them.
   */
  async prepareSpeech(text, live) {
    if (!this.beatscript || !this.beatscript.speech || !this.ctx) return;
    if (!(await this.localSpeechOn())) {
      if (!live()) return;
      if (!this._speechLocalOnly) {
        this._speechLocalOnly = true;
        this.toast(SPEECH_LOCAL_ONLY + (isLoopbackHost(location.hostname) ? '. (On this machine: start beatscript-serve with -local-speech.)' : '.'), 'warn');
      }
      await this.engineUp(live);
      return;
    }
    if (!this.speech) {
      const { Speech } = await import('./speech.js');
      let shown = false;
      const show = (b) => { shown = !!b; this.banner(b); };
      this.speech = new Speech({
        listClips: (t) => this.beatscript.speech(t),
        ui: {
          progress: (msg, frac) => show({ kind: 'info', html: [h('span', { class: 'grow' }, frac === null || frac === undefined ? msg : `${msg} (${Math.round(frac * 100)}%)`)], actions: [{ label: 'Play without them', run: () => this.speech.skip() }] }),
          ask: (bytes) => new Promise((resolve) => {
            show({ kind: 'info', html: [h('span', { class: 'grow' }, `This program has spoken samples. Their voice model is a ${(bytes / 1e6).toFixed(1)} MB download (once; the browser keeps it). Download it now?`)], actions: [
              { label: 'Download', primary: true, run: () => { show(null); resolve(true); } },
              { label: 'Play without them', run: () => { show(null); resolve(false); } },
            ] });
          }),
          done: () => { if (shown) show(null); },
          note: (msg) => this.toast(msg, 'warn'),
        },
      });
    }
    // the engine may still be loading: its clips go to it when it is up (loadEngine)
    if (this.engineState === 'idle') this.loadEngine();
    const r = await this.speech.prepare(text, this.ctx.sampleRate, this.engine, live);
    await this.engineUp(live);
    if (r.clips && !this._speechRights) {
      this._speechRights = true;
      this.toast('Spoken samples: generated by Phonon 31M with Gradium voices (Apache-2.0). The program text keeps its own licence; the generated audio is model output, not marked CC0.', 'info');
    }
  }

  /** A program that speaks plays on the engine (not the stream or a render): wait for it, so that a program whose clips failed,
   *  were skipped or are not played here still plays, without them. */
  async engineUp(live) {
    if (this.engineState === 'idle') this.loadEngine();
    for (const t0 = Date.now(); this.engineState === 'loading' && live() && Date.now() - t0 < 60000;) await new Promise((res) => setTimeout(res, 50));
  }

  /** Whether spoken samples play here: only on a page opened from this machine, whose beatscript-serve was started with
   *  `-local-speech` (it answers /speech/enabled; everywhere else /speech/ is a 404). A public site is never asked: there the page
   *  makes no request to /speech/ and does not load speech.js. */
  async localSpeechOn() {
    if (!isLoopbackHost(location.hostname)) return false;
    if (this._localSpeech === undefined) {
      try {
        const r = await fetch('/speech/enabled', { cache: 'no-store' });
        this._localSpeech = r.ok && (await r.json()).local_speech === true;
      } catch { this._localSpeech = false; }
    }
    return this._localSpeech;
  }

  // ---- your audio (local-audio.js): files of this device, never sent anywhere ----------------------------------------------

  /** Before a program plays: its recordings to the engine. Answers those that are not in this browser ([{name, sha256}]); never throws. */
  async prepareAudio(text, live = () => true) {
    if (!this.beatscript || !this.beatscript.audio) return [];
    if (this.engineState === 'idle') this.loadEngine();
    for (const t0 = Date.now(); this.engineState === 'loading' && live() && Date.now() - t0 < 60000;) await new Promise((res) => setTimeout(res, 50));
    if (!live()) return [];
    let r;
    try { r = await this.localAudio.prepare(text, this.engine, { playing: this.isPlaying(), live }); } catch (e) { this.toast(`Your audio could not be loaded: ${(e && e.message) || e}`, 'warn'); return []; }
    if (live()) for (const e of r.errors) this.toast(e, 'warn');
    return r.missing;
  }

  /** A recording was asked for and the engine does not have it: load it (it comes in where it would be by now), or ask for it. */
  async findAudio() {
    if (this._findingAudio) return;
    this._findingAudio = true;
    try {
      await new Promise((res) => setTimeout(res, 0)); // (the program is only now being put on)
      const text = this.driver.evalText;
      const missing = text ? await this.prepareAudio(text) : [];
      if (this.isPlaying() && this.driver.evalText === text) this.askForAudio(missing);
    } finally { this._findingAudio = false; }
  }

  /** The strip that names what a program needs and this browser does not have, or away with it. */
  askForAudio(missing) {
    if (missing.length) {
      this.banner({ kind: 'warn', from: 'local-audio', text: missingWords(missing), actions: [
        { label: 'Choose the file', primary: true, run: async () => { const f = await pickFile(); if (f) this.addAudio(f, missing); } },
        { label: 'Close', run: () => this.banner(null) },
      ] });
    } else if (this.bannerFrom() === 'local-audio') this.banner(null);
  }

  /** A file chosen or dropped. `wanted`: what the program on now is missing ([{name, sha256}]), when it was asked for. */
  async addAudio(file, wanted = this.localAudio.missing) {
    const la = this.localAudio;
    if (la.busy) return;
    la.busy = true;
    la.said = null;
    this.emit('local-audio');
    let r;
    try { r = await la.add(file); } catch (e) { r = { ok: false, error: `The file could not be added: ${(e && e.message) || e}` }; }
    la.busy = false;
    la.said = r.ok ? { text: r.note || `Added ${r.file.name}. It is kept in this browser.`, bad: false } : { text: r.error, bad: true };
    this.emit('local-audio');
    if (!r.ok || r.note) this.toast(la.said.text, 'warn');
    if (!r.ok) return;
    const need = wanted.find((m) => m.sha256 === r.file.hash);
    if (need) {
      // it comes in where it would be by now, if the program still plays
      this.askForAudio(await this.prepareAudio(this.isPlaying() && this.driver.evalText ? this.driver.evalText : this.editor.text));
      this.toast(`${need.name} is here again.`, 'ok');
    } else if (wanted.length) this.toast(`That is another file: its contents are not those of ${wanted.map((m) => m.name).join(' or ')}. It was added to your audio.`, 'warn');
  }

  /** The `let` line of a file into the program (undoable), where the other `let`s are. */
  insertAudio(f, bpm) {
    const i = insertion(this.editor.text, { hash: f.hash, bpm });
    this.editor.applyEdit(i.from, i.from, i.text);
    this.runCheckNow();
    this.localAudio.said = { text: `Added to the program as ${i.name}. Now give it a deck, for example: deck B: ${i.name}`, bad: false };
    this.emit('local-audio');
  }

  async removeAudio(f) {
    const r = await this.localAudio.remove(f.hash);
    this.localAudio.said = { text: r.error || `Removed ${f.name} from this browser.`, bad: !r.ok };
    this.emit('local-audio');
  }

  /** A file dropped anywhere on the page is added (without this the browser would leave the page to open it). */
  wireDrop() {
    const files = (e) => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');
    window.addEventListener('dragover', (e) => { if (files(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; document.body.classList.add('la-over'); } });
    window.addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('la-over'); });
    window.addEventListener('drop', async (e) => {
      if (!files(e)) return;
      e.preventDefault();
      document.body.classList.remove('la-over');
      const f = e.dataTransfer.files[0];
      if (!f) return;
      if (!this.panels || this.panels.current !== 'audio') await this.panel('audio');
      this.addAudio(f);
    });
  }

  /**
   * A scrub's value, live (scrub.js): evaluated the way Cmd+Enter does (it lands on the next bar), and only while the engine
   * plays: a stream would be rendered afresh for every value. One at a time; the newest waiting value goes next.
   */
  scrubEvaluate(text, report) {
    if (!this.isPlaying() || this.player || !this.engineSrc || !report || !report.ok) return;
    if (this.busy) {
      this._scrubNext = [text, report];
      return;
    }
    this.busy = true;
    Promise.resolve()
      .then(() => this.playEngine(text, report))
      .catch((e) => this.showError(e))
      .finally(() => {
        this.busy = false;
        const n = this._scrubNext;
        this._scrubNext = null;
        if (n && n[0] !== text) this.scrubEvaluate(n[0], n[1]);
      });
  }

  /** The browser keeps an AudioContext silent until a click or key. When it is still suspended after a play, say so. */
  watchAudio() {
    if (this.manual || !this.ctx || this.ctx.state === 'running') return;
    setTimeout(() => {
      if (!this.ctx || this.ctx.state === 'running' || !this.isPlaying()) return;
      this.banner({ kind: 'info', html: [h('span', { class: 'grow' }, 'The browser is holding the sound until you interact with the page.')], actions: [{ label: 'Enable sound', primary: true, run: () => { this.ctx.resume().then(() => this.banner(null)); } }] });
    }, 600);
  }

  async playEngine(text, report) {
    // the notes are about the program that plays: a new evaluation collects them afresh
    if (this.engine && this.engine.resetNotes) this.engine.resetNotes();
    if (this.engineNotes.size) { this.engineNotes.clear(); this.renderProblems(); }
    const res = this.driver.evaluate(text, this.engineSrc);
    if (!res.ok) {
      this.editor.setDiagnostics(res.diagnostics || []);
      this.toast('Not applied: the program was refused. The last good one keeps playing.', 'warn');
      return;
    }
    if (this.player) { this.player = null; }
    this.afterEval(text, report, res);
  }

  /** `live()`: the press is still wanted (play's runPlay); false once Stop, or a newer press, came while it started. */
  async playStream(text, report, live = () => true) {
    await this.ensureStored(report, text);
    if (!live()) return; // stopped while the program was stored
    // the program's clock (the engine's tempo map): the stream's grid is where the music is, whatever its tempo does. When the
    // page has it not yet, the sound starts now and the grid comes with the clock, made off this thread (clock-client.js):
    // never a check here, and never a tempo of the page's own in the meantime
    const clock = this.clockFor(text);
    const player = new StreamPlayer({ context: this.ctx, destination: this.master, url: this.api.renderUrl(report.cid, 'wav', this.ctx && this.ctx.sampleRate, autoMasterOn()), clock, onChange: () => this.updateTransport() });
    if (!clock) this.clockSoon(text).then((c) => { if (c) player.setClock(c); });
    this.pendingPlayer = player;
    this.updateTransport();
    try {
      await player.start();
    } catch (e) {
      if (player.stopped || !live()) return; // Stop (or Esc) while the server was starting the render: its abort is no error
      throw e;
    } finally {
      if (this.pendingPlayer === player) this.pendingPlayer = null;
    }
    if (player.stopped || !live()) { player.stop(); return; } // Esc while the render was starting
    const res = this.driver.evaluate(text, new VirtualSource(player, 'stream'));
    if (!res.ok) {
      player.stop();
      this.editor.setDiagnostics(res.diagnostics || []);
      return;
    }
    this.player = player;
    this.afterEval(text, report, res);
  }

  /** The compiled beatscript_bg.wasm, once (the render worker is handed the module, not its bytes). */
  async compiledModule() {
    if (!this.wasmModule) {
      const url = this.beatscript.wasmUrl;
      this.wasmModule = (async () => {
        if (WebAssembly.compileStreaming) {
          try { return await WebAssembly.compileStreaming(fetch(url)); } catch { /* a server without application/wasm: the bytes */ }
        }
        const res = await fetch(url);
        return WebAssembly.compile(await res.arrayBuffer());
      })();
      this.wasmModule.catch(() => { this.wasmModule = null; });
    }
    return this.wasmModule;
  }

  /**
   * The render source: the program rendered in this browser (faster than real time, in a Worker), then played as one
   * audio file. The same CID plays its cached render; while a new one renders, what was playing goes on.
   */
  async playRender(text, report, live = () => true) {
    if (this.player && this.player.kind === 'render' && this.player.cid === report.cid && this.player.autoMaster === autoMasterOn() && this.isPlaying() && this.player.state !== 'error') {
      if (this.player.paused) await this.player.resume();
      return; // the same program: its render plays on
    }
    const module = await this.compiledModule();
    if (!live()) return; // stopped while the module compiled
    // the program's clock (the engine's tempo map): the render's grid, its seconds and a tap's are on it. The page's if it has
    // it, else the render's own: the Worker that renders checks the program, and the result carries its clock's data
    const v = Number(this.el.level.value);
    const player = new RenderPlayer({ context: this.ctx, destination: this.master, module, text, report, clock: this.clockFor(text), clockFrom: this.beatscript.clockFromData, cache: this.renderCache, autoMaster: autoMasterOn(), volume: v * v, onChange: () => this.updateTransport() });
    if (this.eqStage && !eqIsFlat(this.eqNow())) player.route();
    if (this.pendingPlayer) this.pendingPlayer.stop();
    this.pendingPlayer = player;
    this.updateTransport();
    try {
      await player.start({ play: false });
    } catch (e) {
      if (player.stopped || !live()) return;
      throw e;
    } finally {
      if (this.pendingPlayer === player) this.pendingPlayer = null;
      this.updateTransport();
    }
    if (player.stopped || !live()) { player.stop(); return; } // Esc while it rendered
    if (this.clocks && player.clock) this.clocks.keep(text, player.clock);
    const res = this.driver.evaluate(text, new RenderSource(player));
    if (!res.ok) {
      player.stop();
      this.editor.setDiagnostics(res.diagnostics || []);
      return;
    }
    // what played before has stopped (evaluate let it go): now the render sounds, alone
    this.player = player;
    this._renderEpoch = player.epoch;
    this.el['rd-loop'].checked = player.loop;
    this.el['rd-seek'].max = String(player.duration);
    this.afterEval(text, report, res);
    try {
      await player.play();
    } catch (e) {
      // an <audio> the browser will not start without a fresh gesture (the render outlasted the click's): paused, ready
      if (e && e.name === 'NotAllowedError') { this.toast('Rendered: press ▶ beside the seek bar to listen.', 'info'); this.updateTransport(); return; }
      throw e;
    }
  }

  /** The render went back (a seek back, or the loop wrapping a program that does not loop itself): a fresh run on it. */
  syncRenderRun() {
    const p = this.player;
    const d = this.driver;
    if (!p || p.kind !== 'render' || !d || !d.src || p.epoch === this._renderEpoch) return;
    this._renderEpoch = p.epoch;
    const text = d.evalText;
    d.src.detached = true;
    const res = d.evaluate(text, new RenderSource(p));
    if (!res.ok) return;
    this._lastRun = d.run;
    this.follow.reset();
  }

  /** Wait for what the text in the editor draws on, then check it again: a program fetched by CID that imports is not checked until what it imports is here. */
  async settleClosure() {
    if (!this.resolver || !this.resolver.on) return;
    this.resolver.want(this.editor.text);
    if (!this.resolver.pending.size) return;
    await this.resolver.settled();
    this.runCheckNow();
  }

  /**
   * Store the programs a report says it drew on, leaves first (what a program needs comes before it): the server checks what it is
   * asked to keep or render against what it keeps, so a program that imports is stored after what it imports.
   */
  async storeClosure(report) {
    if (!this.resolver) return;
    for (const [cid, text] of this.resolver.closureOf(report)) {
      if (this.stored.has(cid) || this.examples.some((e) => e.cid === cid)) continue;
      await this.api.putProgram(cid, text);
      this.stored.add(cid);
    }
  }

  /**
   * What the page sends to store the program `text` (whose CID and canonical text `report` gives): the canonical text with
   * the text's provenance lines after it (`# from: <call> -> <cid>`: provenance-model.js), which the server keeps as
   * meta.based_on, and its lineage header lines (`#! root:`, `#! from:`, `#! variety:`, `#! verdict:`, `#! distribution:`) in its header block, which it
   * keeps as meta.lineage; no other comment (doc comments, the other `#!` lines and the rest stay here). The same CID; the canonical text
   * alone when the text does not read or is not that program.
   */
  storedText(report, text) {
    if (typeof text !== 'string' || !this.beatscript) return report.canonical;
    let f;
    try { f = this.beatscript.fmt(text); } catch { return report.canonical; }
    // fmt upgrades a BeatScript 1 text (its cid is then the BeatScript 2 one, from_cid the text's own): the comments are the same
    if (!f || !f.ok || (f.cid !== report.cid && f.from_cid !== report.cid)) return report.canonical;
    return storedText(report.canonical, f.comments, text);
  }

  async ensureStored(report, text) {
    // (an example is the server's own: it plays and lists it by its CID with nothing stored, for anyone)
    if (this.stored.has(report.cid) || this.examples.some((e) => e.cid === report.cid)) return;
    await this.storeClosure(report);
    await this.api.putProgram(report.cid, this.storedText(report, text));
    this.stored.add(report.cid);
    // streaming is the server rendering the program, so the server keeps it: say so once per visitor (the `storeNoted`
    // preference), in one line, with what that means a link away (/authorship: public, CC0,
    // found by its CID, its `# from:` and lineage lines and no other comment; a program marked #! visibility: private is never sent)
    if (!this._toldStored && prefGet('storeNoted') !== '1') {
      this._toldStored = true;
      prefSet('storeNoted', '1');
      this.toast('Saved publicly (CC0) so the link works.', 'info', null, { href: '/authorship', label: 'learn more' });
    }
  }

  afterEval(text, report, res) {
    this.evalReport = report;
    this.cid = report.cid;
    this.noteDraft(text, report);
    this.eqWrites.evaluated(text, this.driver.run !== this._lastRun || this.driver.kind !== 'engine');
    this.applyEq();
    if (this.driver.run !== this._lastRun) {
      this._lastRun = this.driver.run;
      // a queued item's minutes are counted on the program's clock: now if the page has it, else when it comes
      const clock = this.clockFor(text);
      this.upNext.startTrack(this._queuedItem, report, 0, clock);
      if (!clock) {
        const up = this.upNext;
        const track = up.track;
        this.clockSoon(text).then((c) => { if (up.track === track) up.clockReady(c); });
      }
      this._queuedItem = null;
      this.runId++;
      this.follow.reset();
      this.roles = null;
    }
    this.banner(null);
    this.updateName();
    this.updateStale();
    this.updateTransport();
    this.emit('eval', res);
  }

  stop() {
    // a play still on its way (storing, waiting for the stream's first byte, rendering) is not wanted any more: it lets go
    // quietly (runPlay), and a generation still on its way does not play (generate.js)
    this.playSeq++;
    if (this.pendingPlayer) {
      this.pendingPlayer.stop();
      this.pendingPlayer = null;
    }
    if (!this.driver || !this.driver.src) { this.updateTransport(); return; }
    this.driver.stopSound();
    this.player = null;
    this._lastRun = null;
    this.painter.clear();
    this.renderEdges([]);
    this.renderHeader(null, true);
    this.updateTransport();
    this.emit('stop');
  }

  // ---- the program's clock: the engine's tempo map ---------------------------------------------------------------------------------

  /**
   * The engine's Timeline of `text` (wasm.js newTimeline, BeatscriptTimeline: the text checked once, then its view, the section
   * under a bar and its tempo map), kept for the last few texts asked for (the editor's and the one playing), so the Timeline
   * view, the time line and the queue's minutes share one; null when the module predates it. Throws, and keeps nothing, for a
   * text that does not check (what it imports may be on its way: asked again after the next check, it may).
   */
  programTimeline(text) {
    const bs = this.beatscript;
    if (!bs || !bs.newTimeline || typeof text !== 'string') return null;
    const had = this.keptTimeline(text);
    if (had) return had;
    const cache = this._timelines || (this._timelines = []);
    const tl = bs.newTimeline(text);
    cache.unshift({ text, tl });
    while (cache.length > 3) cache.pop().tl.free();
    // its clock is the program's: what plays it takes this one, and asks the Worker for none
    if (this.clocks) { try { this.clocks.keep(text, tl.clock()); } catch { /* a module before the clock */ } }
    return tl;
  }

  /** The engine's Timeline of `text` if the page has it already (programTimeline), else null: it checks nothing. */
  keptTimeline(text) {
    const cache = this._timelines || [];
    const i = cache.findIndex((e) => e.text === text && !e.tl.freed);
    if (i < 0) return null;
    const [e] = cache.splice(i, 1);
    cache.unshift(e);
    return e.tl;
  }

  /**
   * The program's clock of `text` (the engine's: a BeatscriptClock, render-model.js clockOf) if the page has it now: one made
   * off this thread (clock-client.js), a render's, or its kept Timeline's; else null. It checks nothing.
   */
  clockFor(text) {
    if (typeof text !== 'string') return null;
    const had = this.clocks ? this.clocks.have(text) : null;
    if (had) return had;
    const tl = this.keptTimeline(text);
    if (!tl) return null;
    let c = null;
    try { c = tl.clock(); } catch { return null; }
    if (this.clocks) this.clocks.keep(text, c, false);
    return c;
  }

  /**
   * The program's clock of `text`, once it is here: a Promise (clockFor's, else made in the Worker, clock-client.js), null for a
   * text it will not take. Nothing waits for it to start a sound.
   */
  clockSoon(text) {
    const had = this.clockFor(text);
    if (had) return Promise.resolve(had);
    return this.clocks ? this.clocks.get(text) : Promise.resolve(null);
  }

  /**
   * Seconds into the program the live engine plays, at the frame's bar (the runtime's whole bar, the marks's fraction), on the
   * program's clock (a song that loops goes round it: the engine's). null until the page has the program's Timeline.
   */
  engineSeconds(f) {
    const st = f.status;
    const mb = f.marks && typeof f.marks.bar === 'number' && Number.isFinite(f.marks.bar) ? f.marks.bar : null;
    const bar = Math.max(0, st.bar + (mb != null ? mb - Math.floor(mb) : 0));
    // a frame never checks a text: the clock the page has, else asked for once (made in the Worker: a check of a very long
    // program takes seconds); until then no time
    const text = this.driver && this.driver.evalText;
    const clock = this.clockFor(text);
    if (!clock) {
      if (this._clockAsked !== text && typeof text === 'string') {
        this._clockAsked = text;
        this.clockSoon(text);
      }
      return null;
    }
    return clock.runSeconds(bar);
  }

  setSourcePref(src) {
    this.sourcePref = this.sourcePref === src ? 'auto' : src;
    prefSet('source', this.sourcePref);
    this.updateTransport();
    if (this.isPlaying()) this.play('switch');
  }

  setFollow(on) {
    this.follow.setOn(on);
    prefSet('follow', on ? '1' : '0');
    this.updateFollowButton();
  }

  updateFollowButton() {
    this.el['btn-follow'].setAttribute('aria-pressed', String(this.follow.on));
  }

  // ---- the frame ------------------------------------------------------------------------------------------------------

  clockNow() {
    return this.manual && this.clock ? this.clock.t : performance.now() / 1000;
  }

  loop() {
    const step = () => {
      if (this.bg) this.bg.frame();
      try { this.renderFrame(this.clockNow()); } catch (e) { console.error('beatscript: frame', e); }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  /** One pass at time `now` (seconds on the page's clock): service the runtime, then paint everything from its marks. */
  renderFrame(now) {
    // a hidden page paints nothing (the browser has stopped the frames anyway; this covers a caller that is not a frame), but the
    // runtime is still serviced, so sections, loads and ramps go on with the sound
    if (this.bg && document.hidden) return this.serviceOnly();
    this.meter();
    this.syncRenderRun();
    const d = this.driver;
    const f = d ? d.tick() : null;
    if (!f) {
      this.updateTime(null);
      return null;
    }
    const text = this.editor.text;
    const fresh = text === f.evalText;
    const sections = this.evalReport ? this.evalReport.sections : null;
    const head = headerModel(f.status, f.marks, sections);
    this.renderHeader(head, fresh);
    if (fresh) {
      const ed = this.editor;
      const sc = ed.scroller;
      const frame = { marks: f.marks, text, layout: ed.layout(), offset: sc.scrollTop, fresh, now };
      const defFlash = this.follow.defFlash(frame);
      const v = this.follow.update(frame);
      if (v != null) {
        sc.scrollTop = v;
        frame.offset = sc.scrollTop;
      }
      this.painter.paint(deriveModel(f.marks, text, { reduced: this.reduced, now, defFlash }));
      this.renderEdges(this.follow.edges(frame));
    } else {
      this.painter.clear();
      this.renderEdges([]);
    }
    this.renderDecks(f.marks);
    const live = !!(f.grid && f.grid.playing && (f.grid.playing.A || f.grid.playing.B));
    if (live !== this._engineLive) {
      this._engineLive = live;
      this.updateTransport();
    }
    this.updateTime(f);
    this.afterFrame(f, head);
    return f;
  }

  afterFrame(f, head) {
    this.checkEnded(head.ended);
    this.queueFrame(f);
    this.emit('frame', f);
  }

  /** The song ended, or the streamed render ran out of audio and nothing more is coming. */
  checkEnded(ended) {
    // a render's end is its audio's (with loop on it never ends, whatever the runtime says of the song)
    const over = this.player && this.player.kind === 'render' ? this.player.state === 'ended' : ended || (this.player && this.player.state === 'ended');
    if (over && !this._ended && this.driver.src) {
      this._ended = true;
      // with something up next the end is a track boundary: the queue goes on at once (no tail), if a listener is there
      if (this.upNext.wants() && !this.record) this.upNext.frame({ ended: true });
      else setTimeout(() => this.songEnded(), 1500);
    } else if (!over) this._ended = false;
  }

  /** Service the runtime and nothing else: no painting. What runs while the page is hidden (background.js calls it). */
  serviceOnly() {
    this.syncRenderRun();
    const f = this.driver ? this.driver.tick() : null;
    if (!f) return null;
    this.checkEnded(!!(f.marks && f.marks.ended));
    this.queueFrame(f);
    return f;
  }

  // ---- the up-next queue ----------------------------------------------------------------------------------------------

  /** Every frame (and every hidden service pass): a play length reached on a bar line advances the queue. */
  queueFrame(f) {
    if (this.record || !f || !f.status || !this.upNext.wants()) return;
    this.upNext.frame({ bar: f.status.bar || 0 });
  }

  /** Play a queue item from bar 1: a fresh run, never a hot reload into the one that just ended. */
  async playQueued(item) {
    if (!item || typeof item !== 'object') return;
    const title = typeof item.title === 'string' && item.title ? item.title : '';
    this.stop();
    this._queuedItem = item;
    try {
      if (typeof item.text === 'string' && item.text) {
        // a share link's text: the server verified it, and the page checks the CID again before it plays
        this.setProgram(item.text, { name: title || 'up next', cid: item.cid });
        if (!this.report || !this.report.ok || this.report.cid !== item.cid) {
          this.banner({ kind: 'error', text: `Refused: the queued program for ${shortCid(String(item.cid || ''))} is not the program its CID names. The queue stopped.` });
          return;
        }
        await this.play('load');
      } else if (item.source === 'example' && typeof item.example === 'string') {
        await this.loadExample(item.example, { play: true });
      } else if (typeof item.cid === 'string') {
        await this.loadByCid(item.cid, { play: true });
      }
      this.toast(`Up next: ${title || shortCid(String(item.cid || ''))}`, 'info');
    } catch (e) {
      this._queuedItem = null;
      this.showError(e);
    }
  }

  /** The queue did not advance: a pause (why) shows "Still listening?"; an empty queue or an error ends as a song always has. */
  queuePaused(why, err) {
    if (why) {
      this.stop();
      this.banner({ kind: 'info', html: [h('span', { class: 'grow' }, pauseMessage(why))], actions: [{ label: 'Play', primary: true, run: () => { this.banner(null); this.upNext.resume(); } }] });
      return;
    }
    if (err) console.warn('beatscript: up next', err);
    if (this._ended) this.songEnded();
  }

  /** The queue, read-only here: what is up next (MCP writes it; the radio player at /radio edits its own). */
  renderUpNext() {
    if (this.record) return;
    let el = this.el.upnext;
    if (!el) {
      el = h('aside', { class: 'upnext', id: 'upnext', 'aria-label': 'Up next', hidden: '' });
      this.el.banner.after(el);
      this.el.upnext = el;
    }
    const items = this.upNext.items;
    if (!items.length && !this.upNext.pausedReason) {
      el.hidden = true;
      el.replaceChildren();
      return;
    }
    el.hidden = false;
    const names = items.slice(0, 5).map((it) => h('li', {}, trunc(it.title || shortCid(String(it.cid || '')), 60)));
    const more = items.length > 5 ? [h('li', { class: 'more' }, `+${items.length - 5} more`)] : [];
    const paused = this.upNext.pausedReason ? [h('span', { class: 'upnext-paused' }, 'paused: still listening? press play')] : [];
    // the player: the same items (stored ones, by CID) queued on the radio page, as a playlist with its render statuses
    const cids = items.map((it) => String(it.cid || '')).filter((c) => /^z[1-9A-HJ-NP-Za-km-z]{20,120}$/.test(c)).slice(0, 20);
    const player = cids.length ? [h('a', { class: 'upnext-player', href: `/radio?queue=${cids.join(',')}`, title: 'Open these in the radio player: a playlist with each one\'s render status' }, 'open in the player')] : [];
    el.replaceChildren(h('span', { class: 'upnext-lbl' }, `Up next (${items.length})`), h('ol', {}, ...names, ...more), ...paused, ...player);
  }

  /** The page is visible again: the sound is audible again and the paint catches up at once, not at the next frame. */
  resync() {
    this.updateTransport();
    try { this.renderFrame(this.clockNow()); } catch (e) { console.error('beatscript: resync', e); }
  }

  songEnded() {
    if (this.driver && this.driver.src && !this.record) {
      this.toast(this.player && this.player.kind !== 'render' ? renderEndedMessage(!!(this.evalReport && this.evalReport.loops)) : 'The song ended.', 'info');
      this.stop();
    }
  }

  setText(el, s) {
    if (el.textContent !== s) el.textContent = s;
  }

  renderHeader(hm, fresh) {
    const el = this.el;
    const rep = this.evalReport;
    if (this.hero) this.hero.onHeader(hm); // the landing's "drop · bar 3 of 72" and its progress line
    if (!hm || !hm.running) {
      this._last.sec = null; // the running branch caches what it wrote; this one overwrites it
      this.setText(el['h-sec-txt'], this.report && this.report.ok ? 'ready' : 'stopped');
      el['h-bar'].hidden = true; el['h-phrase'].hidden = true; el['h-gen'].hidden = true;
      el['h-prog-fill'].style.width = '0%';
      this.setText(el['h-state'], '');
      return;
    }
    // an `arrange { }` with mutations: the section as written (not its lowered `drop@2`), and the generations it reads
    const ag = rep && rep.arrange ? arrangeLabel(arrangePlay(rep.arrange, hm.songBar), rep.arrange) : null;
    if (ag) hm = { ...hm, section: ag.section };
    const pre = hm.section ? `section${hm.secN != null ? ` ${hm.secN}/${hm.secM}` : ''}` : rep && rep.loops ? 'loop' : 'playing';
    const secTxt = hm.section ? `${pre} · ${hm.section}` : pre;
    if (this._last.sec !== secTxt) {
      this._last.sec = secTxt;
      // the prefix is its own span: a phone hides it while a section plays, so the section's name stays (css: .h-pre)
      el['h-sec-txt'].replaceChildren(...(hm.section ? [h('span', { class: 'h-pre' }, `${pre} · `), h('span', { class: 'nm' }, hm.section)] : [pre]));
    }
    el['h-bar'].hidden = false;
    this.setText(el['h-bar'], hm.songBars ? `bar ${hm.songBar}/${hm.songBars}` : `bar ${hm.bar}`);
    el['h-phrase'].hidden = false;
    const bip = hm.barInPhrase || 1;
    this.lights.forEach((l, i) => {
      const cls = i + 1 === bip ? 'now' : i + 1 < bip ? 'on' : '';
      if (l.className !== cls) l.className = cls;
    });
    el['h-gen'].hidden = hm.gen == null && !ag;
    if (ag) this.setText(el['h-gen'], hm.gen != null ? `gen ${hm.gen} · ${ag.text}` : ag.text);
    else if (hm.gen != null) this.setText(el['h-gen'], `gen ${hm.gen}`);
    if ((el['h-gen'].title || '') !== (ag ? ag.title : '')) el['h-gen'].title = ag ? ag.title : '';
    el['h-prog-fill'].style.width = `${clamp((hm.progress || 0) * 100, 0, 100).toFixed(2)}%`;
    const state = hm.ended ? 'ended' : !fresh ? 'edited since eval: ⌘↵ to apply' : '';
    this.setText(el['h-state'], state);
    el['h-state'].classList.toggle('stale', !fresh);
  }

  updateStale() {
    if (!this.driver || !this.driver.src) return;
    const fresh = this.editor.text === this.driver.evalText;
    this.setText(this.el['h-state'], fresh ? '' : 'edited since eval: ⌘↵ to apply');
    this.el['h-state'].classList.toggle('stale', !fresh);
  }

  renderEdges(edges) {
    const sig = edges.map((e) => `${e.line}${e.above ? 'u' : 'd'}`).join(',');
    if (sig === this.edgesSig) return;
    this.edgesSig = sig;
    const box = this.editor.edges;
    box.replaceChildren();
    let up = 0;
    let down = 0;
    for (const e of edges) {
      const b = h('button', { type: 'button', class: `edge ${e.above ? 'up' : 'down'}`, 'aria-label': `line ${e.line} fired off-screen, jump to it` }, `${e.above ? '▲' : '▼'} ${e.line}`);
      b.style[e.above ? 'top' : 'bottom'] = `${6 + (e.above ? up++ : down++) * 26}px`;
      b.addEventListener('click', () => this.editor.revealLine(e.line - 1, true));
      box.append(b);
    }
  }

  renderDecks(marks) {
    if (this.el.decks.hidden) return;
    const text = this.driver.evalText || '';
    if (!this.roles || this.roles.text !== text) {
      const roles = { A: new Set(), B: new Set() };
      for (const m of text.matchAll(/deck\s+([AB])\s*:([^\n]*(?:\n\s*\|[^\n]*)*)/g)) {
        for (const r of m[2].matchAll(/(?:^|\|)\s*(kick|snare|hihat|clap|bass|melody|harmony|arp)\b/g)) roles[m[1]].add(r[1]);
      }
      for (const f of (marks && marks.fires) || []) if (roles[f.deck]) roles[f.deck].add(f.role);
      this.roles = { text, roles, els: {} };
      for (const d of ['A', 'B']) {
        const ul = $(`deck-${d}`).querySelector('ul');
        ul.replaceChildren(...[...roles[d]].map((r) => {
          const b = h('b', {});
          const li = h('li', {}, r, h('i', {}, b));
          this.roles.els[`${d}:${r}`] = { li, b };
          return li;
        }));
      }
    }
    const lvl = {};
    for (const f of marks.fires || []) {
      const k = clamp(1 - f.age_beats / 1, 0, 1);
      const key = `${f.deck}:${f.role}`;
      lvl[key] = Math.max(lvl[key] || 0, k);
    }
    for (const [key, e] of Object.entries(this.roles.els)) {
      const k = lvl[key] || 0;
      const w = `${Math.round(k * 100)}%`;
      if (e.b.style.width !== w) e.b.style.width = w;
      e.li.classList.toggle('on', k > 0);
    }
  }

  meter() {
    if (!this.analyser) return;
    if (!this._buf) this._buf = new Float32Array(this.analyser.fftSize);
    this.analyser.getFloatTimeDomainData(this._buf);
    let s = 0;
    for (let i = 0; i < this._buf.length; i++) s += this._buf[i] * this._buf[i];
    const w = clamp(Math.sqrt(s / this._buf.length) * 3.2, 0, 1);
    this.el.meter.style.width = `${(w * 100).toFixed(0)}%`;
  }

  // ---- the transport bar -----------------------------------------------------------------------------------------------

  updateTransport() {
    const el = this.el;
    const playing = this.isPlaying();
    const starting = this.isStarting();
    const going = playing || starting;
    el['btn-play'].classList.toggle('on', going);
    el['btn-play'].setAttribute('aria-label', going ? 'Stop' : 'Play');
    el['btn-play'].title = going ? 'Stop (Esc)' : 'Evaluate and play (Cmd/Ctrl+Enter)';
    // the heart: while a program plays, keep this spot to change later (the same Mark this as the phone's)
    el['btn-mark'].hidden = !playing || this.record || !(this.driver && this.driver.evalCid);
    const eng = this.engineSrc ? 'ready' : this.engineState;
    const pending = this.pendingPlayer && this.pendingPlayer.kind === 'render' ? this.pendingPlayer : null;
    // the sound settings (behind the gear): the person's choice is the pressed one, auto by default; what plays is said below it
    const be = el['src-engine'];
    const bs = el['src-stream'];
    const br = el['src-render'];
    for (const b of [el['src-auto'], be, bs, br]) b.setAttribute('aria-pressed', String(b.dataset.src === this.sourcePref));
    this.setText(el['t-src-note'], sourceNote(this.sourcePref));
    br.disabled = !this.canRender(null);
    br.title = br.disabled ? 'Rendering here needs the language module' : 'Render the whole track in this browser first, then play it as one audio file: no live engine, no stutter';
    const rp = playing && this.player && this.player.kind === 'render' ? this.player : null;
    el['rd-ctl'].hidden = !rp;
    if (rp) {
      const paused = rp.paused || rp.state === 'ended';
      el['rd-pause'].setAttribute('aria-label', paused ? 'Resume' : 'Pause');
      el['rd-pause'].title = paused ? 'Resume the render' : 'Pause the render';
      el['rd-pause'].classList.toggle('paused', paused);
      el['rd-loop'].checked = rp.loop;
    }
    be.disabled = eng === 'failed';
    be.title = eng === 'failed' ? `The engine did not load: ${this.engineError}` : eng === 'ready' ? 'Live engine in this page: edits land on the next bar' : 'The engine loads when you first press play';
    bs.disabled = this.serverOk === false;
    bs.title = this.serverOk === false ? 'The server is not reachable' : "The server's render, streamed";
    // the status: one word (playing, loading, stopped), the long form only adding a render's progress; what the sound is doing in
    // detail (`stream · 8.3 s ahead`) is the status's title and the sound settings' line (source-model.js transportStatus)
    const g = playing && this.driver.last && this.driver.last.grid;
    const p = playing ? this.player : null;
    const s = transportStatus({
      record: this.record, progName: this.progName,
      pending: pending ? { state: pending.state, progress: pending.progress, error: pending.error } : null,
      render: rp ? { state: rp.state, rendered: rp.rendered } : null,
      stream: p && !rp ? { state: p.state, error: p.error, ahead: ['connecting', 'buffering', 'error'].includes(p.state) ? 0 : p.buffered() } : null,
      engine: playing && !p, sounding: !!(g && g.playing && (g.playing.A || g.playing.B)),
      // pressed, and its sound is on its way: a stream that has not sent its first byte, or the program being stored first
      starting, startingStream: !playing && !!this.pendingPlayer && this.pendingPlayer.kind !== 'render',
      engineState: eng, engineError: this.engineError, wasmOk: this.wasmOk, serverOk: this.serverOk,
    });
    // new status words may not fit where the old ones did: the bar fits again (only when they or its controls change)
    const fitKey = `${s.long}|${el['rd-ctl'].hidden}|${el['btn-mark'].hidden}`;
    if (fitKey !== this._fitKey) { this._fitKey = fitKey; this.fitTransport(); }
    this.setText(el['st-long'], s.long);
    this.setText(el['st-short'], s.word);
    const tip = s.detail || s.word;
    if (el['t-status'].title !== tip) el['t-status'].title = tip;
    this.setText(el['t-detail'], s.detail ? `Now: ${s.detail}` : '');
    el['t-status'].dataset.kind = s.kind;
    el['t-status'].classList.toggle('busy', s.busy);
    // the tempo: the runtime's now while it plays; stopped, the loaded program's one tempo (the engine's), none when it moves
    const bpm = transportTempo({ playing, grid: g || null, clock: this.report && this.report.ok ? this.clockFor(this.reportText) : null });
    this.setText(el['t-bpm'], bpm ? `${Math.round(bpm * 10) / 10} bpm` : '');
    if (this.bg) this.bg.sync();
    if (this.hero) this.hero.sync(); // the landing's Play is this bar's play, kept in step
  }

  updateTime(f) {
    const el = this.el['t-time'];
    const playing = this.isPlaying();
    // the song's length: the evaluated program's while it plays, else the checked text's (a looping program has none)
    const secs = (playing && this.player && this.player.kind === 'render' && this.player.duration) || (playing && this.evalReport && this.evalReport.seconds) || (this.report && this.report.seconds) || (this.evalReport && this.evalReport.seconds) || null;
    let cur = null;
    if (playing && f) {
      if (this.player) cur = this.player.mediaTime();
      else if (f.status && f.status.bar != null) cur = this.engineSeconds(f);
    }
    if (cur == null) cur = 0; // stopped (or not yet sounding): 0:00 / <length>
    this.setText(el, secs ? `${fmtTime(cur)} / ${fmtTime(secs)}` : fmtTime(cur));
    if (!f) return;
    if (this.player && this.player.kind === 'render') {
      const sk = this.el['rd-seek'];
      if (!this._seeking) sk.value = String(cur);
    }
    if (this.player && this.player.state !== this._lastPlayerState) {
      this._lastPlayerState = this.player.state;
      this.updateTransport();
    } else if (this.player && this.player.kind !== 'render' && this.player.state === 'playing') {
      const b = this.player.buffered().toFixed(1);
      if (b !== this._lastBuf) { this._lastBuf = b; this.updateTransport(); }
    }
  }

  // ---- fmt, share, open ------------------------------------------------------------------------------------------------------

  fmt() {
    if (!this.beatscript) return;
    const text = this.editor.text;
    let r;
    try { r = this.beatscript.fmt(text); } catch (e) { this.showError(e); return; }
    if (!r.ok) {
      this.runCheckNow();
      this.toast('Cannot format: fix the errors first.', 'warn');
      const first = (r.diagnostics || [])[0];
      if (first) this.editor.jumpTo(first.line, first.col, first.end_col);
      return;
    }
    const caret = this.editor.ta.selectionStart;
    // The formatter keeps the `#!` header lines, the comments and the blank lines between blocks (`text`), as the server's does
    // for eval, load, queue, share and push_private, so this button and an assistant's program agree; this button (like the MCP
    // fmt tool and `beatscript fmt`) also upgrades a BeatScript 1 text to BeatScript 2, which the server's autoformat never does.
    // A module that predates `text` answers the canonical form only (no header, no comments): the `#!` lines at the top (name,
    // license, forked-from) are put back, and the dropped comments are said.
    const kept = typeof r.text === 'string';
    const head = kept ? '' : (/^(?:#![^\n]*\n)+/.exec(text) || [''])[0];
    const out = kept ? r.text : head + r.canonical;
    if (out === text) { this.toast('Already in canonical form.', 'ok'); return; }
    this.editor.replaceUndoable(out);
    const at = mapCaret(text, caret, out);
    this.editor.ta.setSelectionRange(at, at);
    const n = kept ? 0 : (r.comments || []).filter((c) => !/^#!/.test(String(c).trim())).length;
    // fmt upgrades: a BeatScript 1 text (`#! btw 1`, or no version line) comes back as BeatScript 2, the same program under a
    // new CID (`from_cid` is the one it had)
    const up = r.from_cid && r.from_cid !== r.cid ? ` · upgraded to BeatScript 2 (was ${shortCid(r.from_cid)})` : '';
    this.toast(`Formatted · ${shortCid(r.cid)}${up}${n ? ` · ${n} comment${n === 1 ? '' : 's'} dropped (the canonical form has none; Cmd/Ctrl+Z restores them)` : ''}`, 'ok');
    this.runCheckNow();
  }

  // ---- drafts and marks (library.js, docs/MARKS.md) -------------------------------------------------------------------------------

  /** A build from the editor (Cmd+Enter, Play, an opened or composed program): it becomes a draft. Not a scrub, the queue or record mode. */
  noteDraft(text, report) {
    const trig = this._playTrigger;
    if (this.record || this.manual || this._queuedItem || (trig !== 'eval' && trig !== 'load') || !report || !report.cid) return;
    this.library.recordDraft(text, report.cid, this.isPrivate(text, report));
  }

  /**
   * The heart (Mark this): the playing program's CID and where it is, as the header shows it (1-based bar, beat to a
   * hundredth), and what sounds. A public program is stored first when signed in (as streaming stores it) so the mark
   * reaches the account; a private one's mark stays in this browser.
   */
  async markNow() {
    const d = this.driver;
    const f = d && d.last;
    if (!d || !d.src || !d.evalCid || !f || !f.marks) return null;
    const text = d.evalText;
    const report = this.evalReport && this.evalReport.cid === d.evalCid ? this.evalReport : null;
    const priv = this.isPrivate(text, report);
    const { bar, beat } = barBeat(f.marks.bar);
    const section = (f.status && f.status.section) || '';
    const source = d.kind === 'stream' || d.kind === 'render' ? d.kind : 'engine';
    const name = programMeta(text).name;
    const m = { cid: d.evalCid, title: name || libCid(d.evalCid), bar, beat, at: Date.now(), source, via: 'web', ...(section ? { section } : {}), ...(priv ? { private: true } : {}) };
    this.library.addMark(m, text);
    this.toast(`Marked: ${m.title}, ${markLabel(m)}${priv ? '. The program is private, so the mark stays in this browser.' : ''}`, 'ok');
    if (!priv && report && !this.stored.has(report.cid) && this.serverMay(report)) {
      try { await this.ensureStored(report, text); } catch { /* refused or offline: the mark stays here, the sync says so */ }
    }
    return m;
  }

  /** A draft opened from the panel: its text here, else the server's copy by its CID. */
  async openDraft(dr) {
    const text = this.library.text(dr.cid);
    if (text != null) this.setProgram(text, { cid: dr.cid });
    else await this.loadByCid(dr.cid);
    this.closePanel();
    this.showCode({ remember: false });
  }

  /** A mark opened from the panel: its program in the editor, the caret on the lines that sound at its bar. */
  async openMark(m) {
    const text = this.library.text(m.cid);
    if (text != null && this.editor.text !== text) this.setProgram(text, { cid: m.cid });
    else if (text == null && this.cid !== m.cid) await this.loadByCid(m.cid); // a mark from the phone: the account's public copy
    this.closePanel();
    this.showCode({ remember: false });
    this.openAtBar(m.bar, m.beat, m);
  }

  /**
   * The caret to bar `bar` (beat `beat`) of the program in the editor: the first line that sounds there (a shadow run,
   * no sound), else the mark's section line, else the top. Null `bar`: nothing.
   */
  openAtBar(bar, beat = 1, m = null) {
    if (bar == null) return;
    const text = this.editor.text;
    const pos = { bar, beat };
    let line = lineAtBeat(this.beatscript, text, markBeat(pos), (this.report && this.report.tempo) || 120);
    if (line == null && m && m.section) line = sectionLine(text, m.section);
    this.editor.jumpTo((line ?? 0) + 1, 1);
    const label = m ? `Mark: ${m.title || libCid(m.cid)}, ${markLabel(m)}` : `Bar ${bar}`;
    this.toast(`${label}. The caret is on ${line == null ? 'the top' : 'the first line that sounds there'}; press Play to hear it.`, 'info');
  }

  // ---- panels (generate, share, open, MCP, sign-in): loaded when first asked for ----------------------------------------------------

  async panel(which) {
    try {
      const m = await import('./panels.js');
      this.panels = this.panels || new m.Panels(this);
      this.panels.show(which);
    } catch (e) {
      this.showError(e);
    }
  }

  closePanel() {
    if (this.panels) this.panels.close();
    else this.el.drawer.hidden = true;
    this.syncModes();
  }

  /** The mode tabs (generate, radio) are one group: exactly the active mode's tab shows as active, the others do not. */
  syncModes() {
    const cur = activeMode(this.panels && this.panels.current, location.pathname);
    for (const [m, id] of Object.entries(MODE_TABS)) {
      const el = document.getElementById(id);
      if (!el) continue;
      if (id === 'lnk-radio') { if (m === cur) el.setAttribute('aria-current', 'page'); else el.removeAttribute('aria-current'); } else el.setAttribute('aria-expanded', String(m === cur));
    }
  }

  /** The mode tabs that show as active now (the test's view of the group). */
  activeModes() {
    return Object.values(MODE_TABS).filter((id) => { const e = document.getElementById(id); return e && (e.getAttribute('aria-expanded') === 'true' || e.getAttribute('aria-current') === 'page'); });
  }

  async startSession() {
    if (this.record || this.serverOk === false) return;
    try {
      const m = await import('./session.js');
      this.session = new m.SessionLink(this);
      this.session.start();
    } catch (e) {
      console.warn('beatscript: no session link', e);
    }
  }

  // ---- words on the page ---------------------------------------------------------------------------------------------------------

  /** A toast: `msg`, then `detail`'s lines (a pre), or a `link` ({href, label}: opens in a new tab, and the toast stays longer). */
  toast(msg, kind = 'info', detail, link) {
    if (this.record) return;
    const more = link && link.href ? [' ', h('a', { class: 'link', href: link.href, target: '_blank', rel: 'noopener' }, link.label || 'learn more')] : [];
    const t = h('div', { class: `toast ${kind}` }, trunc(msg), ...more, ...(detail && detail.length ? [h('pre', {}, trunc(detail.slice(0, 60).join('\n'), 4000))] : []));
    this.el.toasts.append(t);
    setTimeout(() => t.remove(), kind === 'error' || more.length ? 9000 : 5000);
  }

  showError(e) {
    const d = describeError(e);
    this.toast(d.title, d.kind, d.lines, d.link);
    return d;
  }

  /**
   * The strip under the header: {kind, text|html, actions:[{label, run, primary}], from}; null clears it. `from` names who put it
   * up (bannerFrom), so a part of the page clears only its own.
   */
  banner(b) {
    const el = this.el.banner;
    el.dataset.from = (b && b.from) || '';
    if (!b || (this.record && !this.stage)) {
      el.hidden = true;
      el.replaceChildren();
      return;
    }
    el.className = `banner ${b.kind || ''}`;
    const kids = b.html || [h('span', { class: 'grow' }, b.text, ...(b.detail ? [h('code', {}, ` ${b.detail}`)] : []))];
    el.replaceChildren(...kids, ...(b.actions || []).map((a) => {
      const btn = h('button', { type: 'button', class: `tb tb-sm${a.primary ? ' primary' : ''}` }, a.label);
      btn.addEventListener('click', a.run);
      return btn;
    }));
    el.hidden = false;
  }

  /** Who put up the strip under the header ('' for none, or a banner that did not say). */
  bannerFrom() {
    return this.el.banner.hidden ? '' : this.el.banner.dataset.from || '';
  }

  // ---- events for the session link and the panels ---------------------------------------------------------------------------------------

  on(fn) {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  emit(type, data) {
    for (const fn of this.listeners) {
      try { fn(type, data); } catch (e) { console.warn('beatscript: listener', e); }
    }
  }

  // ---- record mode: ?record=1 [&clock=manual], window.__beatscript (window.__btw) ------------------------------------------------------------

  /** What a report to the server says (session link, MCP get). */
  reportState() {
    const d = this.driver;
    const f = d && d.last;
    const st = (f && f.status) || {};
    const text = this.editor.text;
    // a private program (restricted, assets, `#! visibility: private`) is not reported: no text, no CID, none of the diagnostics (they quote it)
    const checked = this.beatscript ? (this.reportText === text ? this.report : this.runCheckNow()) : null;
    const withheld = this.isPrivate(text, checked);
    return {
      text: withheld ? '' : text,
      withheld,
      cid: withheld ? '' : this.cid || '',
      playing: this.isPlaying(),
      source: d && d.kind ? d.kind : '',
      section: withheld ? '' : st.section || '',
      section_num: this.evalReport && st.song_bar != null ? 1 + (this.evalReport.sections || []).findIndex((s) => st.song_bar - 1 >= s.start && st.song_bar - 1 < s.start + s.bars) : 0,
      sections_total: this.evalReport ? (this.evalReport.sections || []).length : 0,
      bar: st.song_bar ?? st.bar ?? 0,
      bars_in_section: st.section_bars ?? 0,
      phase: st.bar_in_phrase ?? 0,
      marks: f && !withheld ? f.marks : null,
      diagnostics: withheld ? [] : (this.report && this.report.diagnostics) || [],
      presence: this.presence.snapshot(),
      ts: new Date().toISOString(),
      // what the listener hears (crossfader, levels, mutes, EQ kills, filters, vocoder): null from a stream or an older engine
      mixer: reportedMixer(d && d.kind, this.engine && typeof this.engine.mixer === 'function' ? this.engine.mixer() : null),
    };
  }

  lineText(i) {
    const s = lineStarts(this.editor.text);
    return this.editor.text.slice(s[i], s[i + 1] ?? undefined);
  }
}

void lineOf; void makeByteMapper; void spanRange; void diagLine; void ManualClock;
