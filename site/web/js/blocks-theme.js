// The Blocks view's looks (themes) and the landing effect, with no DOM (blocks.js draws; this file is unit-tested in
// site/test/unit.mjs). A theme is a layer over the workspace's display list (docs/blocks.md): it changes how the ops are
// painted and what happens when a piece lands, never the layout, the snapping or the text, so the CID is the same in
// every theme.
//
//   classic  the look Blocks shipped with; no effects
//   a        toy bricks: thick bevelled pieces with depth, a hard bounce and a wooden click
//   b        retro arcade: dark stage, neon edges, a pixel font, a CRT, particles and a bar/section HUD
//   c        modern game UI: soft, springy, a lift under the finger, a combo as the playhead moves
//
// The landing effect is the core of a, b and c: a piece that lands (dropped, snapped, inserted, or placed or changed by an
// eval) drops a little, squashes against the stage and settles, and blinks, the way a falling block lands in a matching
// game; a piece the playhead reaches does the same, gentler. Only transforms and opacity: one canvas transform per landing
// piece, no per-frame allocation beyond a handful of small objects, and a cap on particles, so it holds its frame rate on a
// phone. prefers-reduced-motion drops the movement and keeps a brief fade.

export const THEME_IDS = ['a', 'b', 'c', 'classic'];
/** The look a viewer who has not chosen one gets (a taste call: Matt picks). */
export const DEFAULT_THEME = 'a';

export const THEMES = {
  classic: {
    id: 'classic', name: 'Classic', blurb: 'The original flat pieces. No effects.', swatch: ['#4c97ff', '#59c059', '#ffab19'],
    land: null, play: null,
  },
  a: {
    id: 'a', name: 'Toy bricks', blurb: 'Thick bevelled bricks that drop, squash and click into place.', swatch: ['#ff5a4d', '#ffd23f', '#3b82f6'],
    // dur: seconds a landing lasts; fall: world units a piece drops from; fallT: seconds of the fall; squash: peak squash;
    // freq/damp: the settle's oscillation (cycles over dur) and decay; flash: peak white overlay; blinks: how many
    land: { dur: 0.6, fall: 10, fallT: 0.09, squash: 0.2, freq: 2.2, damp: 4.2, flash: 0.6, blinks: 2, ring: 0, sparks: 0 },
    play: { dur: 0.4, fall: 0, fallT: 0, squash: 0.07, freq: 2, damp: 5, flash: 0.28, blinks: 1, ring: 0, sparks: 0 },
    sound: { land: [{ t: 'sine', f0: 260, f1: 120, d: 0.09, g: 0.22 }, { t: 'noise', d: 0.02, g: 0.12, hp: 1800 }], play: [{ t: 'sine', f0: 520, f1: 440, d: 0.04, g: 0.05 }] },
  },
  b: {
    id: 'b', name: 'Retro arcade', blurb: 'Neon on a dark CRT, pixel letters, sparks when a section starts.', swatch: ['#00f0ff', '#ff2bd6', '#c6ff00'],
    land: { dur: 0.5, fall: 8, fallT: 0.07, squash: 0.16, freq: 2.6, damp: 4.5, flash: 0.75, blinks: 3, ring: 0, sparks: 7 },
    play: { dur: 0.32, fall: 0, fallT: 0, squash: 0.05, freq: 2, damp: 5, flash: 0.35, blinks: 2, ring: 0, sparks: 0 },
    sound: { land: [{ t: 'square', f0: 660, f1: 330, d: 0.07, g: 0.1 }, { t: 'square', f0: 990, f1: 990, d: 0.05, g: 0.06, at: 0.06 }], play: [{ t: 'square', f0: 880, f1: 880, d: 0.025, g: 0.035 }] },
  },
  c: {
    id: 'c', name: 'Modern', blurb: 'Soft and springy: a lift under your finger, a combo as the song moves.', swatch: ['#7c9cff', '#5eead4', '#fda4af'],
    land: { dur: 0.55, fall: 5, fallT: 0.1, squash: 0.11, freq: 2.8, damp: 5.5, flash: 0.4, blinks: 1, ring: 1, sparks: 0 },
    play: { dur: 0.4, fall: 0, fallT: 0, squash: 0.04, freq: 2.2, damp: 5, flash: 0.2, blinks: 1, ring: 0, sparks: 0 },
    sound: { land: [{ t: 'sine', f0: 440, f1: 300, d: 0.12, g: 0.16 }], play: [{ t: 'sine', f0: 700, f1: 700, d: 0.05, g: 0.03 }] },
  },
};

