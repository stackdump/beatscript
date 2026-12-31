// The module facade. Loads the real wasm (wasm/beatscript.js + beatscript_bg.wasm, built from the Rust crates and
// committed to the deploy by hand, never to git) or, with ?mock=1, the stand-in in wasm-mock.js, and
// answers parsed JSON. If the module cannot be loaded the page degrades: `loadBeatscript` rejects and the page
// says so and keeps a plain editor.
//
// Every export is looked up by its name (beatscript_check, BeatscriptRun, ...) and, for the release after the rename, by the
// name it had before (btw_check, BtwRun, ...: LEGACY), so a module from either side of the deploy works. A required export
// that is in neither spelling is an error here, at load, never a feature that quietly turns off; an optional one is null and
// the page has a fallback for it (FEATURES says which). (rename-to-beatscript: keep. This file spells the old names on purpose.)

import { clockOf } from './render-model.js';

const j = (s) => (typeof s === 'string' ? JSON.parse(s) : s);

/** The module's exports the page uses: facade name -> [export, required]. An optional one's facade member is null when it is missing. */
export const FEATURES = Object.freeze({
  check: ['beatscript_check', true],
  fmt: ['beatscript_fmt', true],
  open: ['beatscript_open', true],
  share: ['beatscript_share', true],
  instruments: ['beatscript_instruments', true],
  generation: ['beatscript_generation', true],
  cheatsheet: ['beatscript_cheatsheet', true],
  highlight: ['beatscript_highlight', true],
  newRun: ['BeatscriptRun', true],
  /** an `import` of a CID the page was told; without it the page cannot check a program that imports one */
  know: ['beatscript_know', false],
  /** the seeded generator; without it the page asks POST /api/generate */
  generate: ['beatscript_generate', false],
  /** a radio station's answer; djweb does not have it (the page asks POST /api/station) */
  station: ['beatscript_station', false],
  genres: ['beatscript_genres', false],
  /** the language service (crates/beatscriptls); without it the editor has no completion, hover or quick-fixes */
  ls: ['BeatscriptLs', false],
  /** a program's spoken samples (`from say`); without it the page plays a program without them */
  speech: ['beatscript_speech', false],
  /** the recordings a program names (`let NAME = audio "sha256:..."`); without it the page plays a program without them */
  audio: ['beatscript_audio', false],
  /** the listener's EQ written into the text (the editor's "Write to code"); without it the key says to reload */
  writeEq: ['beatscript_write_eq', false],
  /** the Timeline's view (djlive::view) */
  timelineView: ['beatscript_timeline_view', false],
  /** the Timeline's ruler step at a bar's width */
  rulerStep: ['beatscript_ruler_step', false],
  /** the bar a tap on the Timeline lands on */
  snapBar: ['beatscript_snap_bar', false],
  /** the seconds a bar starts at, through the program's tempo map */
  barSeconds: ['beatscript_bar_seconds', false],
  /** one program's Timeline, checked once: its view, the section under a bar, the playhead, a tap's bar and its clock (the
   * engine's tempo map: every bar-to-second and second-to-bar the page reads, the render's and the stream's grid, the time
   * line, a seek, the position line); without it the Timeline says to reload, a render is refused and the stream and the time
   * line keep no song position */
  newTimeline: ['BeatscriptTimeline', false],
  /** a program's clock rebuilt from its data (BeatscriptClock.from_data: a Worker checked the program, clock-client.js); without it
   * the page builds the clock on its own thread, as the Timeline does */
  clockFromData: ['BeatscriptClock', false],
  /** the beats in a bar, the engine's (what the Timeline's words for a beat within a bar count in); without it they name the bar */
  beatsPerBar: ['beatscript_beats_per_bar', false],
});

/** Each export's name before the rename (btw -> beatscript): read when the new name is not there. */
export const LEGACY = Object.freeze({
  beatscript_check: 'btw_check',
  beatscript_fmt: 'btw_fmt',
  beatscript_expand: 'btw_expand',
  beatscript_generate: 'btw_generate',
  beatscript_know: 'btw_know',
  beatscript_instruments: 'btw_instruments',
  beatscript_open: 'btw_open',
  beatscript_share: 'btw_share',
  beatscript_generation: 'btw_generation',
  beatscript_highlight: 'btw_highlight',
  beatscript_cheatsheet: 'btw_cheatsheet',
  beatscript_build_info: 'btw_build_info',
  beatscript_station: 'btw_station',
  BeatscriptRun: 'BtwRun',
  BeatscriptLs: 'BtwLs',
});

