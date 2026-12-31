// The phone's Blocks view, with no DOM (blocks-mobile.js draws; this file is unit-tested in site/test/unit.mjs).
// The same tree as the canvas, read as a vertical stack: one statement per row, nested statements indented, patterns as
// a strip of cells. It is built from the workspace's PieceBox list (docs/blocks.md), so the grammar, the snapping and the
// CID are the workspace's, never this file's.

import { paramNames } from './blocks-params.js';

/** At or under this many CSS px wide the page is a phone: Blocks is the list, not the canvas. */
export const MOBILE_MAX_W = 600;

/** The layout for this page: 'list' on a phone, 'canvas' otherwise; ?blocks-layout=list|canvas picks one for a load. */
export function layoutChoice(search, width) {
  const m = /(?:^|[?&])blocks-layout=(list|canvas)(?:&|$)/.exec(search || '');
  if (m) return m[1];
  return width > 0 && width <= MOBILE_MAX_W ? 'list' : 'canvas';
}

/** The piece kinds that are one row: a statement or a comment line (docs/blocks.md, "The piece model"). */
export const ROW_KINDS = new Set(['Setting', 'Let', 'Def', 'Section', 'Arrange', 'End', 'Loop', 'Knob', 'Next', 'DeckLine', 'Control', 'Invoke', 'Repeat', 'Evolve', 'Rule', 'Assert', 'Wire', 'Use', 'Launch', 'Start', 'Emit', 'MixLine', 'Station', 'Item', 'Comment', 'Header']);

const PALETTE_BASE = 1 << 30;
const inside = (o, i) => o.x <= i.x + 0.5 && o.y <= i.y + 0.5 && o.x + o.w >= i.x + i.w - 0.5 && o.y + o.h >= i.y + i.h - 0.5;

/**
 * The cell strips of a row: [{part, cells: [{id, label, on}], params}], one per pattern whose steps are single atoms (at most 32).
 * `params`: each cell's parameter name (`drop`, `seed`: blocks-params.js), one per cell, or [] when none has a name.
 */
function stripsOf(pieces, row) {
  const out = [];
  for (const p of pieces) {
    if (p.kind !== 'Pattern' || p === row || !inside(row.rect, p.rect)) continue;
    const cells = pieces.filter((f) => f.kind === 'Field' && f !== p && inside(p.rect, f.rect)).map((f) => ({ id: f.piece_id, label: f.label, on: f.label !== '~' }));
    if (cells.length < 2 || cells.length > 32) continue;
    const part = pieces.find((q) => q.kind === 'Part' && inside(q.rect, p.rect) && inside(row.rect, q.rect));
    out.push({ id: p.piece_id, part: part ? String(part.label).split(/\s+/)[0] : '', text: p.label, cells, params: paramNames(p.label, cells.map((c) => c.label)) });
  }
  return out;
}

/**
 * The rows of a layout's pieces (paint order: a container before what it holds). Each: {id, kind, category, depth, head, strips,
 * label, rect}. `head` is the row's line without its patterns (they are the strips). A piece of the palette or chrome (id 0) is no row,
 * nor (unless `headers`) a `#!` header line: those stay in the text and the CID, and the code view shows them.
 * `errIds`/`warnIds` (sets of piece ids) mark a row that holds a problem.
 */
export function rowsOf(pieces, { errIds = null, warnIds = null, headers = false } = {}) {
  const list = (pieces || []).filter((p) => p && p.piece_id > 0 && p.piece_id < PALETTE_BASE && p.rect);
  const rows = [];
  const open = [];
  for (const p of list) {
    if (!ROW_KINDS.has(p.kind) || (p.kind === 'Header' && !headers)) continue;
    while (open.length && !inside(open[open.length - 1].rect, p.rect)) open.pop();
    const strips = p.kind === 'Comment' || p.kind === 'Header' ? [] : stripsOf(list, p);
    let head = String(p.label || '');
    if (strips.length) {
      const k = head.indexOf(strips[0].text.slice(0, Math.min(10, strips[0].text.length)));
      if (k > 0) head = head.slice(0, k).replace(/[\s=]+$/, '').replace(/:\s*([a-z]+)$/i, (m) => m);
    }
    const row = { id: p.piece_id, kind: p.kind, category: p.category, depth: open.length, head, strips, label: p.label, rect: p.rect, err: false, warn: false };
    if (errIds || warnIds) for (const q of list) if (inside(p.rect, q.rect)) { if (errIds && errIds.has(q.piece_id)) row.err = true; if (warnIds && warnIds.has(q.piece_id)) row.warn = true; }
    rows.push(row);
    open.push(row);
  }
  return rows;
}

