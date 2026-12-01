// The Blocks host's arithmetic, with no DOM (blocks.js draws; this file is unit-tested in site/test/unit.mjs).
// The workspace (crates/beatscript-blocks, docs/blocks.md) works in WORLD units; the host owns the camera: a pan
// (x, y: the world point at the canvas's top-left) and a zoom (CSS px per world unit). A pointer at CSS (cx, cy)
// over the canvas is at world (x + cx / zoom, y + cy / zoom).

export const ZOOM_MIN = 0.35;
export const ZOOM_MAX = 3;
/** The largest backing store edge drawn (a 4x phone at full zoom would ask for ~6000 px): past it the canvas is drawn softer. */
export const MAX_BACKING = 4096;

/** The editor's view from what was stored: 'blocks' or 'code' (anything else, nothing stored, or storage refused: code). */
export function viewOf(stored) {
  return stored === 'blocks' ? 'blocks' : 'code';
}

export function clampZoom(z) {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Number.isFinite(z) ? z : 1));
}

/** The camera that starts a workspace: the world origin at a small margin, zoom 1 (a phone: a little smaller). */
export function initialCamera(cssW) {
  const zoom = cssW && cssW < 520 ? 0.8 : 1;
  return { x: -8, y: -8, zoom };
}

/** CSS px over the canvas -> world. */
export function toWorld(cam, cx, cy) {
  return { x: cam.x + cx / cam.zoom, y: cam.y + cy / cam.zoom };
}

/** World -> CSS px over the canvas. */
export function toCss(cam, wx, wy) {
  return { x: (wx - cam.x) * cam.zoom, y: (wy - cam.y) * cam.zoom };
}

/** A world rect {x, y, w, h} as a CSS rect over the canvas. */
export function rectToCss(cam, r) {
  const p = toCss(cam, r.x, r.y);
  return { x: p.x, y: p.y, w: r.w * cam.zoom, h: r.h * cam.zoom };
}

/** The camera zoomed by `factor` about the CSS point (cx, cy), which stays over the same world point. */
export function zoomAt(cam, cx, cy, factor) {
  const zoom = clampZoom(cam.zoom * factor);
  const w = toWorld(cam, cx, cy);
  return { x: w.x - cx / zoom, y: w.y - cy / zoom, zoom };
}

/** What a grid cell op writes in itself: the pitch of a lit cell (c3, 3, V) at a size that fits the cell, else null (a rest, a plain x). */
export function cellLabel(op) {
  if (!op || !op.on || typeof op.label !== 'string' || !op.label) return null;
  return { text: op.label, size: op.label.length > 2 ? 8 : 10 };
}

/** The camera that has the world rect `r` in view: unchanged when it already is (with a margin), else centred on it. */
export function reveal(cam, r, cssW, cssH) {
  const m = 24;
  const a = toCss(cam, r.x, r.y);
  const w = r.w * cam.zoom;
  const h = r.h * cam.zoom;
  if (a.x >= m && a.y >= m && a.x + w <= cssW - m && a.y + h <= cssH - m) return cam;
  return { x: r.x + r.w / 2 - cssW / cam.zoom / 2, y: r.y + r.h / 2 - cssH / cam.zoom / 2, zoom: cam.zoom };
}

/** The camera panned by a CSS delta (the content follows the finger). */
export function panBy(cam, dx, dy) {
  return { x: cam.x - dx / cam.zoom, y: cam.y - dy / cam.zoom, zoom: cam.zoom };
}

/**
 * Two fingers moved from (a0, b0) to (a1, b1), CSS points: the camera that keeps the world point under the old midpoint
 * under the new one, zoomed by the change in their distance. `cam` is the camera when the pinch started.
 */
export function pinch(cam, a0, b0, a1, b1) {
  const d0 = Math.hypot(b0.x - a0.x, b0.y - a0.y) || 1;
  const d1 = Math.hypot(b1.x - a1.x, b1.y - a1.y) || 1;
  const m0 = { x: (a0.x + b0.x) / 2, y: (a0.y + b0.y) / 2 };
  const m1 = { x: (a1.x + b1.x) / 2, y: (a1.y + b1.y) / 2 };
  const anchor = toWorld(cam, m0.x, m0.y);
  const zoom = clampZoom(cam.zoom * (d1 / d0));
  return { x: anchor.x - m1.x / zoom, y: anchor.y - m1.y / zoom, zoom };
}

