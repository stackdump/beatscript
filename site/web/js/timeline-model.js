// The Timeline view's arithmetic, with no DOM (timeline.js draws; this file is unit-tested in site/test/unit.mjs).
//
// The Timeline is READ-ONLY (docs/TIMELINE.md §8.8, Matt 2026-12-03: the editor / DAW view is the desktop's; the web and the
// phone show the program): sections, lanes and their blocks from the checker's `timeline` report (docs/BEATSCRIPT.md, "The
// `timeline` report"), and a playhead that follows the running program. Nothing here edits: no drag, resize, split, mute,
// solo or bake, and no draft / apply bar. A block of a private asset is a labelled placeholder ("name · private"), never a
// stand-in waveform; a part block is a pattern placeholder (its text), never a waveform either (open question 9.4).
//
// Bars are the song's, from 0, as `check`'s `sections` count them; the runtime's status() counts song_bar from 1.

/** The window, in bars, a program that plays on with no end (song_bars 0) is drawn in, and its playhead wraps on. */
export const PLAYS_ON_BARS = 16;
/** The narrowest a bar is drawn (css px) before the lanes scroll sideways instead of squeezing. */
export const MIN_BAR_PX = 14;
/** Most repeats of one `every N` chip that are drawn (a long song with `every 1` would be hundreds of marks). */
export const MAX_REPEATS = 64;
/** The hint over the compact portrait fallback on a phone: the same words as the iPad's and the Android app's. */
export const ROTATE_HINT = 'Rotate for timeline';

const ANY_DECL = /^[ \t]*(sample|loop)[ \t]+([A-Za-z_][\w-]*)\b([^\n]*)/gm;
/** The licence words that mean restricted-private (crates/djlive/src/assets.rs AssetRights::from_tag). */
const PRIVATE_TAGS = new Set(['restricted-private', 'restricted', 'private']);

/**
 * The names of the program's `sample` / `loop` declarations whose rights are restricted-private: tagged so, or with no
 * `license` tag at all (a local file's default: nothing says it is open, assets.rs).
 */
export function privateAssets(text) {
  const out = new Set();
  if (typeof text !== 'string') return out;
  for (const m of text.matchAll(ANY_DECL)) {
    const tag = /\blicense[ \t]+([A-Za-z-]+)/.exec(m[3]);
    if (!tag || PRIVATE_TAGS.has(tag[1])) out.add(m[2]);
  }
  return out;
}

/** Every `sample` / `loop` name the program declares (whatever its licence). */
export function declaredAssets(text) {
  const out = new Set();
  if (typeof text !== 'string') return out;
  for (const m of text.matchAll(ANY_DECL)) out.add(m[2]);
  return out;
}

/** A lane's label: target · role · inst, the parts it has (`B · bass · sub-bass`, `row · vox_a`, `master`). */
export function laneLabel(lane) {
  if (!lane) return '';
  const parts = [lane.target, lane.role, lane.inst].filter((x) => typeof x === 'string' && x);
  if (lane.route) parts.push(`→ ${lane.route}`);
  return parts.join(' · ') || String(lane.id || '');
}

/**
 * Is a block a private asset's? Its `sample` is declared `license restricted-private` in the text; or the report says the
 * program is restricted and the sample's declaration is not in the text (it came from an import): unknown rights are drawn
 * as private, never as a sound.
 */
export function isPrivateBlock(block, priv, declared, restricted) {
  if (!block || typeof block.sample !== 'string' || !block.sample) return false;
  if (priv.has(block.sample)) return true;
  return !!restricted && !declared.has(block.sample);
}

function num(v, d = 0) {
  return typeof v === 'number' && Number.isFinite(v) ? v : d;
}

/** A block's words: the part as written, else the `let` / `def` call that made it, else the sample's name. */
export function blockLabel(block, priv) {
  if (priv) return `${block.sample} · private`;
  const t = typeof block.text === 'string' && block.text ? block.text : typeof block.let === 'string' && block.let ? block.let : '';
  if (t) return t;
  return typeof block.sample === 'string' ? block.sample : '';
}

/**
 * The view's whole model from a check report and its text. Null when the report has no timeline (a module that predates
 * it, or a text that does not check): the view then says why instead of drawing.
 *
 * { bars, playsOn, songBars, sections: [{name, start, bars, shade}], lanes: [{id, label, kind, blocks: [...], chips: [...]}] }
 *   block: {start, bars, label, kind: part|audio|private, section, line, col, title}
 *   chip:  {start, bars, label, call, at: [bar...], line, col, title}
 */
