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
  return { ...edit, kind, options: Array.isArray(k.options) ? k.options : [], value: edit.value == null ? '' : String(edit.value) };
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
  };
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