/** The viewport the workspace is asked to lay out: the world rect the canvas shows, and the device px per world unit. */
export function viewport(cam, cssW, cssH, dpr) {
  return { x: cam.x, y: cam.y, w: cssW / cam.zoom, h: cssH / cam.zoom, scale: cam.zoom * dpr };
}

/** The canvas's backing store for a CSS box at a device pixel ratio: whole px, each edge at most MAX_BACKING. */
export function backing(cssW, cssH, dpr) {
  let r = dpr > 0 ? dpr : 1;
  const big = Math.max(cssW, cssH) * r;
  if (big > MAX_BACKING) r *= MAX_BACKING / big;
  return { w: Math.max(1, Math.round(cssW * r)), h: Math.max(1, Math.round(cssH * r)), ratio: r };
}

/** A wheel event's camera: Ctrl/Cmd+wheel (and a trackpad pinch, which Chrome and Safari send as Ctrl+wheel) zooms, else pans. */
export function wheel(cam, e) {
  const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
  const dx = e.deltaX * unit;
  const dy = e.deltaY * unit;
  if (e.ctrlKey || e.metaKey) return zoomAt(cam, e.cx, e.cy, Math.exp(-dy / 300));
  if (e.shiftKey && !dx) return panBy(cam, -dy, 0);
  return panBy(cam, -dx, -dy);
}

/** The workspace's JSON answer (a string from the wasm, or already an object from the stub), never throwing. */
export function parsed(v, dflt) {
  if (v == null) return dflt;
  if (typeof v !== 'string') return v;
  try { return JSON.parse(v); } catch { return dflt; }
}

/** A field request's input, normalised: kind number | text | select (contract v1: {kind: number|name|text} or {kind: choice, options}). */
export function editOf(edit) {
  if (!edit || edit.piece_id == null) return null;
  const k = edit.kind && typeof edit.kind === 'object' ? edit.kind : { kind: edit.kind, options: edit.options };
  const kind = k.kind === 'number' ? 'number' : k.kind === 'choice' || k.kind === 'select' ? 'select' : 'text';
  // option_labels (one for each option, from the workspace) turn the plain option words into {value, label}
  const labels = Array.isArray(edit.option_labels) ? edit.option_labels : [];
  const options = (Array.isArray(k.options) ? k.options : []).map((o, i) => (typeof o === 'string' && typeof labels[i] === 'string' && labels[i] !== o ? { value: o, label: labels[i] } : o));
  const links = (Array.isArray(edit.links) ? edit.links : []).filter((l) => l && typeof l.label === 'string' && Number.isInteger(l.piece_id)).map((l) => ({ label: l.label, pieceId: l.piece_id }));
  return { ...edit, kind, options, value: edit.value == null ? '' : String(edit.value), hint: typeof edit.hint === 'string' ? edit.hint : '', links, suggestions: (Array.isArray(edit.suggestions) ? edit.suggestions : []).filter((v) => typeof v === 'string') };
}

/** What an Effects asks of the host (docs/blocks.md "Input and effects"), normalised: every field present. */
export function effectsOf(v) {
  const e = parsed(v, {}) || {};
  return {
    redraw: !!e.redraw,
    textChanged: !!e.text_changed,
    edit: editOf(e.edit),
    cursor: typeof e.cursor === 'string' ? e.cursor : null,
    // hit: false on a down that landed on no piece (the host pans); `captured` was the stub's first name for it
    hit: e.hit !== false && e.captured !== false,
    error: typeof e.error === 'string' && e.error ? e.error : null,
    snapRejected: !!e.snap_rejected,
    // a long press: the actions to offer ({piece_id, rect, actions}), then act(piece_id, action)
    menu: menuOf(e.menu),
    // the `copy` action: this text goes on the clipboard
    clipboard: typeof e.clipboard === 'string' ? e.clipboard : null,
    // the view focused on a piece, or came back out: the host fits its camera (focusCamera) or puts its own back
    focusChanged: !!e.focus_changed,
    // a line to say (a drum cell's tap: what the hit plays), and a world rect to bring into view (a link was followed)
    info: typeof e.info === 'string' && e.info ? e.info : null,
    reveal: e.reveal && Number.isFinite(e.reveal.x) && Number.isFinite(e.reveal.y) ? e.reveal : null,
  };
}

