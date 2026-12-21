// The Timeline view's geometry, with no DOM (timeline.js draws; this file is unit-tested in site/test/unit.mjs).
//
// The Timeline is READ-ONLY (docs/TIMELINE.md §8.8, Matt 2026-12-03: the editor / DAW view is the desktop's; the web and the
// phone show the program). WHAT it draws is the engine's, not this file's: `beatscript_timeline_view(text)` (djlive::view,
// docs/BEATSCRIPT.md "The timeline view") gives the section plays, the lanes with their labels, every block with its length and
// whether its sound is private, every bar a chip fires on, and how many bars to draw (`song_bars`, the plays-on window
// included). The ruler's step and the bar a tap lands on are the engine's too (`beatscript_ruler_step`, `beatscript_snap_bar`).
// Nothing here reads the program's text. This file only turns that view into rows for the DOM, and keeps what is the page's
// own: how wide a bar is, where the playhead is (from the runtime's status, as the header has it), following it, a still tap,
// and the phone's layout. A private sample's block is a labelled placeholder ("name · private"), never a stand-in waveform; a
// part block is a pattern placeholder (its text), never a waveform either (open question 9.4).
//
// Bars are the song's, from 0, as the view counts them; the runtime's status() counts song_bar from 1; people read bars from 1.

/** The narrowest a bar is drawn (css px) before the lanes scroll sideways instead of squeezing. */
export const MIN_BAR_PX = 14;
/** The hint over the compact portrait fallback on a phone: the same words as the iPad's and the Android app's. */
export const ROTATE_HINT = 'Rotate for timeline';
/** A tap that moves further than this (css px) is a scroll, not a tap. */
export const TAP_SLOP_PX = 8;
/** A press held longer than this is not a tap. */
export const TAP_MS = 600;

function num(v, d = 0) {
  return typeof v === 'number' && Number.isFinite(v) ? v : d;
}

/** A bar from 0 as people read it (from 1); a bar that is not whole keeps its fraction's first place. */
const human = (bar) => {
  const b = num(bar) + 1;
  return Number.isInteger(b) ? String(b) : String(Math.floor(b * 10) / 10);
};

/**
 * The view's rows for the DOM, from the engine's view (`beatscript.timeline-view/1`, parsed). Null for anything that is not one.
 *
 * { bars, playsOn, songBars, cid, sections: [{name, start, bars, shade}], lanes: [{id, label, kind, blocks: [...], chips: [...]}] }
 *   block: {start, bars, label, kind: part|audio|private, section, title}
 *   chip:  {label, call, at: [bar...], bars, title}
 * Each block and chip goes to its lane's row (the view lists them lane by lane); a lane the view does not list is drawn under its
 * id, not dropped. `bars` is the view's song_bars (at least 1): how far the drawing goes.
 */
export function drawing(view) {
  if (!view || typeof view !== 'object' || !Array.isArray(view.lanes)) return null;
  const songBars = Math.max(0, num(view.song_bars));
  const bars = Math.max(1, songBars);
  const sections = (Array.isArray(view.sections) ? view.sections : [])
    .filter((s) => s && typeof s.name === 'string')
    .map((s, i) => ({ name: s.name, start: num(s.start), bars: num(s.bars), shade: i % 2 }));
  const byLane = new Map();
  const lanes = [];
  const add = (id, label, kind) => {
    const lane = { id, label, kind: kind === 'audio' || kind === 'control' ? kind : 'part', blocks: [], chips: [] };
    byLane.set(id, lane);
    lanes.push(lane);
    return lane;
  };
  for (const l of view.lanes) if (l && typeof l.id === 'string' && !byLane.has(l.id)) add(l.id, typeof l.label === 'string' && l.label ? l.label : l.id, l.kind);
  const laneFor = (id) => byLane.get(id) || add(id, id, 'part');
  for (const b of Array.isArray(view.blocks) ? view.blocks : []) {
    if (!b || typeof b.lane !== 'string') continue;
    const lane = laneFor(b.lane);
    const start = num(b.start);
    const len = num(b.bars);
    const label = typeof b.label === 'string' ? b.label : '';
    const section = typeof b.section === 'string' ? b.section : '';
    lane.blocks.push({
      start, bars: len, label, section,
      kind: b.private === true ? 'private' : lane.kind === 'audio' ? 'audio' : 'part',
      title: `${label}${section ? ` · ${section}` : ''} · bars ${human(start)}–${human(start + Math.max(1, len) - 1)}`,
    });
  }
  for (const c of Array.isArray(view.chips) ? view.chips : []) {
    if (!c || typeof c.lane !== 'string') continue;
    const at = (Array.isArray(c.at) ? c.at : []).filter((x) => typeof x === 'number' && Number.isFinite(x));
    if (!at.length) continue;
    const label = typeof c.label === 'string' ? c.label : String(c.call || '');
    const more = at.length > 1 ? ` and ${at.length - 1} more` : '';
    laneFor(c.lane).chips.push({
      label, call: typeof c.call === 'string' ? c.call : '', at, bars: num(c.bars, 0),
      title: `${label} · bar ${human(Math.floor(at[0]))}${more}`,
    });
  }
  return { bars, playsOn: view.plays_on === true, songBars, cid: typeof view.cid === 'string' ? view.cid : '', sections, lanes };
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

/** Which drawn section band (index into model.sections) the bar is under, or -1. */
export function sectionAt(model, bar) {
  if (!model || bar == null) return -1;
  return model.sections.findIndex((s) => bar >= s.start && bar < s.start + s.bars);
}

/** css px per bar: the lanes fill the width they have, down to MIN_BAR_PX a bar, past which they scroll sideways. */
export function barPx(bars, width) {
  const w = Math.max(0, num(width));
  return Math.max(MIN_BAR_PX, bars > 0 ? w / bars : w);
}

/** The ruler's labelled bars (from 0) at `step` bars apart, over a drawing of `bars` bars: [0, step, 2 step, ... <= bars]. */
export function rulerBars(bars, step) {
  const s = Math.max(1, Math.floor(num(step, 1)));
  const out = [];
  for (let b = 0; b <= bars; b += s) out.push(b);
  return out;
}

/** The bar (from 0, fractional; the engine snaps it) under `x` css px into the lanes, at `px` css px a bar; null off the lanes. */
export function barAtX(x, px) {
  if (!(num(px) > 0) || !Number.isFinite(x) || x < 0) return null;
  return x / px;
}

/** A press and its release make a tap: it stayed still (a drag or a scroll of the lanes is not one) and was short. */
export function isTap({ dx = 0, dy = 0, ms = 0, scrolled = 0 } = {}) {
  return Math.hypot(num(dx), num(dy)) <= TAP_SLOP_PX && num(scrolled) <= 1 && num(ms) <= TAP_MS;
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