export function timelineModel(report, text) {
  const tl = report && report.timeline;
  if (!tl || !Array.isArray(tl.lanes)) return null;
  const blocksIn = Array.isArray(tl.blocks) ? tl.blocks : [];
  const chipsIn = Array.isArray(tl.chips) ? tl.chips : [];
  const songBars = Math.max(0, num(report.song_bars));
  // how far the drawing goes: the song, else the furthest thing placed, else the plays-on window
  let extent = songBars;
  for (const b of blocksIn) extent = Math.max(extent, num(b.start) + num(b.bars));
  for (const c of chipsIn) extent = Math.max(extent, num(c.start) + num(c.bars));
  const playsOn = songBars === 0;
  const bars = Math.max(1, Math.ceil(extent > 0 ? extent : PLAYS_ON_BARS));

  const priv = privateAssets(text);
  const declared = declaredAssets(text);
  const restricted = !!report.restricted;

  const sections = (Array.isArray(report.sections) ? report.sections : [])
    .filter((s) => s && typeof s.name === 'string')
    .map((s, i) => ({ name: s.name, start: num(s.start), bars: num(s.bars), shade: i % 2 }));

  const byLane = new Map();
  const lanes = [];
  for (const l of tl.lanes) {
    if (!l || typeof l.id !== 'string') continue;
    const lane = { id: l.id, label: laneLabel(l), kind: l.kind === 'audio' || l.kind === 'control' ? l.kind : 'part', blocks: [], chips: [] };
    byLane.set(l.id, lane);
    lanes.push(lane);
  }
  const laneFor = (id) => {
    if (byLane.has(id)) return byLane.get(id);
    const lane = { id, label: String(id), kind: 'part', blocks: [], chips: [] };
    byLane.set(id, lane);
    lanes.push(lane);
    return lane;
  };

  for (const b of blocksIn) {
    if (!b || typeof b.lane !== 'string') continue;
    const lane = laneFor(b.lane);
    const p = isPrivateBlock(b, priv, declared, restricted);
    const start = num(b.start);
    // a block of 0 bars plays the whole song where the song plays on: it fills the window
    const len = num(b.bars) > 0 ? num(b.bars) : Math.max(0, bars - start);
    const label = blockLabel(b, p);
    const kind = p ? 'private' : lane.kind === 'audio' || b.sample ? 'audio' : 'part';
    const where = b.line ? ` (line ${b.line})` : '';
    lane.blocks.push({
      start, bars: len, label, kind, section: typeof b.section === 'string' ? b.section : '', line: num(b.line, 0), col: num(b.col, 0),
      title: `${label}${b.section ? ` · ${b.section}` : ''} · bars ${start + 1}–${start + len}${where}`,
    });
  }
  for (const c of chipsIn) {
    if (!c || typeof c.lane !== 'string') continue;
    const lane = laneFor(c.lane);
    const start = num(c.start);
    const len = c.bars != null ? num(c.bars) : 0;
    const at = [start];
    const every = num(c.every);
    if (every > 0) {
      // repeats to the end of its section's play, else the drawing's end
      const sec = sections.find((s) => s.name === c.section && start >= s.start && start < s.start + s.bars);
      const end = sec ? sec.start + sec.bars : bars;
      for (let x = start + every; x < end && at.length < MAX_REPEATS; x += every) at.push(x);
    }
    const label = typeof c.text === 'string' ? c.text : String(c.call || '');
    lane.chips.push({
      start, bars: len, label, call: typeof c.call === 'string' ? c.call : '', at, line: num(c.line, 0), col: num(c.col, 0),
      title: `${label} · bar ${Math.floor(start) + 1}${every > 0 ? `, every ${every}` : ''}${c.line ? ` (line ${c.line})` : ''}`,
    });
  }
  for (const lane of lanes) lane.blocks.sort((a, b) => a.start - b.start);
  return { bars, playsOn, songBars, sections, lanes };
}

/**
 * Where the playhead is, in song bars from 0 (fractional), from the runtime's status() and marks(); null when nothing plays.
 * The whole bar is status's song_bar (from 1; `bar`, from 0, for a program with no song), the fraction marks's `bar` (bars
 * since the run started, fractional: status's beat_in_bar is not filled by every source). A song that ends is held to its
 * length; one that plays on wraps on the drawing's window.
 */
export function playheadBar(status, model, marks) {
  const st = status || {};
  if (!st.running || !model) return null;
  const mb = marks && typeof marks.bar === 'number' && Number.isFinite(marks.bar) ? marks.bar : null;
  const frac = mb != null ? mb - Math.floor(mb) : 0;
  let pos;
  if (typeof st.song_bar === 'number') pos = st.song_bar - 1 + frac;
  else if (typeof st.bar === 'number') pos = st.bar + frac;
  else if (mb != null) pos = mb;
  else return null;
  if (!Number.isFinite(pos) || pos < 0) return 0;
  if (model.playsOn) return pos % model.bars;
  return Math.min(pos, model.bars);
}

/** Which section (index into model.sections) the playhead is in, or -1. */
export function sectionAt(model, bar) {
  if (!model || bar == null) return -1;
  return model.sections.findIndex((s) => bar >= s.start && bar < s.start + s.bars);
}

/** css px per bar: the lanes fill the width they have, down to MIN_BAR_PX a bar, past which they scroll sideways. */
export function barPx(bars, width) {
  const w = Math.max(0, num(width));
  return Math.max(MIN_BAR_PX, bars > 0 ? w / bars : w);
}

/**
 * The scroll that keeps the playhead in view while it plays: unchanged while it is inside the middle of the view, else the
 * view moves so the playhead sits a quarter of the way in. All in css px.
 */
export function followScroll(x, scroll, view, content) {
  if (x == null || view <= 0) return scroll;
  const max = Math.max(0, content - view);
  if (x >= scroll + view * 0.1 && x <= scroll + view * 0.85) return scroll;
  return Math.max(0, Math.min(max, x - view * 0.25));
}

/**
 * How the Timeline is laid out on this screen. Desktop (a fine pointer, or a wide screen): 'full', as it always was. A phone
 * (coarse pointer and a narrow side under 600 css px) in landscape: 'full'; in portrait: 'compact' (a compact fallback with
 * the "Rotate for timeline" hint over it).
 */
export function timelineLayout({ width, height, coarse }) {
  const w = num(width), hgt = num(height);
  const phone = !!coarse && Math.min(w, hgt) < 600;
  if (!phone) return 'full';
  return hgt > w ? 'compact' : 'full';
}

/**
 * Whether to try screen.orientation.lock('landscape'): only for a phone, and only where browsers allow it at all (an
 * installed PWA, or fullscreen). A refusal is caught by the caller; nothing else is tried.
 */
export function shouldLockLandscape({ phone, standalone, fullscreen, canLock }) {
  return !!(phone && canLock && (standalone || fullscreen));
}