/** The export `name` of `mod`, under its name or the one it had before the rename; null when it has neither. */
export function exportOf(mod, name) {
  if (typeof mod[name] === 'function') return mod[name];
  const old = LEGACY[name];
  return old && typeof mod[old] === 'function' ? mod[old] : null;
}

/** Which of FEATURES the module has: {found: [...], missing: [...], missingRequired: [...]}. */
export function featuresOf(mod) {
  const found = [];
  const missing = [];
  const missingRequired = [];
  for (const [feature, [name, required]] of Object.entries(FEATURES)) {
    if (exportOf(mod, name)) found.push(feature);
    else {
      missing.push(feature);
      if (required) missingRequired.push(`${feature} (${name})`);
    }
  }
  return { found, missing, missingRequired };
}

export async function loadBeatscript({ mock = false } = {}) {
  let mod;
  let wasmUrl = null;
  if (mock) {
    mod = (await import('./wasm-mock.js')).mockModule();
  } else {
    const glue = new URL('../wasm/beatscript.js', import.meta.url);
    // the URL the page preloads (the server's <link rel=preload data-beatscript-wasm>, ?v=<its ETag>): the download
    // began with the HTML, and the browser keeps it for good; without the link, beside this file
    const pre = typeof document !== 'undefined' ? document.querySelector('link[rel="preload"][data-beatscript-wasm]') : null;
    wasmUrl = pre && pre.href ? pre.href : new URL('../wasm/beatscript_bg.wasm', import.meta.url).href;
    mod = await import(glue.href);
    await mod.default({ module_or_path: wasmUrl });
  }
  return makeFacade(mod, wasmUrl);
}

export function makeFacade(mod, wasmUrl = null) {
  const { missingRequired } = featuresOf(mod);
  if (missingRequired.length) throw new Error(`the BeatScript module lacks ${missingRequired.join(', ')}: it is not the one this page was built with`);
  const f = (name) => exportOf(mod, name);
  const check = f('beatscript_check');
  const fmt = f('beatscript_fmt');
  const open = f('beatscript_open');
  const share = f('beatscript_share');
  const know = f('beatscript_know');
  const instruments = f('beatscript_instruments');
  const generation = f('beatscript_generation');
  const cheatsheet = f('beatscript_cheatsheet');
  const expand = f('beatscript_expand');
  const generate = f('beatscript_generate');
  const station = f('beatscript_station');
  const genres = f('beatscript_genres');
  const speech = f('beatscript_speech');
  const audio = f('beatscript_audio');
  const writeEq = f('beatscript_write_eq');
  const highlight = f('beatscript_highlight');
  const timelineView = f('beatscript_timeline_view');
  const rulerStep = f('beatscript_ruler_step');
  const snapBar = f('beatscript_snap_bar');
  const barSeconds = f('beatscript_bar_seconds');
  const Timeline = f('BeatscriptTimeline');
  const Clock = f('BeatscriptClock');
  const beatsPerBar = f('beatscript_beats_per_bar');
  const bpb = beatsPerBar ? Number(beatsPerBar()) : NaN;
  const Run = f('BeatscriptRun');
  const Ls = f('BeatscriptLs');
  let lastText = null;
  let lastSpans = [];
  return {
    mock: !!mod.mock,
    wasmUrl,
    check: (text) => j(check(text)),
    fmt: (text) => j(fmt(text)),
    open: (s) => j(open(s)),
    share: (text, sig = null, notes = null) => j(share(text, sig, notes)),
    /** Tell the module a program by CID and canonical text (what the server answers for the CID, or a link carried): an `import` of it then checks. null when the module predates it. */
    know: know ? (cid, text) => j(know(cid, text)) : null,
    instruments: () => j(instruments()),
    generation: (text, scope, n) => j(generation(text, scope || null, n)),
    cheatsheet: () => cheatsheet(),
    /** The program with its seed(...), template(...) and gen@N references written out as plain BeatScript; lineage opens it with `#! forked-from:`. null when the module predates it (and in the mock). */
    expand: expand ? (text, lineage = false) => j(expand(text, !!lineage)) : null,
    /** The seeded generator ({genre,bpm,key,length,seed} -> {ok,text,cid,check,...}); null when the module predates it. */
    generate: generate ? (req) => j(generate(JSON.stringify(req || {}))) : null,
    /** A radio station's answer (station-model.js: {station, n, count, segue, ...} -> {ok, station, tracks, segues, ...}); null when the module does not have it (the page asks POST /api/station). */
    station: station ? (req) => j(station(JSON.stringify(req || {}))) : null,
    /** The genres `gen@version` can write, in the generator's order ([] for a version it does not have); null when the module predates it. */
    genres: genres ? (version) => j(genres(version)) : null,
    /** A program's spoken samples, as JSON text ({ok, clips:[{name,text,voice,voice_id,voice_sha256,seed}]}); null when the module predates them. */
    speech: speech ? (text) => speech(text) : null,
    /** The recordings a program names: {ok, tempo, files:[{name,kind,sha256,bpm,key,offset,keylock,license}]}; null when the module predates them. */
    audio: audio ? (text) => j(audio(text)) : null,
    /** The listener's EQ [low, mid, high] dB written into the text: {ok, cid, from16, to16, insert, limited, left, held, text} or {ok: false, error}; null when the module predates it. */
    writeEq: writeEq ? (text, db) => j(writeEq(text, db[0], db[1], db[2])) : null,
    /** The Timeline's view of a program, as JSON text (`beatscript.timeline-view/1`, the bytes the booth embeds); throws `line:col: message` for a text that does not check. null when the module predates it (and in the mock). */
    timelineView: timelineView ? (text) => timelineView(text) : null,
    /** The ruler's label step (1, 2, 4 ... 64 bars) at `px` css px a bar. */
    rulerStep: rulerStep ? (px) => rulerStep(px) : null,
    /** The bar (from 0) a tap at `bar` (fractional) lands on, within a song of `songBars` bars. */
    snapBar: snapBar ? (bar, songBars) => snapBar(bar, songBars) : null,
    /** Seconds from bar 0 to `bar` through the program's tempo; throws for a text that does not check. */
    barSeconds: barSeconds ? (text, bar) => barSeconds(text, bar) : null,
    /**
     * One program's Timeline (BeatscriptTimeline: the text checked once): {json(), view(), sectionAt(bar), playhead(bar),
     * snapBar(bar), barSeconds(bar), clock(), free(), freed}. Bars are from 0; sectionAt is an index into the view's sections, -1
     * for none; clock() is the program's clock (render-model.js clockOf: a BeatscriptClock, kept after the Timeline is freed).
     * Throws `line:col: message` for a text that does not check; null when the module predates it (and in the mock).
     */
    newTimeline: Timeline ? (text) => wrapTimeline(new Timeline(text)) : null,
    /**
     * The program's clock from its data (`BeatscriptClock.data()`, `beatscript.clock/1`, as clock-worker.js posts it): the clock
     * (render-model.js clockOf) whose every answer is the engine's, built without a check. Throws for data that is not a clock's;
     * null when the module predates it.
     */
    clockFromData: Clock && typeof Clock.from_data === 'function' ? (data) => clockOf(Clock.from_data(data)) : null,
    /** The beats in a bar, as the engine counts them; null when the module predates it. */
    beatsPerBar: bpb > 0 ? bpb : null,
    /** [[start16, end16, class], ...] */
    highlight(text) {
      if (text === lastText) return lastSpans;
      lastSpans = j(highlight(text));
      lastText = text;
      return lastSpans;
    },
    newRun() {
      return wrapRun(new Run());
    },
    /** The language service (BeatscriptLs, crates/beatscriptls) when the module has it; null in the mock or an older module. */
    ls: Ls ? () => new Ls() : null,
  };
}

