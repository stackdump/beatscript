// The Timeline view's geometry, with no DOM (timeline.js draws; this file is unit-tested in site/test/unit.mjs).
//
// The Timeline is READ-ONLY (docs/TIMELINE.md §8.8, Matt 2026-12-03: the editor / DAW view is the desktop's; the web and the
// phone show the program). WHAT it draws is the engine's, not this file's: `beatscript_timeline_view(text)` (djlive::view,
// docs/BEATSCRIPT.md "The timeline view") gives the section plays, the lanes with their labels, every block with its length and
// whether its sound is private, every bar a chip fires on, how many bars to draw (`extent`), how long the song is (`song_bars`,
// null when it plays on) and its seconds. The ruler's step, the section under a bar, where the playhead is drawn (a song held to
// its length, a program that plays on round its drawing), the bar a tap lands on and the second it starts at are the engine's
// too (`beatscript_ruler_step`, BeatscriptTimeline). Nothing here reads the program's text. This file only turns that view into
// rows for the DOM, and keeps what is the page's own: how wide a bar is, the song position the runtime's status gives (as the
// header has it), following it, a still tap, what the page says about a tap, and the phone's layout. A private sample's block is
// a labelled placeholder ("name · private"), never a stand-in waveform; a part block is a pattern placeholder (its text), never
// a waveform either (open question 9.4).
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
/** A screen shorter than this (css px) on its side draws the lanes thin (a phone on its side: the header takes the rest). */
export const SHORT_PX = 500;
/** How long the bar and section a tap went to stay on screen (ms): long enough to see a mis-tap and tap again. */
export const SEEK_SHOW_MS = 1800;

function num(v, d = 0) {
  return typeof v === 'number' && Number.isFinite(v) ? v : d;
}

/**
 * A place in bars from 0 as people read it: `bar 9`, or `bar 9 beat 3` within a bar, the beat counted in the engine's beats a
 * bar (`beatsPerBar`: djweb beatscript_beats_per_bar, djlive::runtime::BEATS_PER_BAR). Without the engine's number it names the
 * bar only: the page keeps no count of its own.
 */
function beatWords(at, beatsPerBar) {
  const bar = Math.floor(at);
  const per = typeof beatsPerBar === 'number' && Number.isFinite(beatsPerBar) && beatsPerBar > 0 ? beatsPerBar : null;
  const beat = per ? Math.floor((at - bar) * per + 1e-9) : 0;
  return `bar ${human(bar)}${beat > 0 ? ` beat ${beat + 1}` : ''}`;
}

/** A bar from 0 as people read it (from 1); a bar that is not whole keeps its fraction's first place. */
const human = (bar) => {
  const b = num(bar) + 1;
  return Number.isInteger(b) ? String(b) : String(Math.floor(b * 10) / 10);
};

/**
 * The view's rows for the DOM, from the engine's view (`beatscript.timeline-view/1`, parsed). Null for anything that is not one.
 *
 * { bars, playsOn, songBars, seconds, cid, sections: [{name, start, bars, shade}], lanes: [{id, label, kind, blocks: [...], chips: [...]}] }
 *   block: {start, bars, label, kind: part|audio|private, section, title}
 *   chip:  {label, call, at: [bar...], bars, title}
 * Each block and chip goes to its lane's row (the view lists them lane by lane); a lane the view does not list is drawn under its
 * id, not dropped. `bars` is the view's `extent` (at least 1): how far the drawing goes; `songBars` its `song_bars`, the song's
 * length (null when it plays on), and `seconds` its `seconds` (null when it plays on or has no tempo). `beatsPerBar` is the
 * engine's (the facade's beatsPerBar), what a chip's title counts the beat within a bar in; without it the title names the bar.
 */
export function drawing(view, { beatsPerBar = null } = {}) {
  if (!view || typeof view !== 'object' || !Array.isArray(view.lanes)) return null;
  const songBars = typeof view.song_bars === 'number' && Number.isFinite(view.song_bars) && view.song_bars > 0 ? view.song_bars : null;
  const bars = Math.max(1, num(view.extent, songBars || 0));
  const seconds = typeof view.seconds === 'number' && Number.isFinite(view.seconds) && view.seconds >= 0 ? view.seconds : null;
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
    // a chip that fires within a bar (`every 1/2`) is at a fraction of one: its bar and the beat it lands on
    const sub = at.some((x) => !Number.isInteger(x));
    laneFor(c.lane).chips.push({
      label, call: typeof c.call === 'string' ? c.call : '', at, bars: num(c.bars, 0), sub,
      title: `${label} · ${beatWords(at[0], beatsPerBar)}${more}`,
    });
  }
  return { bars, playsOn: view.plays_on === true, songBars, seconds, cid: typeof view.cid === 'string' ? view.cid : '', sections, lanes };
}