/**
 * The canvas without the `#!` header lines (they stay in the text and the CID; the code view shows them). The workspace draws
 * them as one hat on top of the first stack: a chrome path (piece 0, its `bbox` around them) holding a Header piece per line, each
 * with its text. Gone are those pieces, their ops and the hat; the bounds start below it (and end where what is left ends, when
 * the hat was the widest thing). Returns {list, area}: `area` is where the hat was, where a press is the background's (a pan), or
 * null when there was none. The same as the Android app's BlocksList.withoutHeader.
 */
export function withoutHeader(list) {
  const pieces = (list && list.pieces) || [];
  const heads = pieces.filter((p) => p && p.kind === 'Header' && p.piece_id > 0 && p.piece_id < PALETTE_BASE && p.rect);
  if (!heads.length) return { list, area: null };
  const ids = new Set(heads.map((p) => p.piece_id));
  const x0 = Math.min(...heads.map((p) => p.rect.x));
  const y0 = Math.min(...heads.map((p) => p.rect.y));
  const lines = { x: x0, y: y0, w: Math.max(...heads.map((p) => p.rect.x + p.rect.w)) - x0, h: Math.max(...heads.map((p) => p.rect.y + p.rect.h)) - y0 };
  // the hat: the smallest chrome path around every line
  let hat = null;
  for (const o of list.ops || []) {
    if (!o || o.op !== 'path' || o.piece_id !== 0 || !o.bbox || !inside(o.bbox, lines)) continue;
    if (!hat || o.bbox.w * o.bbox.h < hat.bbox.w * hat.bbox.h) hat = o;
  }
  const ops = (list.ops || []).filter((o) => !ids.has(o.piece_id) && o !== hat);
  const kept = pieces.filter((p) => !ids.has(p.piece_id));
  const area = hat ? hat.bbox : lines;
  const rest = kept.filter((p) => p.piece_id > 0 && p.piece_id < PALETTE_BASE && p.rect);
  let b = list.bounds || null;
  if (b && area.y <= b.y + 0.5) {
    const below = area.y + area.h;
    const top = Math.max(b.y, Math.min(below, rest.length ? Math.min(...rest.map((p) => p.rect.y)) : below));
    b = { x: b.x, y: top, w: b.w, h: Math.max(0, b.y + b.h - top) };
  }
  if (b && rest.length && area.x + area.w >= b.x + b.w - 0.5) {
    const right = Math.max(...rest.map((p) => p.rect.x + p.rect.w));
    if (right > b.x) b = { ...b, w: right - b.x };
  }
  return { list: { ...list, bounds: b, ops, pieces: kept }, area };
}

/**
 * Is a press at (x, y) (world units) on the hidden header's `area`, so the background's (a pan), not the workspace's? Not in a
 * focus (its breadcrumb bar runs along the top), nor over the palette, its panel or the trash, which are pinned over the program.
 */
export function onHiddenHeader(list, area, x, y) {
  const has = (r) => !!r && x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h;
  if (!area || !list || list.focus != null || !has(area)) return false;
  if (has(list.palette_panel) || has(list.trash)) return false;
  return !(list.pieces || []).some((p) => p && p.piece_id >= PALETTE_BASE && has(p.rect));
}

/**
 * The parameter name of a Field piece (a value in a call: `0.4` in `degrade(hats, 0.4, 527)` is `drop`), from the smallest
 * pattern that holds it and the language's signatures (blocks-params.js); null when it has none. The canvas says it where a
 * value is edited and as the pointer's title over it (blocks.js); the list's chips get theirs from stripsOf.
 */
export function fieldParam(pieces, id) {
  const all = (pieces || []).filter((p) => p && p.rect);
  const f = all.find((p) => p.piece_id === id && p.kind === 'Field');
  if (!f) return null;
  let pat = null;
  for (const p of all) if (p.kind === 'Pattern' && inside(p.rect, f.rect) && (!pat || p.rect.w * p.rect.h < pat.rect.w * pat.rect.h)) pat = p;
  if (!pat) return null;
  const cells = all.filter((q) => q.kind === 'Field' && inside(pat.rect, q.rect));
  const names = paramNames(pat.label, cells.map((c) => c.label));
  const k = cells.indexOf(f);
  return names.length && k >= 0 ? names[k] || null : null;
}

