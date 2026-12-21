// The Blocks host's arithmetic, with no DOM (blocks.js draws; this file is unit-tested in site/test/unit.mjs).
// The workspace (crates/beatscript-blocks, docs/blocks.md) works in WORLD units; the host owns the camera: a pan
// (x, y: the world point at the canvas's top-left) and a zoom (CSS px per world unit). A pointer at CSS (cx, cy)
// over the canvas is at world (x + cx / zoom, y + cy / zoom).

export const ZOOM_MIN = 0.35;
export const ZOOM_MAX = 3;
/** The largest backing store edge drawn (a 4x phone at full zoom would ask for ~6000 px): past it the canvas is drawn softer. */
export const MAX_BACKING = 4096;

/** The editor's view from what was stored: 'blocks', 'timeline' or 'code' (anything else, nothing stored, or storage refused: code). */
export function viewOf(stored) {
  return stored === 'blocks' || stored === 'timeline' ? stored : 'code';
}

export function clampZoom(z) {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Number.isFinite(z) ? z : 1));
}

/**
 * The starting zoom of a touch tablet's canvas (a coarse pointer on a page wider than the phone's list): a step cell is
 * 20x25 CSS px there instead of 16x20, a little easier to hit with a finger. A mouse keeps zoom 1.
 */
export const TOUCH_ZOOM = 1.25;

/**
 * The camera that starts a workspace: the world origin at a small margin, zoom 1 (a phone: a little smaller; a touch
 * tablet, `touch`: TOUCH_ZOOM).
 */
export function initialCamera(cssW, { touch = false } = {}) {
  const zoom = cssW && cssW < 520 ? 0.8 : touch ? TOUCH_ZOOM : 1;
  return { x: -8, y: -8, zoom };
}

/** A touch tablet: a coarse pointer on the canvas layout (wider than the phone's list). */
export function touchTablet(coarse, layout) {
  return !!coarse && layout === 'canvas';
}

/**
 * The palette as its tabs whatever the width (the workspace's set_palette_tabs): a touch tablet held upright (the page
 * taller than wide), where the open palette would take some 40% of the width. Sideways, and with a mouse, it is the panel
 * (it still folds by itself when zoomed in past NARROW_WORLD).
 */