/** A long press's menu request, or null: {pieceId, rect, actions} with only the actions this host knows. */
export function menuOf(m) {
  if (!m || typeof m !== 'object' || !Array.isArray(m.actions)) return null;
  const actions = m.actions.filter((a) => typeof a === 'string' && MENU_LABELS[a]);
  return actions.length ? { pieceId: m.piece_id, rect: m.rect || null, actions } : null;
}

/** The menu's words for the workspace's actions (docs/blocks.md: copy | duplicate | delete). */
export const MENU_LABELS = { copy: 'Copy as text', duplicate: 'Duplicate', delete: 'Delete' };

/** How long a still press is held before it is a long press (ms), and how far it may wander (CSS px). */
export const LONG_PRESS_MS = 500;
export function isStill(dx, dy, touch) {
  return Math.hypot(dx, dy) <= (touch ? 10 : 5);
}

/**
 * The step within the bar that is sounding, from a frame's marks (marks.bar is the fractional bar of the program, 16
 * steps a bar), or -1 when nothing plays (the workspace's set_playhead(-1)).
 */
export function playStep(marks) {
  if (!marks || !marks.running || !Number.isFinite(marks.bar)) return -1;
  const frac = marks.bar - Math.floor(marks.bar + 1e-9);
  return Math.min(15, Math.max(0, Math.floor(frac * 16 + 1e-9)));
}

/** The camera that puts a world rect in view (its top-left a margin in, or centred when it fits), at the same zoom. */
export function cameraFor(cam, rect, cssW, cssH) {
  const vw = cssW / cam.zoom;
  const vh = cssH / cam.zoom;
  const x = rect.w + 48 < vw ? rect.x + rect.w / 2 - vw / 2 : rect.x - 24;
  const y = rect.h + 48 < vh ? rect.y + rect.h / 2 - vh / 2 : rect.y - 24;
  return { x, y, zoom: cam.zoom };
}

/** The piece a diagnostic at (line, col) is on, from the workspace's diagnostics() ({items}): its id, or null. */
export function pieceForDiag(diags, line, col) {
  const items = diagsOf(diags);
  const same = items.filter((d) => d.piece_id != null && d.line === line);
  const hit = same.find((d) => d.col === col) || same[0];
  return hit ? hit.piece_id : null;
}

/** The diagnostics from_text threw, or diagnostics() answered: [{message, line, col, piece_id?}] (contract v1: {items}). */
export function diagsOf(v) {
  const d = parsed(v, null);
  if (!d) return [];
  return Array.isArray(d) ? d : Array.isArray(d.items) ? d.items : Array.isArray(d.diagnostics) ? d.diagnostics : [];
}

/** The pointer event the workspace is sent, in world units: {kind: down|move|up|cancel, x, y, pointer_id}. */
export function pointerOf(kind, cam, cx, cy, ev = {}) {
  const w = toWorld(cam, cx, cy);
  return { kind, x: w.x, y: w.y, pointer_id: ev.pointerId ?? 0 };
}

/** A move far enough to be a drag of the camera rather than a tap: px in CSS (a finger needs more slack than a mouse). */
export function isDrag(dx, dy, touch) {
  return Math.hypot(dx, dy) > (touch ? 8 : 4);
}

/** The viewport width (world units) under which the crate folds its palette to its tabs (docs/blocks.md: about 730). */
export const NARROW_WORLD = 730;

/**
 * The starting camera fitted to a laid-out program on a narrow screen: the program's left edge just right of the
 * palette (pinned to the viewport's left, chrome path ops with piece 0), the same top and zoom. A wide screen, or a list
 * with no bounds, keeps `cam`: there the program already starts right of the open palette.
 */