function wrapTimeline(raw) {
  const t = {
    raw,
    freed: false,
    json: () => raw.json(),
    /** the view, parsed (once) */
    view: () => t._view || (t._view = JSON.parse(raw.json())),
    sectionAt: (bar) => raw.section_at(bar),
    playhead: (bar) => raw.playhead(bar),
    snapBar: (bar) => raw.snap_bar(bar),
    barSeconds: (bar) => raw.bar_seconds(bar),
    /** the program's clock, once (its own wasm object: it outlives this Timeline's free) */
    clock() {
      if (t._clock) return t._clock;
      if (typeof raw.clock !== 'function') throw new Error('this page\'s module predates the engine\'s clock (BeatscriptClock): reload the page');
      return (t._clock = clockOf(raw.clock()));
    },
    free() {
      if (t.freed) return;
      t.freed = true;
      if (raw.free) raw.free();
    },
  };
  return t;
}

function wrapRun(raw) {
  return {
    raw,
    eval: (text) => j(raw.eval(text)),
    stop: () => j(raw.stop()) || [],
    /** grid: {deck, beat, bpm, playing:{A,B}} or null */
    service: (grid) => j(raw.service(JSON.stringify(grid || null))) || [],
    marks: () => j(raw.marks()),
    status: () => j(raw.status()),
    cid: () => raw.running_cid() || null,
    /** what the next bar line will ask of the decks' recordings ({bar, calls} or null), a bar early; null when the module predates it */
    ahead: () => (typeof raw.ahead === 'function' ? j(raw.ahead()) : null),
    free() {
      if (raw.free) raw.free();
    },
  };
}