export function paletteTabs(coarse, layout, pageW, pageH) {
  return touchTablet(coarse, layout) && pageH > pageW;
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

/**
 * A finger pressed on a piece of the program and moved: scroll or drag? A finger that moves off its press within
 * TOUCH_LIFT_MS is a swipe, and the canvas scrolls; one held still that long has lifted the piece, and the move drags it
 * (the way a tablet's own lists tell a scroll from a drag). The palette's pieces drag at once: the palette does not scroll.
 * Inside isStill's slack nothing has happened yet: the workspace hears no move, so a tap with a finger's jitter stays a tap.
 * Returns 'still' | 'pan' | 'drag'.
 */
export const TOUCH_LIFT_MS = 200;
export function touchIntent(dx, dy, heldMs, { palette = false } = {}) {
  if (isStill(dx, dy, true)) return 'still';
  return palette || heldMs >= TOUCH_LIFT_MS ? 'drag' : 'pan';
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
export function fitCamera(cam, list, cssW, tabs = false) {
  if (!list || !list.bounds || !(tabs || cssW / cam.zoom < NARROW_WORLD)) return cam;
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
/** A focus zooms in to fit its piece, but never past this, nor past FOCUS_ZOOM_STEP times the zoom it came from (1 at least). */
export const FOCUS_ZOOM_MAX = 1.5;
export const FOCUS_ZOOM_STEP = 1.6;
/** The camera eases into a focus and back out over this long (none with prefers-reduced-motion). */
export const FOCUS_EASE_SECS = 0.32;

/**
 * The camera for a focus: its piece under the breadcrumb, beside the palette, as large as fits with a margin, but capped
 * (FOCUS_ZOOM_MAX, and FOCUS_ZOOM_STEP times `fromZoom`) so a small piece does not fill an empty screen. Null when there
 * is nothing to fit.
 */
export function focusCamera(list, cssW, cssH, fromZoom = 1, tabs = false) {
  const b = list && list.bounds;
  if (!b || !(b.w > 0) || !(b.h > 0) || !(cssW > 0) || !(cssH > 0)) return null;
  const pad = 24;
  const fit = (pw) => Math.min(cssW / (b.w + pw + 2 * pad), cssH / (b.h + CRUMB_BAR + 2 * pad));
  let zoom = fit(tabs ? PALETTE_TABS_W : PALETTE_W);
  if (cssW / zoom < NARROW_WORLD) zoom = fit(PALETTE_TABS_W);
  const cap = Math.min(FOCUS_ZOOM_MAX, Math.max(1, (fromZoom > 0 ? fromZoom : 1) * FOCUS_ZOOM_STEP));
  zoom = clampZoom(Math.max(0.6, Math.min(cap, zoom)));
  const pw = tabs || cssW / zoom < NARROW_WORLD ? PALETTE_TABS_W : PALETTE_W;
  return { x: b.x - pw - pad, y: b.y - CRUMB_BAR - pad, zoom };
}

/**
 * Where the camera starts a focus tween: the layout changed under it (a focus lays out only its piece), so start from the
 * camera that shows a piece in both layouts (the new focus, else the old one) exactly where it was on screen, at the old
 * zoom; the tween then eases to the new camera. Null when no piece is in both.
 */
export function focusTweenFrom(prevPieces, list, prevFocus, cam) {
  if (!cam || !list) return null;
  const now = new Map((list.pieces || []).map((p) => [p.piece_id, p.rect]));
  const was = new Map((prevPieces || []).map((p) => [p.piece_id, p.rect]));
  for (const id of [list.focus, prevFocus]) {
    if (id == null) continue;
    const a = was.get(id), b = now.get(id);
    if (a && b) return { x: b.x - (a.x - cam.x), y: b.y - (a.y - cam.y), zoom: cam.zoom };
  }
  return null;
}

/** The piece a step back out of a focus goes to, from a display list's crumbs: the one before the last (0: the program). */
export function crumbBack(crumbs) {
  // the dimmed crumbs ahead (the branch the view came up from) are not the way out
  const path = Array.isArray(crumbs) ? crumbs.filter((c) => !c.ahead) : [];
  return path.length >= 2 ? path[path.length - 2].piece_id : null;
}

/** Follow in Blocks: a manual pan, zoom or focus pauses it this long, or until the next section (as the code view's follow.js). */
export const FOLLOW_PAUSE_SECS = 8;
/** The camera eases to a follow target over this long. */
export const FOLLOW_EASE_SECS = 0.3;

/**
 * The byte spans of what sounds now, from a frame's marks, for the workspace's follow(): the section's header and the
 * statement of every hit that sounded within the last beat (the span before its call sites, as follow.js fireLine).
 */
export function followSpans(marks) {
  const out = [];
  if (!marks || !marks.running) return out;
  const hs = marks.header && marks.header.span;
  if (Array.isArray(hs) && hs.length >= 2) out.push([hs[0], hs[1]]);
  else if (hs && Number.isFinite(hs.start)) out.push([hs.start, hs.end]);
  for (const m of marks.fires || []) {
    if (!(m.age_beats < 1)) continue;
    const sp = m.spans || [];
    const calls = (m.call_sites || []).length;
    const ln = sp.length > calls ? sp[sp.length - calls - 1] : null;
    if (Array.isArray(ln) && ln.length >= 2) out.push([ln[0], ln[1]]);
    else if (ln && Number.isFinite(ln.start)) out.push([ln.start, ln.end]);
  }
  const seen = new Set();
  return out.filter((s) => { const k = `${s[0]}:${s[1]}`; if (seen.has(k)) return false; seen.add(k); return true; });
}

/**
 * Where follow wants the camera (null: leave it), from the workspace's FollowState: the playing section when it fits the
 * view beside the palette (and under the crumbs of a focus), zooming out for it down to 0.6 when it does not fit at this
 * zoom; else the sounding lines, a third of the way down. Never zooms in, and does not move for a target already in view.
 */
export function followCamera(cam, st, cssW, cssH, { focus = false } = {}) {
  if (!cam || !st || !(cssW > 0) || !(cssH > 0)) return null;
  const m = 16;
  const top = focus ? CRUMB_BAR : 0;
  const pal = (z) => (cssW / z < NARROW_WORLD ? PALETTE_TABS_W : PALETTE_W);
  const region = (c) => ({ x: c.x + pal(c.zoom) + m, y: c.y + top + m, w: cssW / c.zoom - pal(c.zoom) - 2 * m, h: cssH / c.zoom - top - 2 * m });
  const inside = (r, g) => r.x >= g.x - 0.5 && r.y >= g.y - 0.5 && r.x + r.w <= g.x + g.w + 0.5 && r.y + r.h <= g.y + g.h + 0.5;
  const at = (r, z) => ({ x: r.x - pal(z) - m, y: r.y - top - m, zoom: z });
  const sec = st.section;
  if (sec && sec.w > 0 && sec.h > 0) {
    const g = region(cam);
    if (sec.w <= g.w && sec.h <= g.h) return inside(sec, g) ? null : at(sec, cam.zoom);
    const fitZ = (pw) => Math.min((cssW - 2 * m) / (sec.w + pw + 2 * m), (cssH - top - 2 * m) / (sec.h + 2 * m));
    let z = fitZ(PALETTE_W);
    if (cssW / z < NARROW_WORLD) z = fitZ(PALETTE_TABS_W);
    if (z >= 0.6 && z < cam.zoom) return at(sec, z);
  }
  const s = st.sounding_rect;
  if (!s || !(s.w > 0)) return null;
  const g = region(cam);
  if (inside({ x: s.x, y: s.y, w: Math.min(s.w, g.w), h: Math.min(s.h, g.h) }, g)) return null;
  const x = s.x >= g.x && s.x + Math.min(s.w, g.w) <= g.x + g.w ? cam.x : s.x - pal(cam.zoom) - m;
  return { x, y: s.y - top - m - g.h / 3, zoom: cam.zoom };
}

/** The camera on its way from `a` to `b`, `t` of the way (0..1, eased as follow.js does). */
export function easeCamera(a, b, t) {
  const k = Math.min(1, Math.max(0, t));
  const e = k * k * (3 - 2 * k);
  return { x: a.x + (b.x - a.x) * e, y: a.y + (b.y - a.y) * e, zoom: a.zoom + (b.zoom - a.zoom) * e };
}

/**
 * One load per key: a call while that key's load is under way, or after it is done, gets the same promise; a load that
 * fails is forgotten, so the next call tries again. The Blocks package's wasm-bindgen init is not safe to run twice at once
 * on one module (`if (wasm !== undefined)` is all it checks): two overlapping inits make two instances, the second takes
 * the module's `wasm` from under the first, and a workspace made in the first is then read and freed in the second's
 * memory. The page asks for the package from boot (`init`) and from the Code | Blocks switch (`setView`), which overlap
 * when Blocks is chosen while the page is still starting (blocks.js loadBlocks).
 */
export function singleFlight(load, keyOf = (a) => JSON.stringify(a)) {
  const loads = new Map();
  return (arg) => {
    const k = keyOf(arg);
    let p = loads.get(k);
    if (!p) {
      p = (async () => load(arg))();
      loads.set(k, p);
      p.catch(() => { if (loads.get(k) === p) loads.delete(k); });
    }
    return p;
  };
}