/**
 * Where the song is, in bars from 0 (fractional), as the runtime's status() and marks() say; null when nothing plays. The whole
 * bar is status's song_bar (from 1; `bar`, from 0, for a program with no song), the fraction marks's `bar` (bars since the run
 * started, fractional: status's beat_in_bar is not filled by every source). Where the playhead is drawn for it (a song held to
 * its length, a program that plays on round its drawing) is the engine's: BeatscriptTimeline.playhead.
 */
export function songPosition(status, marks) {
  const st = status || {};
  if (!st.running) return null;
  const mb = marks && typeof marks.bar === 'number' && Number.isFinite(marks.bar) ? marks.bar : null;
  const frac = mb != null ? mb - Math.floor(mb) : 0;
  let pos;
  if (typeof st.song_bar === 'number') pos = st.song_bar - 1 + frac;
  else if (typeof st.bar === 'number') pos = st.bar + frac;
  else if (mb != null) pos = mb;
  else return null;
  return Number.isFinite(pos) && pos > 0 ? pos : 0;
}

/** The words for a bar (from 0) and the section it is in, as people read them: `bar 13 · build`. */
export function whereLabel(bar, section) {
  const b = Math.floor(num(bar)) + 1;
  return `bar ${b}${typeof section === 'string' && section ? ` · ${section}` : ''}`;
}

/** The note over the lanes past the end of a render that holds only `bars` of `songBars` bars (null when it holds them all). */
export function renderCutNote(bars, songBars) {
  const b = Math.floor(num(bars));
  return b > 0 && num(songBars) > b ? `The render covers bars 1–${b}: the shaded bars after it are not in it.` : null;
}

/**
 * What the page says when a still tap lands on the lanes and cannot seek, or null when it can (or there is nothing to say).
 * {text, action: 'render' | 'play' | null}: an action is a button beside the words. `s`: {pref (the source chosen: auto,
 * engine, stream, render), canRender (this program can be rendered here), rendering (a render of it is on its way), playing
 * (something sounds), render (a render plays), same (what plays is the drawn program), bar (the tapped bar, from 0),
 * renderedBars (the bars a render that plays holds)}.
 */
export function seekHint(s) {
  const o = s || {};
  if (o.render && o.same && num(o.renderedBars) > 0 && num(o.bar) >= num(o.renderedBars)) {
    return { text: `The render stops at bar ${Math.floor(num(o.renderedBars))}: tap a bar before it.`, action: null };
  }
  if (o.render && o.same) return null;
  if (o.canRender === false) return { text: 'Seeking a bar needs the Render source, which can’t play this program here.', action: null };
  if (o.rendering) return { text: 'The render is on its way: a tap seeks once it plays.', action: null };
  if (o.render) return { text: 'What plays is another program: play this one to seek in it.', action: 'play' };
  if (o.pref !== 'render') return { text: 'Seeking a bar needs the Render source.', action: 'render' };
  if (o.playing) return { text: 'This is not playing from its render: play it again to seek.', action: 'play' };
  return { text: 'Press Play: a tap then seeks the render.', action: 'play' };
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
 * (coarse pointer and a narrow side under 600 css px) in portrait: 'compact' (a compact fallback with the "Rotate for
 * timeline" hint over it). A screen on its side shorter than SHORT_PX (a phone in landscape, a squat window): 'short', the
 * full labels over thin lanes, so more of them fit under the header.
 */
export function timelineLayout({ width, height, coarse }) {
  const w = num(width), hgt = num(height);
  const phone = !!coarse && Math.min(w, hgt) < 600;
  if (phone && hgt > w) return 'compact';
  return w >= hgt && hgt > 0 && hgt < SHORT_PX ? 'short' : 'full';
}

/**
 * Whether to try screen.orientation.lock('landscape'): only for a phone, and only where browsers allow it at all (an
 * installed PWA, or fullscreen). A refusal is caught by the caller; nothing else is tried.
 */
export function shouldLockLandscape({ phone, standalone, fullscreen, canLock }) {
  return !!(phone && canLock && (standalone || fullscreen));
}
