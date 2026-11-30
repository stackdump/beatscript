// The Blocks view: the program as pieces on a <canvas>. The pieces, their layout, snapping, the step grids, undo and the
// diagnostics on pieces are all the beatscript_blocks workspace's (crates/beatscript-blocks, docs/blocks.md): this file only
// draws its display list, forwards pointer and touch input, shows a native <input>/<select> when the workspace asks for a
// field, and owns the camera (pan, zoom, pinch: blocks-model.js).
//
// The text stays the source of truth. Showing Blocks reads the editor's text into a workspace and writes nothing back, so
// a toggle never changes the program or its CID. An edit in Blocks writes the workspace's text into the editor (as if it
// had been typed: checked, named, sent to the session). A text changed elsewhere (an MCP eval, an example, a link) is read
// again when the page checks it.
//
// The package is site/web/blocks/pkg/beatscript_blocks.js (+ _bg.wasm), built from the crate and deployed with the page,
// never committed. Until it is built, or with ?blocks=stub, the page uses site/web/blocks/stub/ (a JS stand-in with the
// same surface).

import { h } from './util.js';
import { prefGet, prefSet } from './prefs.js';
import {
  viewOf, initialCamera, rectToCss, zoomAt, panBy, pinch, viewport, backing, wheel, parsed, effectsOf, diagsOf, pointerOf, isDrag,
} from './blocks-model.js';

const PKG = '../blocks/pkg/beatscript_blocks.js';
const STUB = '../blocks/stub/beatscript_blocks.js';

/** The workspace package: the built one, else the stub. {mod, kind: 'wasm'|'stub'}. */
export async function loadBlocks({ stub = false } = {}) {
  if (!stub) {
    try {
      const mod = await import(PKG);
      await mod.default();
      return { mod, kind: 'wasm' };
    } catch (e) {
      console.info('beatscript: the blocks package is not built here; using its stand-in', e && e.message);
    }
  }
  const mod = await import(STUB);
  await mod.default();
  return { mod, kind: 'stub' };
}