/** The theme id for a stored value or the page's ?blocks-theme= (the URL wins, for one load); anything unknown: the default. */
export function themeOf(stored, search = '') {
  const m = /(?:^|[?&])blocks-theme=([a-z]+)(?:&|$)/.exec(search || '');
  if (m && THEMES[m[1]]) return m[1];
  return THEMES[stored] ? stored : DEFAULT_THEME;
}

/** What a stored sound preference means: off unless it was switched on. */
export function soundOn(stored) {
  return stored === '1';
}

// ---- the landing ------------------------------------------------------------------------------------------------------

/** Longest and cap: the most pieces that land at once (a loaded program lands none: see landed()). */
export const MAX_LANDINGS = 24;

/**
 * The effect `age` seconds into a landing of this kind (`p`: a theme's land or play row). {sx, sy, dy, flash} about the
 * piece's bottom centre: the fall (dy < 0, world units, ends 0), then a squash that rings out as a damped cosine, and a
 * flash that blinks `blinks` times. Past `dur`: null. `amp` scales the whole (a nested or small piece, a gentler playhead
 * landing). Reduced motion: no movement at all, one fade of the flash.
 */
export function landFx(p, age, { amp = 1, reduced = false } = {}) {
  if (!p || !(age >= 0) || age >= p.dur) return null;
  if (reduced) return { sx: 1, sy: 1, dy: 0, flash: p.flash * 0.7 * amp * (1 - age / p.dur) };
  let dy = 0;
  let a = 0;
  if (age < p.fallT) {
    const u = age / p.fallT;
    dy = -p.fall * amp * (1 - u * u); // ease-in: a falling thing speeds up
  } else {
    const t = (age - p.fallT) / (p.dur - p.fallT);
    a = p.squash * amp * Math.exp(-p.damp * t) * Math.cos(2 * Math.PI * p.freq * t);
  }
  const fl = p.blinks > 0 ? Math.max(0, Math.sin((2 * Math.PI * p.blinks * age) / (p.dur * 0.75))) * (age < p.dur * 0.75 ? 1 : 0) : 0;
  return { sx: 1 + a * 0.55, sy: 1 - a, dy, flash: p.flash * amp * fl };
}

/** A critically damped-ish spring step (hover lift, drag tilt): the new {x, v} moving `x` to `target`. */
export function spring(x, v, target, dt, { k = 220, c = 22 } = {}) {
  dt = Math.min(dt, 0.05);
  const a = k * (target - x) - c * v;
  v += a * dt;
  return { x: x + v * dt, v };
}

const sigOf = (p) => `${p.kind}|${p.label}|${Math.round(p.rect.w)}x${Math.round(p.rect.h)}`;
const near = (a, b) => Math.abs(a.rect.x - b.rect.x) < 1.5 && Math.abs(a.rect.y - b.rect.y) < 1.5;
const holds = (o, i) => o.rect.x <= i.rect.x + 0.5 && o.rect.y <= i.rect.y + 0.5 && o.rect.x + o.rect.w >= i.rect.x + i.rect.w - 0.5 && o.rect.y + o.rect.h >= i.rect.y + i.rect.h - 0.5 && o !== i;

/**
 * The pieces that landed between two layouts (arrays of the display list's PieceBox: piece_id, rect, kind, label).
 *   - a piece with no counterpart before (same kind, label and size) is new: a piece dropped from the palette, a line an
 *     eval added; of nested new pieces only the outermost lands (the stack drops as one)
 *   - a piece whose kind and place are as before but whose label or size changed was edited (a field's value); of nested
 *     ones only the innermost lands (the field, not the line around it)
 *   - `grabbed` ({kind, label, w, h} of the piece the press picked up, and `at`, the world point it was let go) names a
 *     moved piece, which matches its old self by sig and so is not new; the nearest such piece to `at` lands
 * A first layout (`prev` empty) or a different program (six or more pieces with no counterpart, over 60% of them)
 * lands nothing. Returns [{id, rect, kind: 'new'|'edit'|'moved'}], at most MAX_LANDINGS.
 */