export function fitCamera(cam, list, cssW) {
  if (!list || !list.bounds || !(cssW / cam.zoom < NARROW_WORLD)) return cam;
  let pal = 0;
  for (const o of list.ops || []) {
    if (o.op === 'path' && o.piece_id === 0 && o.bbox && Math.abs(o.bbox.x - cam.x) < 2 && o.bbox.w < cssW / cam.zoom / 2) pal = Math.max(pal, o.bbox.x + o.bbox.w - cam.x);
  }
  return { x: list.bounds.x - pal - 10 / cam.zoom, y: cam.y, zoom: cam.zoom };
}

/** The palette's piece ids start here (crates/beatscript-blocks/src/palette.rs PALETTE_BASE), clear of a program's. */
export const PALETTE_BASE = 2 ** 30;

/**
 * The palette's drawn pieces against the palette's pane, in CSS px over the canvas: [{label, right, paneRight}], for the
 * layout probe (window.__blkBounds()): a piece whose right is past paneRight draws over the stage. The pane is the chrome
 * path pinned to the viewport's left (piece 0, the tallest there); a piece is labelled by its first text.
 */
export function paletteBounds(ops, cam) {
  if (!cam || !Array.isArray(ops)) return [];
  let pane = null;
  for (const o of ops) {
    if (o.op === 'path' && o.piece_id === 0 && o.bbox && Math.abs(o.bbox.x - cam.x) < 2 && (!pane || o.bbox.h > pane.h)) pane = o.bbox;
  }
  if (!pane) return [];
  const paneRight = toCss(cam, pane.x + pane.w, 0).x;
  const label = new Map();
  for (const o of ops) if (o.op === 'text' && o.piece_id >= PALETTE_BASE && !label.has(o.piece_id)) label.set(o.piece_id, o.text);
  const out = [];
  for (const o of ops) {
    if (o.op !== 'path' || !(o.piece_id >= PALETTE_BASE) || !o.bbox) continue;
    out.push({ label: label.get(o.piece_id) || o.category || String(o.piece_id), right: toCss(cam, o.bbox.x + o.bbox.w, 0).x, paneRight });
  }
  return out;
}

/** The program's first piece (the top of its first stack) in CSS px over the canvas, or null: {top, left}. */
export function firstPiece(pieces, cam) {
  if (!cam || !Array.isArray(pieces)) return null;
  let first = null;
  for (const p of pieces) if (p && p.rect && p.piece_id < PALETTE_BASE && (!first || p.rect.y < first.rect.y)) first = p;
  if (!first) return null;
  const c = toCss(cam, first.rect.x, first.rect.y);
  return { top: c.y, left: c.x };
}

/** The crate's palette widths and the breadcrumb bar of a focus (crates/beatscript-blocks layout.rs), in world units. */
export const PALETTE_W = 344;
export const PALETTE_TABS_W = 96;
export const CRUMB_BAR = 40;

/**
 * The camera for a focus (docs/blocks.md, "Focus and collapse"): the focused piece (list.bounds) zoomed to fill the view
 * beside the palette and under the breadcrumb, between 0.6 and 2.5. The palette folds to its tabs when the zoom leaves
 * less than NARROW_WORLD of world across, so the fit is tried both ways. null when there is nothing to fit.
 */
export function focusCamera(list, cssW, cssH) {
  const b = list && list.bounds;
  if (!b || !(b.w > 0) || !(b.h > 0) || !(cssW > 0) || !(cssH > 0)) return null;
  const pad = 16;
  const fit = (pw) => Math.min(cssW / (b.w + pw + 2 * pad), cssH / (b.h + CRUMB_BAR + 2 * pad));
  let zoom = fit(PALETTE_W);
  if (cssW / zoom < NARROW_WORLD) zoom = fit(PALETTE_TABS_W);
  zoom = clampZoom(Math.max(0.6, Math.min(2.5, zoom)));
  const pw = cssW / zoom < NARROW_WORLD ? PALETTE_TABS_W : PALETTE_W;
  return { x: b.x - pw - pad, y: b.y - CRUMB_BAR - pad, zoom };
}

/** The piece a step back out of a focus goes to, from a display list's crumbs: the one before the last (0: the program). */
export function crumbBack(crumbs) {
  return Array.isArray(crumbs) && crumbs.length >= 2 ? crumbs[crumbs.length - 2].piece_id : null;
}