export class BlocksView {
  /** app: the page (app.js). root: the .blk element. tabs: the Code | Blocks buttons {code, blocks}. */
  constructor(app, root, tabs) {
    this.app = app;
    this.root = root;
    this.tabs = tabs;
    this.view = viewOf(prefGet('editorView', 'code'));
    this.pkg = null; // {mod, kind}
    this.ws = null; // the Workspace
    this.wsText = null; // the text the workspace holds
    this.ops = [];
    this.cam = null;
    this.dpr = 1;
    this.cssW = 0;
    this.cssH = 0;
    this.pointers = new Map(); // pointerId -> {x, y, start: {x, y}, captured, panning}
    this.pinchFrom = null;
    this.field = null; // the open field editor {el, pieceId}
    this.raf = 0;
    this.canvas = h('canvas', { class: 'blk-canvas', tabindex: '0', role: 'application', 'aria-label': 'The program as blocks. Drag a piece to move it; tap a step to toggle it.', 'aria-describedby': 'blk-help' });
    this.note = h('div', { class: 'blk-note', role: 'status', hidden: true });
    this.zoomBox = h('div', { class: 'blk-zoom' },
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'in', title: 'Zoom in', 'aria-label': 'Zoom in' }, '+'),
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'out', title: 'Zoom out', 'aria-label': 'Zoom out' }, '−'),
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'fit', title: 'Back to the start', 'aria-label': 'Back to the start' }, '⌂'));
    root.append(this.canvas, this.note, this.zoomBox);
    this.ctx = this.canvas.getContext('2d');
    this._wire();
  }

  get shown() {
    return this.view === 'blocks';
  }

  /** Apply the stored view (at boot). */
  async init() {
    this._tabsState();
    if (this.shown) await this.show(false);
  }

  async setView(view, { remember = true } = {}) {
    view = viewOf(view);
    if (remember) prefSet('editorView', view);
    if (view === this.view && (view === 'code' || this.ws)) return;
    this.view = view;
    this._tabsState();
    if (view === 'blocks') await this.show(true);
    else this.hide();
  }

  _tabsState() {
    const blocks = this.shown;
    this.tabs.code.setAttribute('aria-pressed', String(!blocks));
    this.tabs.blocks.setAttribute('aria-pressed', String(blocks));
    document.documentElement.classList.toggle('view-blocks', blocks);
    this.root.hidden = !blocks;
  }

  async show(focus) {
    if (!this.pkg) {
      try {
        const stub = /(?:^|[?&])blocks=stub(?:&|$)/.test(location.search);
        this.pkg = await loadBlocks({ stub });
      } catch (e) {
        console.warn('beatscript: blocks did not load', e);
        this._say('Blocks could not load in this browser. The code editor has the whole program.');
        return;
      }
      this.root.dataset.pkg = this.pkg.kind;
    }
    if (!this.shown) return; // toggled back while it loaded
    this._resize();
    this.sync(true);
    if (focus) this.canvas.focus({ preventScroll: true });
  }

  hide() {
    this._closeField(false);
    this.root.hidden = true;
  }

  // ---- the text -------------------------------------------------------------------------------------------------------------

  /** Read the editor's text into the workspace when it is not the text the workspace has (or always, with force). */
  sync(force = false) {
    if (!this.shown || !this.pkg) return;
    const text = this.app.editor.text;
    if (!force && this.ws && text === this.wsText) { this.diagnostics(); return; }
    this._closeField(false);
    let ws;
    try {
      ws = this.pkg.mod.Workspace.from_text(text);
    } catch (e) {
      // the wasm throws a JSON string of Diagnostics ({items}); the stub an Error with one in its message
      const first = diagsOf(typeof e === 'string' ? e : e && e.message)[0];
      this._free();
      this.wsText = text;
      this.ops = [];
      this._say(`This text cannot be shown as blocks yet${first ? ` (line ${first.line}: ${first.message})` : ''}. Fix it in Code; the program is unchanged.`, true);
      this.draw();
      return;
    }
    const fresh = !this.ws;
    this._free();
    this.ws = ws;
    this.wsText = text;
    this._say(null);
    if (fresh || !this.cam) this.cam = initialCamera(this.cssW);
    this.diagnostics(true);
  }

  _free() {
    if (this.ws && typeof this.ws.free === 'function') { try { this.ws.free(); } catch { /* freed */ } }
    this.ws = null;
  }

  /**
   * The check's diagnostics on the pieces. The workspace runs check itself on its text (`diagnostics()`, contract v1), so
   * that is asked only when its text is new (`fresh`); the stub cannot check and is handed the page's report instead.
   */
  diagnostics(fresh = false) {
    if (!this.ws) return;
    try {
      if (typeof this.ws.set_report === 'function') {
        const r = this.app.report;
        if (r && this.app.reportText === this.wsText) this.ws.set_report(JSON.stringify({ diagnostics: r.diagnostics || [] }));
      } else if (fresh && typeof this.ws.diagnostics === 'function') {
        this.ws.diagnostics();
      }
    } catch (e) { console.warn('beatscript: blocks diagnostics', e); }
    this.draw();
  }

  /** The workspace changed the program: the editor gets its text, as an edit. */
  _commitText() {
    const text = this.ws.to_text();
    if (text === this.app.editor.text) return;
    this.wsText = text;
    this.app.editor.setText(text);
    this.app.onInput(text, {});
    // the check runs at once (not after the typing debounce) so the pieces show its diagnostics and an eval sees it
    this.app.runCheckNow();
    this.diagnostics(true);
  }

  _apply(fxRaw) {
    const fx = effectsOf(fxRaw);
    if (fx.textChanged) this._commitText();
    if (fx.cursor) this.canvas.style.cursor = fx.cursor; // default | grab | grabbing | pointer | text: CSS's own names
    if (fx.snapRejected) this._bump(fx.error);
    else if (fx.error && this.app.toast) this.app.toast(fx.error, 'warn');
    if (fx.edit) this._openField(fx.edit);
    if (fx.redraw || fx.textChanged || fx.snapRejected) this.draw();
    return fx;
  }

  _bump(why) {
    this.root.classList.remove('blk-rejected');
    void this.root.offsetWidth; // restart the animation
    this.root.classList.add('blk-rejected');
    if (this.app.toast) this.app.toast(why || 'That piece does not fit there.', 'info');
  }

  _say(text, error = false) {
    this.note.hidden = !text;
    this.note.textContent = text || '';
    this.note.classList.toggle('err', !!error);
  }

  // ---- drawing -----------------------------------------------------------------------------------------------------------------

  _resize() {
    const r = this.root.getBoundingClientRect();
    this.cssW = Math.max(1, r.width);
    this.cssH = Math.max(1, r.height);
    this.dpr = window.devicePixelRatio || 1;
    const b = backing(this.cssW, this.cssH, this.dpr);
    this.ratio = b.ratio;
    if (this.canvas.width !== b.w) this.canvas.width = b.w;
    if (this.canvas.height !== b.h) this.canvas.height = b.h;
    this.canvas.style.width = `${this.cssW}px`;
    this.canvas.style.height = `${this.cssH}px`;
    this.draw();
  }

  draw() {
    this.dirty = true;
    if (this.raf) return;
    this.raf = requestAnimationFrame(() => { this.raf = 0; if (this.dirty) this.paint(); });
  }

  /** layout() then draw. layout() also records what pointer() hit-tests against (docs/blocks.md), so _send runs it first when a redraw is due. */
  paint() {
    this.dirty = false;
    const c = this.ctx;
    if (!c || this.root.hidden) return;
    const cam = this.cam || initialCamera(this.cssW);
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, this.canvas.width, this.canvas.height);
    if (!this.ws) { this.ops = []; return; }
    let list;
    try { list = parsed(this.ws.layout(JSON.stringify(viewport(cam, this.cssW, this.cssH, this.ratio))), { ops: [] }); } catch (e) { console.warn('beatscript: blocks layout', e); list = { ops: [] }; }
    this.ops = list.ops || [];
    this.bounds = list.bounds || null;
    const s = this.ratio * cam.zoom;
    c.setTransform(s, 0, 0, s, -cam.x * s, -cam.y * s);
    this._dots(c, cam);
    for (const op of this.ops) this._op(c, op);
    this.root.dataset.ops = String(this.ops.length);
  }

  _dots(c, cam) {
    const g = 24;
    const x0 = Math.floor(cam.x / g) * g;
    const y0 = Math.floor(cam.y / g) * g;
    const x1 = cam.x + this.cssW / cam.zoom;
    const y1 = cam.y + this.cssH / cam.zoom;
    if ((x1 - x0) / g * ((y1 - y0) / g) > 6000) return;
    c.fillStyle = 'rgba(255,255,255,0.06)';
    for (let x = x0; x < x1; x += g) for (let y = y0; y < y1; y += g) c.fillRect(x, y, 1.5, 1.5);
  }

  _op(c, op) {
    c.save();
    if (op.alpha != null) c.globalAlpha = op.alpha;
    switch (op.op) {
      case 'path': {
        const p = new Path2D(op.d);
        if (op.shadow) { c.shadowColor = 'rgba(0,0,0,0.45)'; c.shadowBlur = 12; c.shadowOffsetY = 4; }
        if (op.fill) { c.fillStyle = op.fill; c.fill(p); }
        c.shadowColor = 'transparent';
        const sw = op.stroke_width ?? op.width ?? 1;
        if (op.stroke && sw > 0) { c.strokeStyle = op.stroke; c.lineWidth = sw; c.stroke(p); }
        break;
      }
      case 'text': {
        c.fillStyle = op.color || '#fff';
        const fam = op.mono ? 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace' : 'system-ui, -apple-system, Segoe UI, Roboto, sans-serif';
        c.font = `${op.italic ? 'italic ' : ''}${op.bold ? 700 : op.weight || 400} ${op.size || 12}px ${fam}`;
        c.textAlign = op.align || 'left';
        c.textBaseline = op.baseline || 'alphabetic';
        if (op.max_width) c.fillText(op.text, op.x, op.y, op.max_width); else c.fillText(op.text, op.x, op.y);
        break;
      }
      case 'cell': {
        const r = Math.min(3, op.w / 4); // docs/blocks.md: a rounded rectangle, radius 3
        c.beginPath();
        c.roundRect ? c.roundRect(op.x, op.y, op.w, op.h, r) : c.rect(op.x, op.y, op.w, op.h);
        c.fillStyle = op.on ? (op.color || '#ffd23f') : (op.beat ? 'rgba(0,0,0,0.32)' : 'rgba(0,0,0,0.22)');
        c.fill();
        if (op.accent) { c.strokeStyle = '#fff'; c.lineWidth = 1.5; c.stroke(); }
        if (op.playing) { c.strokeStyle = '#ffffff'; c.lineWidth = 2; c.stroke(); }
        break;
      }
      case 'highlight': {
        c.strokeStyle = op.color || '#ffd23f';
        c.lineWidth = 3; // docs/blocks.md: a stroke of `color`, 3 units wide
        if (op.kind === 'error' || op.kind === 'warning') c.setLineDash([5, 3]);
        if (op.d) c.stroke(new Path2D(op.d));
        else if (op.rect) {
          if (op.kind === 'snap') { c.fillStyle = op.color || '#fff'; c.fillRect(op.rect.x, op.rect.y, op.rect.w, op.rect.h); } else c.strokeRect(op.rect.x, op.rect.y, op.rect.w, op.rect.h);
        }
        break;
      }
      case 'rect': {
        c.fillStyle = op.fill || 'transparent';
        c.fillRect(op.x, op.y, op.w, op.h);
        break;
      }
      default: break; // an op this host does not know yet: skipped, never an error
    }
    c.restore();
  }

  // ---- input ----------------------------------------------------------------------------------------------------------------------

  _local(e) {
    const r = this.canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  _send(kind, e, p) {
    if (!this.ws) return { hit: false };
    if (this.dirty) this.paint();
    let raw;
    try { raw = this.ws.pointer(JSON.stringify(pointerOf(kind, this.cam, p.x, p.y, e))); } catch (err) { console.warn('beatscript: blocks pointer', err); return { hit: false }; }
    return this._apply(raw);
  }

  _wire() {
    const cv = this.canvas;
    this.tabs.code.addEventListener('click', () => this.setView('code').then(() => this.app.editor.ta.focus({ preventScroll: true })));
    this.tabs.blocks.addEventListener('click', () => this.setView('blocks'));
    this.zoomBox.addEventListener('click', (e) => {
      const b = e.target.closest('button');
      if (!b || !this.cam) return;
      const z = b.dataset.z;
      if (z === 'fit') this.cam = initialCamera(this.cssW);
      else this.cam = zoomAt(this.cam, this.cssW / 2, this.cssH / 2, z === 'in' ? 1.25 : 0.8);
      this.draw();
    });
    cv.addEventListener('pointerdown', (e) => {
      if (!this.ws) return;
      if (this.field) this._closeField(true);
      const p = this._local(e);
      cv.setPointerCapture(e.pointerId);
      this.pointers.set(e.pointerId, { ...p, start: p, touch: e.pointerType === 'touch', captured: false, panning: false });
      if (this.pointers.size === 2) {
        // a second finger: the first one's press is cancelled and the two pinch
        const [a, b] = [...this.pointers.values()];
        for (const [id, q] of this.pointers) if (q.captured) { this._send('cancel', { pointerId: id }, q); q.captured = false; }
        this.pinchFrom = { cam: { ...this.cam }, a: { x: a.x, y: a.y }, b: { x: b.x, y: b.y } };
        return;
      }
      if (this.pointers.size > 2) return;
      const fx = this._send('down', e, p);
      this.pointers.get(e.pointerId).captured = fx.hit;
      e.preventDefault();
    });
    cv.addEventListener('pointermove', (e) => {
      const q = this.pointers.get(e.pointerId);
      const p = this._local(e);
      if (!q) { if (e.pointerType === 'mouse' && this.ws) this._send('move', e, p); return; }
      const last = { x: q.x, y: q.y };
      q.x = p.x; q.y = p.y;
      if (this.pinchFrom && this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()];
        this.cam = pinch(this.pinchFrom.cam, this.pinchFrom.a, this.pinchFrom.b, { x: a.x, y: a.y }, { x: b.x, y: b.y });
        this.draw();
        return;
      }
      if (q.captured) { this._send('move', e, p); return; }
      // nothing under the press: the camera follows the drag
      if (!q.panning && isDrag(p.x - q.start.x, p.y - q.start.y, q.touch)) q.panning = true;
      if (q.panning) { this.cam = panBy(this.cam, p.x - last.x, p.y - last.y); this.canvas.style.cursor = 'grabbing'; this.draw(); }
    });
    const end = (kind) => (e) => {
      const q = this.pointers.get(e.pointerId);
      if (!q) return;
      this.pointers.delete(e.pointerId);
      if (this.pinchFrom) { if (this.pointers.size < 2) this.pinchFrom = null; return; }
      if (q.captured) this._send(kind, e, this._local(e));
      else if (q.panning) this.canvas.style.cursor = '';
    };
    cv.addEventListener('pointerup', end('up'));
    cv.addEventListener('pointercancel', end('cancel'));
    cv.addEventListener('wheel', (e) => {
      if (!this.cam) return;
      e.preventDefault();
      const p = this._local(e);
      this.cam = wheel(this.cam, { deltaX: e.deltaX, deltaY: e.deltaY, deltaMode: e.deltaMode, ctrlKey: e.ctrlKey, metaKey: e.metaKey, shiftKey: e.shiftKey, cx: p.x, cy: p.y });
      this.draw();
    }, { passive: false });
    // Safari's own pinch on a trackpad
    cv.addEventListener('gesturestart', (e) => e.preventDefault());
    cv.addEventListener('keydown', (e) => this._key(e));
    // a field's Cmd/Ctrl+Enter and Esc are seen first (window capture runs before the page's document capture handler):
    // the field is committed, then the page evaluates the text that has it
    window.addEventListener('keydown', (e) => {
      if (!this.field || !this.field.el.contains(e.target)) return;
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key === 'Enter') this._closeField(true);
      else if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); this._closeField(false); this.canvas.focus({ preventScroll: true }); }
    }, { capture: true });
    if (typeof ResizeObserver !== 'undefined') new ResizeObserver(() => { if (!this.root.hidden) this._resize(); }).observe(this.root);
    // a page moved to a screen with another pixel ratio
    window.addEventListener('resize', () => { if (!this.root.hidden) this._resize(); });
    this.app.on((type) => {
      if (type === 'check' || type === 'program') this.sync();
    });
  }

  _key(e) {
    if (!this.ws) return;
    const mod = e.metaKey || e.ctrlKey;
    const k = e.key.toLowerCase();
    if (mod && k === 'z') {
      e.preventDefault();
      this._apply(e.shiftKey ? this.ws.redo() : this.ws.undo());
    } else if (mod && k === 'y') {
      e.preventDefault();
      this._apply(this.ws.redo());
    } else if (mod && (k === '=' || k === '+' || k === '-')) {
      e.preventDefault();
      this.cam = zoomAt(this.cam, this.cssW / 2, this.cssH / 2, k === '-' ? 0.8 : 1.25);
      this.draw();
    } else if (!mod && e.key.startsWith('Arrow')) {
      e.preventDefault();
      const d = 40;
      this.cam = panBy(this.cam, e.key === 'ArrowLeft' ? d : e.key === 'ArrowRight' ? -d : 0, e.key === 'ArrowUp' ? d : e.key === 'ArrowDown' ? -d : 0);
      this.draw();
    }
  }

  // ---- the field editor ------------------------------------------------------------------------------------------------------------

  _openField(edit) {
    this._closeField(false);
    const r = edit.rect ? rectToCss(this.cam, edit.rect) : { x: 16, y: 16, w: 240, h: 28 };
    let el;
    if (edit.kind === 'select' && edit.options.length) {
      el = h('select', { class: 'blk-field', 'aria-label': edit.label || 'value' });
      for (const o of edit.options) {
        const v = typeof o === 'string' ? o : o.value;
        const opt = h('option', { value: v }, typeof o === 'string' ? o : (o.label || o.value));
        if (String(v) === String(edit.value)) opt.selected = true;
        el.append(opt);
      }
      el.addEventListener('change', () => this._closeField(true));
    } else {
      el = h('input', { class: 'blk-field', type: edit.kind === 'number' ? 'number' : 'text', 'aria-label': edit.label || 'value', spellcheck: 'false', autocapitalize: 'off', autocomplete: 'off' });
      if (edit.kind === 'number') { if (edit.min != null) el.min = String(edit.min); if (edit.max != null) el.max = String(edit.max); if (edit.step != null) el.step = String(edit.step); el.inputMode = 'decimal'; }
      el.value = edit.value == null ? '' : String(edit.value);
      el.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !(e.metaKey || e.ctrlKey)) { e.preventDefault(); this._closeField(true); this.canvas.focus({ preventScroll: true }); }
      });
    }
    el.addEventListener('blur', () => { if (this.field && this.field.el === el) this._closeField(true); });
    const minH = 30; // a finger-sized field even when the piece is drawn small
    el.style.left = `${Math.max(0, r.x)}px`;
    el.style.top = `${Math.max(0, r.y + Math.min(0, (r.h - minH) / 2))}px`;
    el.style.width = `${Math.max(80, Math.min(r.w, this.cssW - r.x - 8))}px`;
    el.style.height = `${Math.max(minH, r.h)}px`;
    el.style.fontSize = `${Math.max(16, Math.min(18, r.h * 0.55))}px`; // 16px or more: iOS does not zoom the page into it
    this.root.append(el);
    this.field = { el, pieceId: edit.piece_id, initial: el.value };
    el.focus({ preventScroll: true });
    if (el.select) el.select();
  }

  _closeField(commit) {
    const f = this.field;
    if (!f) return;
    this.field = null;
    const v = f.el.value;
    f.el.remove();
    if (commit && this.ws && v !== f.initial) {
      try { this._apply(this.ws.edit_field(f.pieceId, v)); } catch (e) { console.warn('beatscript: blocks field', e); }
    }
  }

  // ---- for the tests and the MCP report -----------------------------------------------------------------------------------------

  /** The last display list with the camera, so a test can find a piece and the CSS point over it. */
  debug() {
    const r = this.canvas.getBoundingClientRect();
    return { view: this.view, pkg: this.pkg && this.pkg.kind, cam: this.cam, canvas: { x: r.x, y: r.y, w: r.width, h: r.height }, ops: this.ops, text: this.wsText, error: this.note.hidden ? null : this.note.textContent };
  }

  /** The CSS client point over a world point (tests). */
  clientOf(wx, wy) {
    const r = this.canvas.getBoundingClientRect();
    const p = { x: (wx - this.cam.x) * this.cam.zoom, y: (wy - this.cam.y) * this.cam.zoom };
    return { x: r.x + p.x, y: r.y + p.y };
  }
}