export function landed(prev, next, { grabbed = null, at = null } = {}) {
  if (!Array.isArray(prev) || !prev.length || !Array.isArray(next) || !next.length) return [];
  const free = prev.filter((p) => p.piece_id > 0).map((p) => ({ p, sig: sigOf(p), used: false }));
  const unmatched = [];
  const matched = [];
  for (const n of next) {
    if (!(n.piece_id > 0)) continue;
    const s = sigOf(n);
    const q = free.find((f) => !f.used && f.sig === s && near(f.p, n));
    if (q) { q.used = true; matched.push(n); } else unmatched.push(n);
  }
  // what is left matches by signature alone (a piece the insert pushed down), the nearest pair first within each signature, so
  // a new piece with a common value ("0.1") cannot take a shifted piece's place in line
  const shifted = [];
  const fresh = [];
  const bySig = new Map();
  for (const f of free) if (!f.used) { const a = bySig.get(f.sig); if (a) a.push(f); else bySig.set(f.sig, [f]); }
  const groups = new Map();
  for (const n of unmatched) { const k = sigOf(n); const a = groups.get(k); if (a) a.push(n); else groups.set(k, [n]); }
  for (const [k, ns] of groups) {
    const cands = bySig.get(k) || [];
    const pairs = [];
    for (const n of ns) for (const f of cands) pairs.push({ n, f, d: Math.abs(n.rect.x - f.p.rect.x) + Math.abs(n.rect.y - f.p.rect.y) });
    pairs.sort((u, v) => u.d - v.d);
    const done = new Set();
    for (const { n, f } of pairs) {
      if (f.used || done.has(n)) continue;
      f.used = true; done.add(n); shifted.push(n);
    }
    for (const n of ns) if (!done.has(n)) fresh.push(n);
  }
  const rest = free.filter((f) => !f.used).map((f) => f.p);
  const news = [];
  const edits = [];
  for (const n of fresh) {
    const e = rest.find((p) => p.kind === n.kind && near(p, n));
    (e ? edits : news).push(n);
  }
  const out = [];
  for (const n of news) if (!news.some((o) => holds(o, n))) out.push({ id: n.piece_id, rect: n.rect, kind: 'new' });
  for (const n of edits) if (!edits.some((i) => holds(n, i)) && !news.some((o) => holds(n, o))) out.push({ id: n.piece_id, rect: n.rect, kind: 'edit' });
  if (grabbed && at) {
    const gs = `${grabbed.kind}|${grabbed.label}|${Math.round(grabbed.w)}x${Math.round(grabbed.h)}`;
    let best = null;
    let bd = Infinity;
    for (const n of [...shifted, ...matched]) {
      if (sigOf(n) !== gs) continue;
      const d = Math.hypot(n.rect.x + n.rect.w / 2 - at.x, n.rect.y + n.rect.h / 2 - at.y);
      if (d < bd) { bd = d; best = n; }
    }
    if (best && !out.some((o) => o.id === best.piece_id) && !out.some((o) => holds(o, best))) out.push({ id: best.piece_id, rect: best.rect, kind: 'moved' });
  }
  // a different program, not an edit: most of what is there is new
  if (fresh.length >= 6 && fresh.length > next.length * 0.6) return [];
  return out.slice(0, MAX_LANDINGS);
}

/** The piece boxes sorted the way a press finds one: the innermost (smallest) containing the world point, never chrome (id 0). */
export function pieceAt(pieces, x, y) {
  let best = null;
  for (const p of pieces || []) {
    if (!(p.piece_id > 0)) continue;
    const r = p.rect;
    if (x < r.x || y < r.y || x > r.x + r.w || y > r.y + r.h) continue;
    if (!best || r.w * r.h < best.rect.w * best.rect.h) best = p;
  }
  return best;
}

// ---- colour -----------------------------------------------------------------------------------------------------------

/** '#rgb' | '#rrggbb' | '#rrggbbaa' -> [r, g, b, a(0..1)], or null. */
export function rgba(s) {
  if (typeof s !== 'string') return null;
  let m = /^#([0-9a-f]{3})$/i.exec(s);
  if (m) { const h = m[1]; return [parseInt(h[0] + h[0], 16), parseInt(h[1] + h[1], 16), parseInt(h[2] + h[2], 16), 1]; }
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(s);
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255, m[2] ? parseInt(m[2], 16) / 255 : 1];
}

const css = (c) => `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${+c[3].toFixed(3)})`;

/** `a` mixed toward `b` by t (both colour strings): a CSS colour. Unparseable `a`: returned as it was. */
export function mix(a, b, t) {
  const x = rgba(a);
  const y = rgba(b);
  if (!x || !y) return a;
  return css([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t, x[3] + (y[3] - x[3]) * t]);
}