/** The piece ids of the ops that carry a problem highlight: {err, warn}. (Ops are the display list's, `{op: 'highlight', piece_id, kind}`.) */
export function problemIds(ops) {
  const err = new Set();
  const warn = new Set();
  for (const o of ops || []) {
    if (!o || o.op !== 'highlight') continue;
    const k = String(o.kind || '').toLowerCase();
    if (k === 'error') err.add(o.piece_id); else if (k === 'warning') warn.add(o.piece_id);
  }
  return { err, warn };
}

/** A piece's fill: the first path op drawn for it (`#rrggbbaa`), id -> colour. A row takes its colour from the canvas's own. */
export function fillsOf(ops) {
  const m = new Map();
  for (const o of ops || []) if (o && o.op === 'path' && o.fill && o.piece_id > 0 && !m.has(o.piece_id)) m.set(o.piece_id, o.fill);
  return m;
}

/** The row ids that sound now: the follow state's sounding statements and active containers that are rows. */
export function liveRows(rows, state) {
  const on = new Set();
  if (!state) return on;
  const ids = new Set([...(state.sounding || []), ...(state.active || [])]);
  for (const r of rows) if (ids.has(r.id)) on.add(r.id);
  return on;
}

/** The row a piece id is in (the innermost row holding its rect), or null. */
export function rowOf(rows, pieces, id) {
  const p = (pieces || []).find((q) => q.piece_id === id);
  if (!p) return null;
  let best = null;
  for (const r of rows) if (inside(r.rect, p.rect) && (!best || r.depth > best.depth)) best = r;
  return best;
}

/** The sheet's height in CSS px for a viewport: tall enough for a step grid, short enough to leave the list in view. */
export function sheetHeight(vh) {
  return Math.round(Math.max(280, Math.min(vh * 0.62, 620)));
}

/** A swipe down on the sheet's handle: dismiss when it went this far (px) down and mostly down. */
export function isDismissSwipe(dx, dy) {
  return dy >= 56 && Math.abs(dy) > Math.abs(dx) * 1.2;
}

/** The label of the back chip in a focus: the parent's name, or "all blocks" at the top. */
export function backLabel(all) {
  const crumbs = Array.isArray(all) ? all.filter((c) => !c.ahead) : [];
  if (crumbs.length < 3) return 'all blocks';
  const p = String(crumbs[crumbs.length - 2].label || '').trim();
  return p ? (p.length > 18 ? `${p.slice(0, 17)}…` : p) : 'back';
}

/** The groups of the palette's templates, in order: [{group, items: [{id, text, statement}]}]. */
export function groupTemplates(items) {
  const out = [];
  for (const it of items || []) {
    let g = out.find((x) => x.group === it.group);
    if (!g) { g = { group: it.group, items: [] }; out.push(g); }
    g.items.push({ id: it.id, text: it.text, statement: !!it.statement });
  }
  return out;
}

/** The camera for a piece opened in the phone's sheet: its width fits the sheet (no palette beside it), under the breadcrumb bar, 0.5 to 1.5. Null with nothing to fit. */
export function sheetCamera(list, cssW, cssH, crumbBar = 40) {
  const bd = list && list.bounds;
  if (!bd || !(bd.w > 0) || !(bd.h > 0) || !(cssW > 0) || !(cssH > 0)) return null;
  const pad = 14;
  const zoom = Math.max(0.5, Math.min(1.5, (cssW - 2 * pad) / bd.w, (cssH - 2 * pad) / (bd.h + crumbBar)));
  return { x: bd.x - pad / zoom, y: bd.y - crumbBar - pad / zoom, zoom };
}

/** A horizontal swipe on the sheet's header steps through the views visited: right is back, left is forward (like a browser's edge swipe). */
export function navSwipe(dx, dy) {
  if (Math.abs(dx) < 56 || Math.abs(dx) < Math.abs(dy) * 1.5) return null;
  return dx > 0 ? 'back' : 'forward';
}

/** The key that steps the history: Alt+Left or [ is back, Alt+Right or ] is forward; null for any other key. */
export function historyKey(e) {
  if (e.altKey && e.key === 'ArrowLeft') return 'back';
  if (e.altKey && e.key === 'ArrowRight') return 'forward';
  if (!e.altKey && !e.ctrlKey && !e.metaKey && e.key === '[') return 'back';
  if (!e.altKey && !e.ctrlKey && !e.metaKey && e.key === ']') return 'forward';
  return null;
}