/** Relative lightness 0..1 of a colour string (1 for what it cannot read). */
export function lightness(s) {
  const c = rgba(s);
  return c ? (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255 : 1;
}

/** A neon edge for a fill: its hue pushed to full brightness and lifted a little toward white (white and grey stay white-ish). */
export function neon(s) {
  const c = rgba(s);
  if (!c) return '#ffffff';
  const mx = Math.max(c[0], c[1], c[2]);
  const mn = Math.min(c[0], c[1], c[2]);
  if (mx - mn < 24) return '#f2f5ff';
  const k = 255 / mx;
  const f = (v) => Math.round(v * k + (255 - v * k) * 0.18);
  return `rgb(${f(c[0])},${f(c[1])},${f(c[2])})`;
}

// ---- the arcade's pixel letters (5 x 7, drawn in this repo: no font file, nothing to license) -------------------------------

const G = {
  A: [14, 17, 17, 31, 17, 17, 17], B: [30, 17, 17, 30, 17, 17, 30], C: [14, 17, 16, 16, 16, 17, 14], D: [30, 17, 17, 17, 17, 17, 30],
  E: [31, 16, 16, 30, 16, 16, 31], F: [31, 16, 16, 30, 16, 16, 16], G: [14, 17, 16, 23, 17, 17, 15], H: [17, 17, 17, 31, 17, 17, 17],
  I: [14, 4, 4, 4, 4, 4, 14], J: [7, 2, 2, 2, 2, 18, 12], K: [17, 18, 20, 24, 20, 18, 17], L: [16, 16, 16, 16, 16, 16, 31],
  M: [17, 27, 21, 21, 17, 17, 17], N: [17, 25, 21, 19, 17, 17, 17], O: [14, 17, 17, 17, 17, 17, 14], P: [30, 17, 17, 30, 16, 16, 16],
  Q: [14, 17, 17, 17, 21, 18, 13], R: [30, 17, 17, 30, 20, 18, 17], S: [15, 16, 16, 14, 1, 1, 30], T: [31, 4, 4, 4, 4, 4, 4],
  U: [17, 17, 17, 17, 17, 17, 14], V: [17, 17, 17, 17, 17, 10, 4], W: [17, 17, 17, 21, 21, 27, 17], X: [17, 17, 10, 4, 10, 17, 17],
  Y: [17, 17, 10, 4, 4, 4, 4], Z: [31, 1, 2, 4, 8, 16, 31],
  0: [14, 17, 19, 21, 25, 17, 14], 1: [4, 12, 4, 4, 4, 4, 14], 2: [14, 17, 1, 2, 4, 8, 31], 3: [31, 2, 4, 2, 1, 17, 14],
  4: [2, 6, 10, 18, 31, 2, 2], 5: [31, 16, 30, 1, 1, 17, 14], 6: [6, 8, 16, 30, 17, 17, 14], 7: [31, 1, 2, 4, 8, 8, 8],
  8: [14, 17, 17, 14, 17, 17, 14], 9: [14, 17, 17, 15, 1, 2, 12],
  ' ': [0, 0, 0, 0, 0, 0, 0], '.': [0, 0, 0, 0, 0, 12, 12], ',': [0, 0, 0, 0, 12, 4, 8], ':': [0, 12, 12, 0, 12, 12, 0],
  ';': [0, 12, 12, 0, 12, 4, 8], '-': [0, 0, 0, 31, 0, 0, 0], _: [0, 0, 0, 0, 0, 0, 31], '+': [0, 4, 4, 31, 4, 4, 0],
  '=': [0, 0, 31, 0, 31, 0, 0], $: [4, 15, 20, 14, 5, 30, 4], '(': [2, 4, 8, 8, 8, 4, 2], ')': [8, 4, 2, 2, 2, 4, 8],
  '/': [1, 1, 2, 4, 8, 16, 16], '\\': [16, 16, 8, 4, 2, 1, 1], '*': [0, 4, 21, 14, 21, 4, 0], '#': [10, 10, 31, 10, 31, 10, 10],
  '!': [4, 4, 4, 4, 4, 0, 4], '?': [14, 17, 1, 2, 4, 0, 4], "'": [4, 4, 8, 0, 0, 0, 0], '"': [10, 10, 10, 0, 0, 0, 0],
  '%': [24, 25, 2, 4, 8, 19, 3], '<': [2, 4, 8, 16, 8, 4, 2], '>': [8, 4, 2, 1, 2, 4, 8], '|': [4, 4, 4, 4, 4, 4, 4],
  '[': [14, 8, 8, 8, 8, 8, 14], ']': [14, 2, 2, 2, 2, 2, 14], '@': [14, 17, 23, 21, 23, 16, 14], '~': [0, 0, 8, 21, 2, 0, 0],
  '^': [4, 10, 17, 0, 0, 0, 0], '&': [12, 18, 20, 8, 21, 18, 13], '{': [2, 4, 4, 8, 4, 4, 2], '}': [8, 4, 4, 2, 4, 4, 8],
};

/** Whether every character of `text` has a pixel glyph (letters are drawn as capitals). */
export function pixelable(text) {
  if (typeof text !== 'string' || !text) return false;
  for (const ch of text) if (!G[ch.toUpperCase()] && !G[ch]) return false;
  return true;
}

/** The smallest height in device pixels a pixel-font label may be drawn at; below it, the normal font (legible beats themed). */
export const PIXEL_MIN_PX = 9;

/**
 * Whether a label of `size` world units, on a stage scaled `scale` device px per unit, gets the pixel font: its capitals would
 * be at least PIXEL_MIN_PX tall and it is written in glyphs the table has. Else the page's own font is used (on a phone at
 * the default zoom the small field text is below it and stays readable).
 */
export function usePixel(text, size, scale) {
  return pixelable(text) && size * 0.72 * scale >= PIXEL_MIN_PX;
}

/**
 * The pixel rects {x, y, w, h} of `text` fitted into `width` (the width the normal font would take: the layout's own
 * advance, so nothing moves), its baseline at `y`, left edge at `x`. One square per lit pixel, side `px`.
 */
export function pixelRects(text, x, y, width, size) {
  const chars = [...text];
  const adv = width / chars.length;
  const px = Math.min(adv / 6, (size * 0.74) / 7);
  const gw = px * 5;
  const out = [];
  chars.forEach((ch, i) => {
    const g = G[ch.toUpperCase()] || G[ch];
    const ox = x + i * adv + (adv - gw) / 2;
    for (let r = 0; r < 7; r++) for (let c = 0; c < 5; c++) if (g[r] & (16 >> c)) out.push({ x: ox + c * px, y: y - (7 - r) * px, w: px, h: px });
  });
  return out;
}

// ---- cheap effects ----------------------------------------------------------------------------------------------------

/** Particle caps: a phone holds its frame rate because there are never more than this many squares in flight. */
export const MAX_PARTICLES = 48;
export const MAX_PARTICLES_PHONE = 24;

/** Add up to `n` sparks from the rect's top edge to `list` (a plain array of {x, y, vx, vy, t0, life, color}), within the cap. */
export function sparks(list, rect, n, color, t0, cap = MAX_PARTICLES, rand = Math.random) {
  for (let i = 0; i < n && list.length < cap; i++) {
    list.push({ x: rect.x + rand() * rect.w, y: rect.y, vx: (rand() - 0.5) * 90, vy: -50 - rand() * 90, t0, life: 0.45 + rand() * 0.3, color });
  }
  return list;
}

/** The sparks still alive at `now`, each with its place: [{x, y, a}] (gravity 380 units/s^2); `list` is trimmed in place. */
export function sparkNow(list, now) {
  let w = 0;
  const out = [];
  for (let i = 0; i < list.length; i++) {
    const p = list[i];
    const t = now - p.t0;
    if (t >= p.life) continue;
    list[w++] = p;
    out.push({ x: p.x + p.vx * t, y: p.y + p.vy * t + 190 * t * t, a: 1 - t / p.life, color: p.color });
  }
  list.length = w;
  return out;
}

/** A phone: a coarse pointer or a narrow stage. Hover has no meaning there (press feedback replaces it) and the caps are lower. */
export function phoneLike(cssW, coarse) {
  return !!coarse || cssW < 520;
}

/** The sound a landing makes (the theme's recipe rows), [] for classic or when sounds are off. */
export function soundFor(theme, kind, on) {
  const t = THEMES[theme];
  return on && t && t.sound && t.sound[kind] ? t.sound[kind] : [];
}

/** The combo count after one more playhead landing within `gap` seconds of the last (it restarts after a gap), capped at 99. */
export function comboNext(prev, lastT, now, gap = 1.2) {
  return now - lastT > gap ? 1 : Math.min(99, prev + 1);
}

/** The section name in the header's text (`section drop {` or `drop:`): the first word that is not the keyword; '' if none. */
export function sectionName(headerText) {
  const m = /^\s*(?:section\s+)?([A-Za-z_$][\w$-]*)/.exec(headerText || '');
  return m ? m[1] : '';
}
