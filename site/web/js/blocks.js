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
import { MobileBlocks } from './blocks-mobile.js';
import { layoutChoice, backLabel, sheetCamera, historyKey, withoutHeader, onHiddenHeader, fieldParam } from './blocks-mobile-model.js';
import { prefGet, prefSet } from './prefs.js';
import {
  viewOf, initialCamera, touchTablet, paletteTabs, toWorld, rectToCss, touchIntent, zoomAt, panBy, pinch, viewport, backing, wheel, parsed, effectsOf, diagsOf, pointerOf, isDrag,
  MENU_LABELS, LONG_PRESS_MS, isStill, playStep, cameraFor, pieceForDiag, fitCamera, paletteBounds, firstPiece, reveal, cellLabel, focusCamera, crumbBack,
  followSpans, followCamera, easeCamera, FOLLOW_PAUSE_SECS, FOLLOW_EASE_SECS, focusTweenFrom, FOCUS_EASE_SECS, singleFlight,
} from './blocks-model.js';

import {
  THEMES, THEME_IDS, themeOf, soundOn, landFx, spring, landed, pieceAt, sparks, sparkNow, phoneLike, soundFor, comboNext, sectionName,
  MAX_PARTICLES, MAX_PARTICLES_PHONE, MAX_LANDINGS, neon,
} from './blocks-theme.js';
import { skinPath, skinText, skinCell, skinHighlight, skinDots, drawHud, drawCombo } from './blocks-skin.js';

const PKG = '../blocks/pkg/beatscript_blocks.js';
const STUB = '../blocks/stub/beatscript_blocks.js';
/** Said once per browser, on the first Blocks edit of a text that was not in the formatter's layout. */
export const FORMAT_NOTE = 'Blocks writes the program in its standard layout, so this edit also tidied the spacing. The program is the same; undo puts the old text back.';

/**
 * The workspace package: the built one, else the stub. {mod, kind: 'wasm'|'stub'}. One load per instance however many ask
 * at once (singleFlight): boot and the Code | Blocks switch both ask, and two overlapping inits of one module break it.
 */
export function loadBlocks({ stub = false, fresh = 0 } = {}) {
  return loadShared({ stub, fresh });
}

const loadShared = singleFlight(loadOnce, ({ stub, fresh }) => `${stub ? 'stub' : 'pkg'}:${fresh}`);

async function loadOnce({ stub, fresh }) {
  // fresh: a new instance of the module (its own wasm memory), after the last one trapped (BlocksView._trapped)
  const q = fresh ? `?instance=${fresh}` : '';
  if (!stub) {
    try {
      const mod = await import(PKG + q);
      await mod.default();
      return { mod, kind: 'wasm' };
    } catch (e) {
      console.info('beatscript: the blocks package is not built here; using its stand-in', e && e.message);
    }
  }
  const mod = await import(STUB + q);
  await mod.default();
  return { mod, kind: 'stub' };
}

export class BlocksView {
  /** app: the page (app.js). root: the .blk element. tabs: the Code | Blocks | Timeline buttons {code, blocks, timeline?}.
   *  timeline: the read-only Timeline view (timeline.js), shown and hidden by this switch, or null. */
  constructor(app, root, tabs, timeline = null) {
    this.app = app;
    this.root = root;
    this.tabs = tabs;
    this.timeline = timeline;
    // ?view=blocks (or ?view=timeline) opens that view for this load (a link to show a program as pieces, or its timeline); it
    // is not stored: the toggle's choice is
    const asked = /(?:^|[?&])view=(blocks|timeline)(?:&|$)/.exec(location.search);
    this.view = asked ? asked[1] : viewOf(prefGet('editorView', 'code'));
    if (this.view === 'timeline' && !timeline) this.view = 'code';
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
    // for the layout probe (site/test/layout-probe.mjs): the palette's pieces against its pane, and the program's first piece
    window.__blkBounds = () => (this.root.hidden || this.mobile ? [] : paletteBounds(this.ops, this.cam));
    window.__blkStack = () => {
      if (this.mobile) {
        // the list: its first row against the list's own box
        const lr = this.mob.list.getBoundingClientRect();
        const row = this.mob.list.querySelector('.blk-row');
        const rr = row && row.getBoundingClientRect();
        return this.root.hidden && this.mob.el.hidden ? null : { top: rr ? rr.top - lr.top : 0, left: rr ? rr.left - lr.left : 0, width: lr.width, height: lr.height };
      }
      const f = this.root.hidden ? null : firstPiece(this.pieces, this.cam);
      return f && { ...f, width: this.cssW, height: this.cssH };
    };
    this.field = null; // the open field editor {el, pieceId}
    this.menu = null; // the open long-press menu {el, pieceId}
    this.pieces = []; // the last layout's piece boxes (docs/blocks.md PieceBox)
    this.playhead = -1; // the step sent with set_playhead (-1: stopped)
    this.focus = null; // the piece the view is focused on (a tap on a nested piece), from the last layout
    this.crumbs = []; // the breadcrumb back out of it
    this.camHome = null; // the camera before the view focused, put back when it comes out
    this.refocus = false; // the focus changed: fit the camera at the next paint
    // follow (the hdr's follow button): what sounds is lit and kept in view; a manual pan, zoom or focus pauses it
    this.followKey = null; // the last (step, spans) handed to the workspace
    this.followState = null; // its FollowState
    this.followSec = null; // the playing section (FollowState.active[0])
    this.followPause = null; // {until, sec}: paused until then, or until another section plays
    this.camAnim = null; // {from, to, t0}: the camera easing to a follow target
    this.raf = 0;
    this.canvas = h('canvas', { class: 'blk-canvas', tabindex: '0', role: 'application', 'aria-label': 'The program as blocks. Drag a piece to move it; tap a drum step to switch it, a note step to choose its note; tap a piece inside another to zoom into it (Escape goes back out); the triangle on a block folds it.', 'aria-describedby': 'blk-help' });
    this.note = h('div', { class: 'blk-note', role: 'status', hidden: true });
    this.zoomBox = h('div', { class: 'blk-zoom' },
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'in', title: 'Zoom in', 'aria-label': 'Zoom in' }, '+'),
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'out', title: 'Zoom out', 'aria-label': 'Zoom out' }, '−'),
      h('button', { type: 'button', class: 'tb tb-sm', 'data-z': 'fit', title: 'Back to the start', 'aria-label': 'Back to the start' }, '⌂'));
    // in a focus: the way back out, top left under the breadcrumb (the trash's old X is gone), clicks and Escape do the same
    this.backBtn = h('button', { type: 'button', class: 'tb blk-back', hidden: true, title: 'Back out one level (Escape)' }, '← all blocks');
    this.backBtn.addEventListener('click', () => this._exitFocus());
    root.append(this.canvas, this.note, this.zoomBox, this.backBtn);
    this.ctx = this.canvas.getContext('2d');
    // a phone gets the vertical list and a bottom sheet (docs/blocks-mobile.md); wider pages keep the canvas
    this.mobile = layoutChoice(location.search, window.innerWidth) === 'list';
    this.mob = new MobileBlocks(this);
    this.mob.mount();
    this._themeInit();
    this._wire();
  }

  /** The page changed between a phone's width and a wider one (a rotation, a resize): the list and the canvas swap. */
  _modeSync() {
    const m = layoutChoice(location.search, window.innerWidth) === 'list';
    if (m === this.mobile) return;
    this.mob.closeSheet();
    this.mob.closeAdd();
    this.mobile = m;
    this._placeStyle();
    this._chrome();
    this._tabsState();
    this.mob.sig = '';
    if (this.ws) { this.fit = true; this.draw(); }
  }

  /** The workspace's chrome for this layout: no palette or trash in the list's sheet (add is the list's own), the trash only on the canvas. */
  _chrome() {
    const ws = this.ws;
    if (!ws) return;
    const trash = !this.mobile && this.focus == null;
    const tabs = this._paletteTabs();
    try {
      if (typeof ws.set_palette === 'function') ws.set_palette(!this.mobile);
      if (typeof ws.set_trash === 'function') ws.set_trash(trash);
      if (typeof ws.set_palette_tabs === 'function') ws.set_palette_tabs(tabs);
    } catch (err) {
      // an older package lacks a setter (the typeof checks above): a throw here is the workspace trapping, so start it again now
      console.warn('beatscript: blocks chrome', err);
      this._trapped(err);
    }
    this._trash = trash;
    this._tabs = tabs;
  }

  /** Back out one level of a focus: the breadcrumb's last-but-one, or the program (what Escape and a tap on empty canvas do). */
  _exitFocus() {
    if (this.focus == null || !this.ws || typeof this.ws.set_focus !== 'function') return false;
    const back = crumbBack(this.crumbs);
    this._manual();
    try { this._apply(this.ws.set_focus(back == null ? 0 : back)); } catch (err) { console.warn('beatscript: blocks focus', err); this._trapped(err); }
    return true;
  }

  /** The back control shows in a focus, saying where it goes, top left under the breadcrumb bar and right of the palette. */
  _backChip() {
    const b = this.backBtn;
    // the host's own bar (zoom and style) sits under the breadcrumb bar while it is there, so it never covers its crumbs; the
    // style menu opens under the bar (the bar is 44 px tall on a touch screen, 30 with a mouse)
    if (!this.mobile && this.cam) {
      const bar = this.focus != null || (this.crumbs && this.crumbs.length) ? Math.round(40 * this.cam.zoom) : 0;
      const top = bar ? bar + 8 : 10;
      const menuTop = top + (this.zoomBox.offsetHeight || 30) + 6;
      if (this._zoomTop !== top || this._menuTop !== menuTop) {
        this._zoomTop = top;
        this._menuTop = menuTop;
        this.zoomBox.style.top = `${top}px`;
        if (this.styleMenu) this.styleMenu.style.top = `${menuTop}px`;
      }
    }
    const on = this.focus != null && !this.mobile && !!this.cam;
    if (b.hidden === on) b.hidden = !on;
    if (!on) return;
    const t = `← ${backLabel(this.crumbs)}`;
    if (b.textContent !== t) b.textContent = t;
    const pp = this.palettePanel;
    const left = pp && pp.w > 0 ? (pp.x + pp.w - this.cam.x) * this.cam.zoom + 10 : 10;
    b.style.left = `${Math.max(10, Math.round(left))}px`;
    b.style.top = `${Math.round(40 * this.cam.zoom) + 10}px`;
  }

  _placeStyle() {
    if (!this.styleBtn) return;
    // the list's header has room for the labelled button; on the canvas it is the last glyph of the zoom bar (+ − ⌂ ◐)
    if (this.mobile) { this.mob.head.append(this.styleBtn); this.mob.el.append(this.styleMenu); this.styleMenu.style.top = ''; this._menuTop = null; }
    else { this.zoomBox.append(this.styleBtn); this.root.append(this.styleMenu); }
  }

  // ---- the look: themes, the landing effect (blocks-theme.js, blocks-skin.js) -----------------------------------------------------

  _themeInit() {
    this.themeId = themeOf(prefGet('blocksTheme', null), location.search);
    this.soundOn = soundOn(prefGet('blocksSound', ''));
    this.settled = []; // the last layout nobody was dragging: what a landing is measured against
    this.landNext = null; // set when the text changed (a drop, an edit, an eval): the next layout's new pieces land
    this.lands = []; // {rect, t0, row, amp, kind: 'piece'|'cell', key}
    this.lit = null; // the keys the playhead is on now (null before the first layout)
    this.cellOn = null;
    this.sparkList = [];
    this.rings = [];
    this.springs = new Map(); // piece id -> {h, hv, p, pv, ht, pt}: hover (C) and press feedback
    this.hoverId = 0;
    this.pressId = 0;
    this.last = 0; // performance.now() of the last paint, seconds
    this.beatT = -9;
    this.beatN = -1;
    this.hud = { bar: 0, section: '', combo: 0 };
    this.comboT = -9;
    this.dragBase = null; // the piece ids in the layout before a drag began: the dragged copies are the ids not in it
    this.tilt = { x: 0, v: 0 };
    this.vx = 0;
    this.lastSoundT = 0;
    this.pieceRect = new Map();
    this.root.dataset.theme = this.themeId;
    this._buildPicker();
    this._placeStyle();
    this._themeAttr();
  }

  _themeAttr() {
    for (const e of [this.mob.el, this.mob.sheetHd, this.mob.addSheet]) e.dataset.theme = this.themeId;
  }

  _reduced() {
    return !!(this.app.reduced || (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches));
  }

  _phone() {
    return phoneLike(this.cssW, this._coarse());
  }

  _coarse() {
    return typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  }

  /** A touch tablet: a finger on the canvas (not the phone's list). Its canvas starts zoomed in (TOUCH_ZOOM). */
  _touchTablet() {
    return touchTablet(this._coarse(), this.mobile ? 'list' : 'canvas');
  }

  /** A touch tablet held upright: the palette is its tabs (blocks-model.js paletteTabs), not a panel 40% of the width. */
  _paletteTabs() {
    return paletteTabs(this._coarse(), this.mobile ? 'list' : 'canvas', window.innerWidth, window.innerHeight);
  }

  /** The ⌂ camera: the program's start, at the starting zoom of this screen (blocks-model.js initialCamera). */
  _home(cssW) {
    return initialCamera(cssW, { touch: this._touchTablet() });
  }

  /** Choose a look. `remember` stores it (a viewer's choice, per browser); the ?blocks-theme= of one load is not stored. */
  setTheme(id, { remember = true } = {}) {
    if (!THEMES[id]) return;
    this.themeId = id;
    this.root.dataset.theme = id;
    this._themeAttr();
    if (remember) prefSet('blocksTheme', id);
    this.lands = []; this.sparkList = []; this.rings = []; this.lit = null; this.cellOn = null;
    for (const b of this.styleMenu.querySelectorAll('[role=radio]')) b.setAttribute('aria-checked', String(b.dataset.theme === id));
    this.draw();
  }

  setSound(on) {
    this.soundOn = !!on;
    prefSet('blocksSound', on ? '1' : '0');
    this.soundBox.setAttribute('aria-checked', String(!!on));
    if (on) this._blip('land', true);
  }

  _buildPicker() {
    const menu = h('div', { class: 'blk-stylemenu', role: 'radiogroup', 'aria-label': 'Blocks style', hidden: true });
    for (const id of THEME_IDS) {
      const t = THEMES[id];
      menu.append(h('button', { type: 'button', class: 'blk-style-opt', role: 'radio', 'aria-checked': String(id === this.themeId), 'data-theme': id },
        h('span', { class: 'blk-sw', 'aria-hidden': 'true' }, ...t.swatch.map((c) => { const i = h('i', {}); i.style.background = c; return i; })), // the CSSOM, not a style attribute: the page's CSP has no 'unsafe-inline' for styles
        h('span', { class: 'blk-style-txt' }, h('b', {}, t.name), h('small', {}, t.blurb))));
    }
    this.soundBox = h('button', { type: 'button', class: 'blk-style-opt blk-style-snd', role: 'switch', 'aria-checked': String(this.soundOn) },
      h('span', { class: 'blk-sw', 'aria-hidden': 'true' }, h('i', { class: 'snd' })),
      h('span', { class: 'blk-style-txt' }, h('b', {}, 'Sounds'), h('small', {}, 'A click or blip when a piece lands. Off until you switch it on.')));
    menu.append(this.soundBox);
    this.styleMenu = menu;
    this.styleBtn = h('button', { type: 'button', class: 'tb tb-sm blk-style', 'aria-haspopup': 'true', 'aria-expanded': 'false', title: 'Style: how the pieces look and land', 'aria-label': 'Style' },
      h('span', { class: 'gl-ic', 'aria-hidden': 'true' }, '◐'), h('span', { class: 'lbl' }, 'Style'));
    this.root.append(menu); // the button: _placeStyle
    const close = () => { menu.hidden = true; this.styleBtn.setAttribute('aria-expanded', 'false'); };
    this.styleBtn.addEventListener('click', () => { menu.hidden = !menu.hidden; this.styleBtn.setAttribute('aria-expanded', String(!menu.hidden)); });
    menu.addEventListener('click', (e) => {
      const b = e.target.closest('button');
      if (!b) return;
      if (b === this.soundBox) this.setSound(!this.soundOn);
      else { this.setTheme(b.dataset.theme); close(); }
    });
    document.addEventListener('pointerdown', (e) => { if (!menu.hidden && !menu.contains(e.target) && !this.styleBtn.contains(e.target)) close(); }, true);
    menu.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); this.styleBtn.focus(); } });
  }

  /** A short synthesised click or blip for a landing (the theme's recipe), only when sounds are on; at most one per 40 ms. */
  _blip(kind, force = false) {
    const rows = soundFor(this.themeId, kind, this.soundOn || force);
    if (!rows.length) return;
    const now = performance.now();
    if (now - this.lastSoundT < 40) return;
    this.lastSoundT = now;
    try {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      const ac = this.ac || (this.ac = new AC());
      if (ac.state === 'suspended') ac.resume();
      const t0 = ac.currentTime;
      for (const r of rows) {
        const at = t0 + (r.at || 0);
        const g = ac.createGain();
        g.gain.setValueAtTime(r.g, at);
        g.gain.exponentialRampToValueAtTime(0.0001, at + r.d);
        let src;
        if (r.t === 'noise') {
          const n = Math.max(1, Math.floor(ac.sampleRate * r.d));
          const buf = ac.createBuffer(1, n, ac.sampleRate);
          const ch = buf.getChannelData(0);
          for (let i = 0; i < n; i++) ch[i] = Math.random() * 2 - 1;
          src = ac.createBufferSource();
          src.buffer = buf;
          const f = ac.createBiquadFilter();
          f.type = 'highpass'; f.frequency.value = r.hp || 1000;
          src.connect(f); f.connect(g);
        } else {
          src = ac.createOscillator();
          src.type = r.t;
          src.frequency.setValueAtTime(r.f0, at);
          src.frequency.exponentialRampToValueAtTime(Math.max(20, r.f1), at + r.d);
          src.connect(g);
        }
        g.connect(ac.destination);
        src.start(at);
        src.stop(at + r.d + 0.02);
      }
    } catch { /* no audio here */ }
  }

  get shown() {
    return this.view === 'blocks';
  }

  /** Apply the stored view (at boot). */
  async init() {
    this._modeSync();
    this._tabsState();
    if (this.shown) await this.show(false);
  }

  async setView(view, { remember = true } = {}) {
    view = viewOf(view);
    if (view === 'timeline' && !this.timeline) view = 'code';
    if (remember) prefSet('editorView', view);
    if (view === this.view && (view === 'code' || this.ws)) return;
    this.view = view;
    this._tabsState();
    if (view === 'blocks') await this.show(true);
    else this.hide();
  }

  _tabsState() {
    const blocks = this.shown;
    const tl = this.view === 'timeline';
    this.tabs.code.setAttribute('aria-pressed', String(!blocks && !tl));
    this.tabs.blocks.setAttribute('aria-pressed', String(blocks));
    if (this.tabs.timeline) this.tabs.timeline.setAttribute('aria-pressed', String(tl));
    if (this.timeline) this.timeline.setShown(tl);
    document.documentElement.classList.toggle('view-blocks', blocks);
    this.root.hidden = !blocks;
    this.root.classList.toggle('mob', this.mobile);
    this.mob.setShown(blocks && this.mobile);
  }

  async show(focus) {
    if (!this.pkg) {
      // the package is several MB of wasm: on a tablet it takes seconds the first time, so say so rather than show an empty canvas
      this._say('Loading blocks…');
      try {
        const stub = /(?:^|[?&])blocks=stub(?:&|$)/.test(location.search);
        this.pkg = await loadBlocks({ stub });
      } catch (e) {
        console.warn('beatscript: blocks did not load', e);
        this._say('Blocks could not load in this browser. The code editor has the whole program.');
        return;
      }
      this._say('');
      this.root.dataset.pkg = this.pkg.kind;
      this._fillCatalogue();
    }
    if (!this.shown) return; // toggled back while it loaded
    this._modeSync(); // the page's width may not have been settled when the view was built
    this._resize();
    this.sync(true);
    if (focus) this.canvas.focus({ preventScroll: true });
  }

  /** The pickers' sets only this page knows (the engine's voices and kits as the server or the wasm lists them): the crate's catalogue API. */
  async _fillCatalogue() {
    const mod = this.pkg && this.pkg.mod;
    if (!mod || typeof mod.set_catalogue !== 'function' || !this.app.api || typeof this.app.api.instruments !== 'function') return;
    try {
      const i = await this.app.api.instruments();
      const set = {};
      if (Array.isArray(i && i.voices) && i.voices.length) set.voices = i.voices;
      if (Array.isArray(i && i.kits) && i.kits.length) set.kits = i.kits;
      if (Object.keys(set).length) mod.set_catalogue(JSON.stringify(set));
    } catch (e) { console.info('beatscript: blocks catalogue', e && e.message); }
  }

  hide() {
    this._closeField(false);
    this._closeMenu();
    this.root.hidden = true;
  }

  // ---- the text -------------------------------------------------------------------------------------------------------------

  /** Read the editor's text into the workspace when it is not the text the workspace has (or always, with force). */
  sync(force = false) {
    if (!this.shown || !this.pkg) return;
    const text = this.app.editor.text;
    if (!force && this.ws && text === this.wsText) { this.diagnostics(); return; }
    this._closeField(false);
    this._closeMenu();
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
    this._chrome();
    if (!fresh && !force) this.landNext = this.landNext || {}; // a text changed elsewhere (an eval, an MCP call): what it added lands
    // an edit writes the workspace's printing (the formatter's text): when that differs from what was read, the first edit
    // also reformats the program, and the page says so once (FORMAT_NOTE)
    try { this.wsCanonical = ws.to_text() === text; } catch { this.wsCanonical = true; }
    this._say(null);
    if (this.playhead >= 0 && typeof ws.set_playhead === 'function') { try { ws.set_playhead(this.playhead); } catch { /* an older package */ } }
    if (fresh || !this.cam) { this.cam = this._home(this.cssW); this.fit = true; }
    this.followKey = null;
    this.followState = null;
    this.camAnim = null;
    // a new workspace starts on the whole program (its piece ids are new)
    // (the camera before the focus comes back, unless a refit was asked for: another track, the ⌂ button)
    if (this.focus != null) { this.focus = null; this.crumbs = []; this.root.dataset.focus = ''; if (this.camHome && !this.fit) this.cam = this.camHome; this.camHome = null; }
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
    } catch (e) { console.warn('beatscript: blocks diagnostics', e); this._trapped(e); }
    this.draw();
  }

  /** The workspace changed the program: the editor gets its text, as an edit. */
  _commitText() {
    const text = this.ws.to_text();
    if (text === this.app.editor.text) return;
    if (this.wsCanonical === false) {
      this.wsCanonical = true;
      if (prefGet('blocksFormatNoted', '') !== '1') {
        prefSet('blocksFormatNoted', '1');
        if (this.app.toast) this.app.toast(FORMAT_NOTE, 'info');
      }
    }
    this.wsText = text;
    this._landHint();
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
    if (fx.menu) this._openMenu(fx.menu);
    if (fx.clipboard != null) this._copy(fx.clipboard);
    if (fx.focusChanged) this.refocus = true;
    if (fx.info) this._say(fx.info);
    if (fx.reveal) { this._manual(); this.cam = reveal(this.cam, fx.reveal, this.cssW, this.cssH); } // a followed link: the user's look
    if (fx.redraw || fx.textChanged || fx.snapRejected || fx.focusChanged) this.draw();
    return fx;
  }

  _bump(why) {
    this.root.classList.remove('blk-rejected');
    void this.root.offsetWidth; // restart the animation
    this.root.classList.add('blk-rejected');
    if (this.app.toast) this.app.toast(why || 'That piece does not fit there.', 'info');
  }

  /**
   * A call into the workspace trapped (a panic in the package: WebAssembly.RuntimeError "unreachable"), or failed because an
   * earlier one did (wasm-bindgen's "recursive use of an object": the trap left its borrow held). Every later call would fail
   * the same way and the canvas would stay empty until a reload, so start again: a fresh instance of the package, the
   * workspace read again from the editor's text (which the trap never touched). Twice at most per page; then say so.
   * Returns whether the error was one of these.
   */
  _trapped(err) {
    const msg = String((err && err.message) || err || '');
    const trap = (typeof WebAssembly !== 'undefined' && err instanceof WebAssembly.RuntimeError) || /recursive use of an object|unreachable/i.test(msg);
    if (!trap || !this.pkg) return false;
    if (this._recovering) return true;
    this._recovering = true;
    this.ws = null; // not freed: freeing a trapped workspace fails the same way
    this.wsText = null;
    const n = (this._restarts = (this._restarts || 0) + 1);
    const kind = this.pkg.kind;
    setTimeout(async () => {
      try {
        if (n > 2) {
          this._say('Blocks stopped working on this program. The code editor has the whole program; reload the page to try Blocks again.', true);
          return;
        }
        console.warn(`beatscript: the blocks workspace stopped (${msg.slice(0, 80)}); starting it again from the text`);
        this.pkg = await loadBlocks({ stub: kind === 'stub', fresh: n });
        this._fillCatalogue();
        this.sync(true);
      } catch (e) {
        console.warn('beatscript: blocks restart', e);
        this._say('Blocks stopped working. The code editor has the whole program; reload the page to try Blocks again.', true);
      } finally { this._recovering = false; }
    }, 0);
    return true;
  }

  _say(text, error = false) {
    this.note.hidden = !text;
    this.note.textContent = text || '';
    this.note.classList.toggle('err', !!error);
  }

  // ---- drawing -----------------------------------------------------------------------------------------------------------------

  _resize() {
    if (this.mobile && !this.mob.sheetOpen) return; // the canvas is off screen until a piece is opened in the sheet
    const r = this.root.getBoundingClientRect();
    // a narrow page that changed width starts over from the fitted camera (the ⌂ button's), so the program stays in view
    if (this.cam && this.cssW && Math.abs(r.width - this.cssW) > 1 && window.innerWidth < 760) { if (this.focus != null) this.refocus = true; else { this.cam = this._home(r.width); this.fit = true; } }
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
    if (this.camAnim) {
      const t = (performance.now() / 1000 - this.camAnim.t0) / (this.camAnim.dur || FOLLOW_EASE_SECS);
      this.cam = easeCamera(this.camAnim.from, this.camAnim.to, t);
      if (t >= 1) this.camAnim = null; else this.draw();
    }
    const cam = this.cam || this._home(this.cssW);
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, this.canvas.width, this.canvas.height);
    if (!this.ws) { this.ops = []; return; }
    let list;
    try { list = parsed(this.ws.layout(JSON.stringify(viewport(cam, this.cssW, this.cssH, this.ratio))), { ops: [] }); } catch (e) { console.warn('beatscript: blocks layout', e); this._trapped(e); list = { ops: [] }; }
    // the #! header lines are not blocks: they stay in the text and the CID, and the code view shows them. The workspace's hat
    // and its lines leave the display list; a press where they were pans (blocks-mobile-model.js withoutHeader)
    const wh = withoutHeader(list);
    list = wh.list;
    this.headerArea = wh.area;
    this.layoutList = list;
    const prevPieces = this.pieces, prevFocus = this.focus; // the layout before: where a focus tween starts from
    this.ops = list.ops || [];
    this.bounds = list.bounds || null;
    this.pieces = Array.isArray(list.pieces) ? list.pieces : [];
    this.focus = list.focus == null ? null : list.focus;
    this.crumbs = Array.isArray(list.crumbs) ? list.crumbs : [];
    this.palettePanel = list.palette_panel || null;
    this.nav = { back: !!list.can_back, forward: !!list.can_forward }; // the history of views visited (view state: never the text)
    const tabs = this._paletteTabs();
    if (!!this._trash !== (!this.mobile && this.focus == null) || this._tabs !== tabs) {
      // the trash comes and goes with a focus; the palette's tabs with a tablet's turn (upright: tabs, sideways: the panel).
      // A turn lays the palette out anew, so the view starts over beside it: the ⌂ camera, or the focus fitted again.
      const turned = this._tabs !== tabs;
      this._chrome();
      if (turned) { if (this.focus != null) this.refocus = true; else { this.cam = this._home(this.cssW); this.fit = true; } this.draw(); return; }
    }
    this._backChip();
    if (this.mobile) {
      if (this.mob.sheetOpen) this.mob.afterLayout();
      else { this.refocus = false; this.mob.render(list); return; } // the list is the view: nothing is drawn on the canvas
    }
    if (this.refocus) {
      // into a piece: zoom to fit it, capped (the camera before is kept); back out: that camera again. Either way the
      // camera eases there from where the piece was on screen, unless the user prefers reduced motion
      this.refocus = false;
      this._closeField(false);
      this._closeMenu();
      let cam2 = null;
      if (this.focus != null) {
        if (!this.camHome) this.camHome = { ...cam };
        cam2 = this.mobile ? sheetCamera(list, this.cssW, this.cssH) : focusCamera(list, this.cssW, this.cssH, this.camHome.zoom, this._tabs);
        this.focusZoom = cam2 ? cam2.zoom : 0;
        if (this.mobile && cam2) this.mob.fit(list.bounds, cam2.zoom);
      } else if (this.camHome) {
        cam2 = this.camHome;
        this.camHome = null;
      }
      this.root.dataset.focus = this.focus == null ? '' : String(this.focus);
      if (cam2) {
        const from = this.app.reduced ? null : focusTweenFrom(prevPieces, list, prevFocus, cam);
        if (from) { this.cam = from; this.camAnim = { from, to: cam2, t0: performance.now() / 1000, dur: FOCUS_EASE_SECS }; } else this.cam = cam2;
        this.paint();
        return;
      }
    }
    if (this.fit) {
      // a starting camera: on a phone, the program just right of the folded palette (the crate starts it at x 374)
      this.fit = false;
      let cam2 = fitCamera(cam, list, this.cssW, this._tabs);
      // with the header gone the program starts lower: a camera at the start moves down by what the hat took, so no empty
      // band (once: a camera already moved, by this or by hand, stays)
      const drop = this.headerArea && list.bounds ? list.bounds.y - this.headerArea.y : 0;
      const home = this._home(this.cssW);
      if (drop > 0 && Math.abs(cam2.y - home.y) < 0.5) cam2 = { ...cam2, y: home.y + drop };
      if (cam2 !== cam) { this.cam = cam2; this.paint(); return; }
    }
    const s = this.ratio * cam.zoom;
    c.setTransform(s, 0, 0, s, -cam.x * s, -cam.y * s);
    if (this.themeId === 'classic') {
      this._dots(c, cam);
      for (const op of this.ops) this._op(c, op);
    } else this._paintThemed(c, cam);
    this.root.dataset.ops = String(this.ops.length);
    this._backChip();
  }

  // ---- the themed paint: the landing effect, press and hover, the overlays -----------------------------------------------------------

  _dragging() {
    for (const q of this.pointers.values()) if (q.captured) return true;
    return false;
  }

  /** What changed since the last layout: the pieces that landed (the text changed), the cells just switched on, and what the playhead entered. */
  _detect(now) {
    const T = THEMES[this.themeId];
    const phone = this._phone();
    const cap = phone ? 8 : MAX_LANDINGS;
    this.pieceRect = new Map();
    for (const p of this.pieces) this.pieceRect.set(p.piece_id, p);
    const cellsNow = new Map();
    const litNow = new Set();
    const enter = [];
    const cellEnter = [];
    for (const op of this.ops) {
      if (op.op === 'cell') {
        const k = `${op.piece_id}:${op.step}`;
        cellsNow.set(k, op.on);
        if (op.playing) { litNow.add(`c${k}`); if (this.lit && !this.lit.has(`c${k}`)) cellEnter.push(op); }
      } else if (op.op === 'highlight' && op.piece_id > 0) {
        const kind = String(op.kind || '').toLowerCase();
        if (kind === 'sounding' || kind === 'active') {
          const k = `${kind[0]}${op.piece_id}`;
          litNow.add(k);
          if (this.lit && !this.lit.has(k)) enter.push({ id: op.piece_id, kind });
        }
      }
    }
    // the text changed: pieces that landed, cells switched on
    const ln = this.landNext;
    if (ln) {
      this.landNext = null;
      const toggled = [];
      if (this.cellOn) for (const op of this.ops) if (op.op === 'cell' && op.on && this.cellOn.get(`${op.piece_id}:${op.step}`) === false) toggled.push(op);
      let list = T.land ? landed(this.settled, this.pieces, { grabbed: ln.grab, at: ln.at }) : [];
      if (toggled.length) list = list.filter((l) => !toggled.some((o) => o.x >= l.rect.x && o.x + o.w <= l.rect.x + l.rect.w && o.y >= l.rect.y && o.y + o.h <= l.rect.y + l.rect.h));
      for (const l of list.slice(0, cap)) this._land(l.rect, now, T.land, 1, 'piece', l.id);
      this.lastLanded = list.map((l) => ({ id: l.id, kind: l.kind, label: (this.pieceRect.get(l.id) || {}).label }));
      for (const o of toggled.slice(0, 16)) this._land({ x: o.x, y: o.y, w: o.w, h: o.h }, now, { ...T.land, fall: 0, fallT: 0, squash: 0.4, flash: 0.7, ring: 0, sparks: 0, dur: 0.4 }, 1, 'cell', `${o.piece_id}:${o.step}`);
      if (list.length || toggled.length) this._blip('land');
    }
    if (!this._dragging() && !this.holdSettled) this.settled = this.pieces;
    this.cellOn = cellsNow;
    // the playhead lands, gentler
    if (this.lit && T.play) {
      let n = 0;
      for (const e of enter) {
        if (n >= (phone ? 4 : 8)) break;
        const box = this.pieceRect.get(e.id);
        if (!box) continue;
        const area = box.rect.w * box.rect.h;
        n++;
        this._land(box.rect, now, T.play, area > 24000 ? 0.45 : 1, 'piece', e.id);
        if (e.kind === 'active' && box.kind === 'Section') {
          this.hud.section = this.hud.section || '';
          if (this.themeId === 'b') this._sparksAt(box.rect, now, phone ? 10 : 18, box.category);
          if (this.themeId === 'c') this.rings.push({ rect: box.rect, t0: now });
        }
      }
      if (enter.length) {
        this.hud.combo = comboNext(this.hud.combo, this.comboT, now);
        this.comboT = now;
        this._blip('play');
      }
      for (const o of cellEnter.slice(0, phone ? 12 : 32)) this._land({ x: o.x, y: o.y, w: o.w, h: o.h }, now, { ...T.play, squash: 0.18, flash: 0.35 }, 1, 'cell', `${o.piece_id}:${o.step}`);
    }
    if (now - this.comboT > 1.6) this.hud.combo = 0;
    this.lit = litNow;
  }

  _land(rect, now, row, amp, kind, key) {
    if (!row) return;
    if (this.lands.length >= 64) this.lands.shift();
    this.lands.push({ rect, t0: now, row, amp, kind, key });
    if (row.sparks && kind === 'piece') this._sparksAt(rect, now, this._phone() ? Math.ceil(row.sparks / 2) : row.sparks, 'value');
    if (row.ring && kind === 'piece') this.rings.push({ rect, t0: now });
  }

  _sparksAt(rect, now, n, _cat) {
    sparks(this.sparkList, rect, n, ['#00f0ff', '#ff2bd6', '#c6ff00'][Math.floor(Math.random() * 3)], now, this._phone() ? MAX_PARTICLES_PHONE : MAX_PARTICLES);
  }

  _paintThemed(c, cam) {
    const th = this.themeId;
    const now = this.fxNow != null ? this.fxNow : performance.now() / 1000; // fxNow: a test freezes the effect clock at an age
    const dt = this.last ? Math.min(0.05, Math.max(0, now - this.last)) : 0.016;
    this.last = now;
    const reduced = this._reduced();
    const phone = this._phone();
    this._detect(now);
    // the springs (hover lift in C, press on any theme)
    const hot = [];
    const wantHover = th === 'c' && !phone && !reduced ? this.hoverId : 0;
    const ids = new Set([...this.springs.keys(), wantHover, this.pressId].filter((i) => i > 0));
    for (const id of ids) {
      const sp = this.springs.get(id) || { h: 0, hv: 0, p: 0, pv: 0 };
      const a = spring(sp.h, sp.hv, id === wantHover ? 1 : 0, dt, { k: 260, c: 20 });
      const b = spring(sp.p, sp.pv, id === this.pressId && !reduced ? 1 : 0, dt, { k: 380, c: 17 });
      sp.h = a.x; sp.hv = a.v; sp.p = b.x; sp.pv = b.v;
      if (Math.abs(sp.h) < 0.004 && Math.abs(sp.hv) < 0.01 && Math.abs(sp.p) < 0.004 && Math.abs(sp.pv) < 0.01 && id !== wantHover && id !== this.pressId) { this.springs.delete(id); continue; }
      this.springs.set(id, sp);
      const box = this.pieceRect.get(id);
      if (box) hot.push({ id, box, sp });
    }
    // the landings alive now, outermost first so a nested piece's own landing composes on its container's
    const act = [];
    this.lands = this.lands.filter((l) => now - l.t0 < l.row.dur);
    for (const l of this.lands) {
      const fx = landFx(l.row, now - l.t0, { amp: l.amp * (phone && l.kind === 'piece' ? 0.8 : 1), reduced });
      if (fx) act.push({ rect: l.rect, fx, cell: l.kind === 'cell' ? l.key : null, ox: l.rect.x + l.rect.w / 2, oy: l.kind === 'cell' ? l.rect.y + l.rect.h / 2 : l.rect.y + l.rect.h });
    }
    for (const { box, sp } of hot) {
      const r = box.rect;
      const dy = -3 * sp.h;
      const sc = 1 - 0.05 * sp.p;
      act.push({ rect: r, fx: { sx: sc, sy: sc, dy: dy + 1.5 * sp.p, flash: 0 }, cell: null, ox: r.x + r.w / 2, oy: r.y + r.h / 2, lift: Math.max(0, sp.h) });
    }
    act.sort((p, q) => q.rect.w * q.rect.h - p.rect.w * p.rect.h);
    // a drag in progress: the pieces that were not in the layout before it are the held copies
    const held = this.dragBase && this._dragging();
    const beat = th === 'b' ? Math.exp(-(now - this.beatT) * 5) : 0;
    const s = { flash: 0, beat, fillOf: new Map(), lift: 0, combo: this.hud.combo, phone, tint: th === 'b' ? '#bff8ff' : '#ffffff' };
    const ratio = this.ratio * cam.zoom;
    const base = [ratio, 0, 0, ratio, -cam.x * ratio, -cam.y * ratio];
    // the held copy's tilt: a spring toward the pointer's sideways speed (C); the others just lift a little
    if (held) {
      const tg = th === 'c' && !reduced ? Math.max(-0.14, Math.min(0.14, this.vx * 0.0016)) : 0;
      const t = spring(this.tilt.x, this.tilt.v, tg, dt, { k: 180, c: 14 });
      this.tilt = { x: t.x, v: t.v };
      this.vx *= 0.8;
    } else this.tilt = { x: 0, v: 0 };
    skinDots(c, th, cam, this.cssW, this.cssH);
    let grab = null;
    if (held) {
      const q = [...this.pointers.values()].find((p) => p.captured);
      if (q) grab = { x: cam.x + q.x / cam.zoom, y: cam.y + q.y / cam.zoom };
    }
    for (const op of this.ops) {
      const id = op.piece_id;
      if (op.op === 'path' && op.fill && !s.fillOf.has(id)) s.fillOf.set(id, op.fill);
      let hit = null;
      if (act.length && id > 0) {
        const own = this.pieceRect.get(id);
        const ax = op.op === 'cell' ? op.x + op.w / 2 : own ? own.rect.x + own.rect.w / 2 : op.x;
        const ay = op.op === 'cell' ? op.y + op.h / 2 : own ? own.rect.y + own.rect.h / 2 : op.y;
        if (ax != null && ay != null) {
          for (const a of act) {
            if (a.cell) { if (op.op === 'cell' && a.cell === `${id}:${op.step}`) (hit || (hit = [])).push(a); continue; }
            const r = a.rect;
            if (ax >= r.x - 0.5 && ax <= r.x + r.w + 0.5 && ay >= r.y - 0.5 && ay <= r.y + r.h + 0.5) (hit || (hit = [])).push(a);
          }
        }
      }
      const isHeld = held && id > 0 && !this.dragBase.has(id);
      if (!hit && !isHeld) { c.save(); this._opSkin(c, op, s, th); c.restore(); continue; }
      c.save();
      let flash = 0;
      s.lift = 0;
      if (isHeld && grab) {
        c.translate(grab.x, grab.y);
        c.rotate(this.tilt.x);
        const k = 1.035;
        c.scale(k, k);
        c.translate(-grab.x, -grab.y);
      }
      if (hit) {
        for (const a of hit) {
          c.translate(a.ox, a.oy + a.fx.dy);
          c.scale(a.fx.sx, a.fx.sy);
          c.translate(-a.ox, -a.oy);
          flash = Math.max(flash, a.fx.flash);
          if (a.lift) s.lift = Math.max(s.lift, a.lift);
        }
      }
      s.flash = flash;
      this._opSkin(c, op, s, th);
      s.flash = 0;
      c.restore();
    }
    // the overlays: sparks and rings in the world, then the HUD in screen space
    if (this.sparkList.length) {
      c.save();
      for (const p of sparkNow(this.sparkList, now)) { c.globalAlpha = p.a; c.fillStyle = p.color; c.fillRect(p.x - 1.5, p.y - 1.5, 3, 3); }
      c.restore();
    }
    if (this.rings.length) {
      this.rings = this.rings.filter((r) => now - r.t0 < 0.45);
      c.save();
      c.lineWidth = 2;
      c.strokeStyle = '#9db2ff';
      for (const r of this.rings) {
        const u = (now - r.t0) / 0.45;
        const g = 3 + 14 * (1 - (1 - u) * (1 - u));
        c.globalAlpha = 0.7 * (1 - u);
        c.beginPath();
        c.roundRect ? c.roundRect(r.rect.x - g, r.rect.y - g, r.rect.w + 2 * g, r.rect.h + 2 * g, 10 + g / 2) : c.rect(r.rect.x - g, r.rect.y - g, r.rect.w + 2 * g, r.rect.h + 2 * g);
        c.stroke();
      }
      c.restore();
    }
    c.setTransform(this.ratio, 0, 0, this.ratio, 0, 0);
    if (th === 'b' && this.hud.bar > 0) drawHud(c, this.hud, phone ? 1.25 : 1.7, this.cssW - (phone ? 150 : 120), 10, true);
    if (th === 'c' && this.hud.combo >= 3) drawCombo(c, this.hud.combo, this.cssW, this.cssH, phone);
    c.setTransform(...base);
    this.fillOfLast = s.fillOf;
    // keep painting while anything moves: landings, sparks, rings, springs
    const moving = this.lands.length || this.sparkList.length || this.rings.length || this.springs.size || (held && (Math.abs(this.tilt.x) > 0.001 || this.vx)) || beat > 0.02;
    if (moving) this.draw();
  }

  _opSkin(c, op, s, th) {
    if (op.alpha != null) c.globalAlpha = op.alpha;
    switch (op.op) {
      case 'path': skinPath(c, th, op, s); break;
      case 'text': skinText(c, th, op, s); break;
      case 'cell': skinCell(c, th, op, s, cellLabel(op)); break;
      case 'highlight': skinHighlight(c, th, op, s); break;
      case 'rect': c.fillStyle = op.fill || 'transparent'; c.fillRect(op.x, op.y, op.w, op.h); break;
      default: break;
    }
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
        const lab = cellLabel(op);
        if (lab) {
          // the pitch this step holds (c3, 3, V): written in the lit cell, dark on the lit colour
          c.fillStyle = '#10162a';
          c.font = `700 ${lab.size}px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`;
          c.textAlign = 'center'; c.textBaseline = 'middle';
          c.fillText(lab.text, op.x + op.w / 2, op.y + op.h / 2, op.w - 1);
        }
        if (op.playing) {
          // the playhead: a bright outline with a glow on every cell of the sounding column, lit or not
          if (!op.on) { c.fillStyle = 'rgba(255,255,255,0.18)'; c.fill(); }
          c.shadowColor = 'rgba(255,255,255,0.85)'; c.shadowBlur = 6;
          c.strokeStyle = '#ffffff'; c.lineWidth = 2.5; c.stroke();
        }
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

  /** Is the CSS point over the palette's panel (pinned at the left; its pieces drag at once, it does not scroll)? */
  _inPalette(p) {
    const pp = this.palettePanel;
    if (!pp || !(pp.w > 0) || !this.cam) return false;
    const r = rectToCss(this.cam, pp);
    return p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h;
  }

  _local(e) {
    const r = this.canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  _send(kind, e, p) {
    if (!this.ws) return { hit: false };
    if (this.dirty) this.paint();
    let raw;
    try { raw = this.ws.pointer(JSON.stringify(pointerOf(kind, this.cam, p.x, p.y, e))); } catch (err) { console.warn('beatscript: blocks pointer', err); this._trapped(err); return { hit: false }; }
    const fx = this._apply(raw);
    if (fx.focusChanged) this._manual(); // a tap into a piece or on a crumb: the user is looking somewhere
    return fx;
  }

  _wire() {
    const cv = this.canvas;
    this.tabs.code.addEventListener('click', () => this.setView('code').then(() => this.app.editor.ta.focus({ preventScroll: true })));
    this.tabs.blocks.addEventListener('click', () => this.setView('blocks'));
    if (this.tabs.timeline) this.tabs.timeline.addEventListener('click', () => this.setView('timeline'));
    this.zoomBox.addEventListener('click', (e) => {
      const b = e.target.closest('button');
      if (!b || !this.cam) return;
      const z = b.dataset.z;
      this._manual();
      if (z === 'fit') {
        // back to the start: out of any focus, the program's first stack in view
        if (this.focus != null && this.ws && typeof this.ws.set_focus === 'function') { try { this.ws.set_focus(0); } catch { /* an older package */ } this.focus = null; this.root.dataset.focus = ''; }
        this.camHome = null;
        this.cam = this._home(this.cssW); this.fit = true;
      }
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
        for (const q of this.pointers.values()) if (q.timer) { clearTimeout(q.timer); q.timer = 0; }
        for (const [id, q] of this.pointers) if (q.captured) { this._send('cancel', { pointerId: id }, q); q.captured = false; }
        this.pinchFrom = { cam: { ...this.cam }, a: { x: a.x, y: a.y }, b: { x: b.x, y: b.y } };
        this._manual();
        return;
      }
      if (this.pointers.size > 2) return;
      if (this.menu) this._closeMenu();
      // a press where the hidden header was is the background's: it pans, the workspace never hears it
      const w = toWorld(this.cam || this._home(this.cssW), p.x, p.y);
      if (onHiddenHeader(this.layoutList, this.headerArea, w.x, w.y)) { e.preventDefault(); return; }
      const fx = this._send('down', e, p);
      const q = this.pointers.get(e.pointerId);
      q.captured = fx.hit;
      // a finger on a piece: the workspace hears its moves only once it is a drag (blocks-model.js touchIntent)
      q.t0 = performance.now();
      q.palette = this._inPalette(p);
      q.lifted = !q.touch;
      e.preventDefault();
      if (fx.hit) this._pressed(p);
      if (!fx.hit) return;
      // a secondary click is a long press at once; a press held still for LONG_PRESS_MS is one too (the menu)
      if (e.button === 2) { this._longPress(e.pointerId); return; }
      q.timer = setTimeout(() => this._longPress(e.pointerId), LONG_PRESS_MS);
    });
    cv.addEventListener('contextmenu', (e) => e.preventDefault());
    cv.addEventListener('pointermove', (e) => {
      const q = this.pointers.get(e.pointerId);
      const p = this._local(e);
      if (!q) { if (e.pointerType === 'mouse' && this.ws) { this._send('move', e, p); this._hover(p); this._paramTitle(p); } return; }
      const last = { x: q.x, y: q.y };
      this.vx = (p.x - q.x) * 60; // CSS px per second at 60 Hz: the held piece's tilt (C)
      q.x = p.x; q.y = p.y;
      if (q.timer && !isStill(p.x - q.start.x, p.y - q.start.y, q.touch)) { clearTimeout(q.timer); q.timer = 0; }
      if (this.pinchFrom && this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()];
        this.cam = pinch(this.pinchFrom.cam, this.pinchFrom.a, this.pinchFrom.b, { x: a.x, y: a.y }, { x: b.x, y: b.y });
        // pinching a focus well out of its fit goes back out of it
        if (this.focus != null && this.focusZoom && this.cam.zoom < this.focusZoom * 0.62) { this.pinchFrom = null; this.pointers.clear(); this._exitFocus(); return; }
        this.draw();
        return;
      }
      if (q.captured && !q.lifted) {
        const intent = touchIntent(p.x - q.start.x, p.y - q.start.y, performance.now() - q.t0, { palette: q.palette });
        if (intent === 'still') return; // a finger's jitter: a tap stays a tap
        if (intent === 'pan') {
          // a swipe that began on a piece: it scrolls the canvas, and the piece is let go untouched
          if (q.timer) { clearTimeout(q.timer); q.timer = 0; }
          this._send('cancel', e, q.start);
          q.captured = false;
          q.panning = true;
          this.pressId = 0;
          this._manual();
          this.cam = panBy(this.cam, p.x - q.start.x, p.y - q.start.y);
          this.draw();
          return;
        }
        q.lifted = true;
      }
      if (q.captured) { this._send('move', e, p); return; }
      // nothing under the press: the camera follows the drag
      if (!q.panning && isDrag(p.x - q.start.x, p.y - q.start.y, q.touch)) q.panning = true;
      if (q.panning) { this._manual(); this.cam = panBy(this.cam, p.x - last.x, p.y - last.y); this.canvas.style.cursor = 'grabbing'; this.draw(); }
    });
    const end = (kind) => (e) => {
      const q = this.pointers.get(e.pointerId);
      if (!q) return;
      if (q.timer) { clearTimeout(q.timer); q.timer = 0; }
      this.pointers.delete(e.pointerId);
      this.pressId = 0;
      if (this.pinchFrom) { if (this.pointers.size < 2) this.pinchFrom = null; return; }
      // holdSettled: the repaint inside the up must not take the layout with the piece in the air as the one it landed from
      // a finger that never left its slack is a tap where it pressed (the workspace saw no move)
      const at = q.lifted ? this._local(e) : q.start;
      if (q.captured) { this.holdSettled = true; this._released(at); this._send(kind, e, at); this.holdSettled = false; }
      else if (q.panning) this.canvas.style.cursor = '';
      else if (this.focus != null && kind === 'up' && !this.mobile) this._exitFocus(); // a click or tap on empty canvas inside a focus: one step back out
    };
    cv.addEventListener('pointerup', end('up'));
    cv.addEventListener('pointercancel', end('cancel'));
    cv.addEventListener('wheel', (e) => {
      if (!this.cam) return;
      e.preventDefault();
      const p = this._local(e);
      this._manual();
      this.cam = wheel(this.cam, { deltaX: e.deltaX, deltaY: e.deltaY, deltaMode: e.deltaMode, ctrlKey: e.ctrlKey, metaKey: e.metaKey, shiftKey: e.shiftKey, cx: p.x, cy: p.y });
      this.draw();
    }, { passive: false });
    // Safari's own pinch on a trackpad
    cv.addEventListener('gesturestart', (e) => e.preventDefault());
    cv.addEventListener('keydown', (e) => this._key(e));
    // back and forward through the views visited (zoom in, up, sideways to another part): Alt+Left/Right or [ and ], whichever
    // control has the focus (the bar's own buttons take it on a click), unless a field or the page's own input is being typed in
    window.addEventListener('keydown', (e) => {
      if (!this.ws || this.root.hidden || this.field || this.menu) return;
      if (this.mobile && !this.mob.sheetOpen) return;
      const t = e.target;
      if (t && t.closest && t.closest('input, textarea, select, [contenteditable="true"]')) return;
      if (e.key === 'Escape') {
        // one step back out of a focus, as the breadcrumb's last-but-one crumb does (an open drawer or popover takes Escape first)
        if (this.focus == null || !this.app.el.drawer.hidden || e.defaultPrevented) return;
        e.preventDefault();
        this._exitFocus();
        return;
      }
      const hk = historyKey(e);
      if (!hk || typeof this.ws.focus_back !== 'function') return;
      e.preventDefault();
      this._manual();
      this._apply(hk === 'back' ? this.ws.focus_back() : this.ws.focus_forward());
    });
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
    window.addEventListener('resize', () => { this._modeSync(); if (!this.root.hidden) this._resize(); });
    this.app.on((type, data) => {
      if (type === 'program') { this.cam = this._home(this.cssW); this.fit = true; this.settled = []; this.landNext = null; this.sync(); } // another track: the ⌂ camera
      else if (type === 'check') this.sync();
      else if (type === 'frame') this._follow(data);
      else if (type === 'stop') this._follow(null);
    });
    // a tap outside the open menu closes it
    document.addEventListener('pointerdown', (e) => { if (this.menu && !this.menu.el.contains(e.target) && e.target !== this.canvas) this._closeMenu(); }, true);
  }

  _key(e) {
    if (!this.ws) return;
    const mod = e.metaKey || e.ctrlKey;
    const k = e.key.toLowerCase();
    // (Escape and the history keys are the page's, below: they work whichever control has the focus)
    if (mod && k === 'z') {
      e.preventDefault();
      this._apply(e.shiftKey ? this.ws.redo() : this.ws.undo());
    } else if (mod && k === 'y') {
      e.preventDefault();
      this._apply(this.ws.redo());
    } else if (mod && (k === '=' || k === '+' || k === '-')) {
      e.preventDefault();
      this._manual();
      this.cam = zoomAt(this.cam, this.cssW / 2, this.cssH / 2, k === '-' ? 0.8 : 1.25);
      this.draw();
    } else if (!mod && e.key.startsWith('Arrow')) {
      e.preventDefault();
      this._manual();
      const d = 40;
      this.cam = panBy(this.cam, e.key === 'ArrowLeft' ? d : e.key === 'ArrowRight' ? -d : 0, e.key === 'ArrowUp' ? d : e.key === 'ArrowDown' ? -d : 0);
      this.draw();
    }
  }

  /** A press held still (or a secondary click): the workspace's long press, which ends the press and may ask for a menu. */
  _longPress(pointerId) {
    const q = this.pointers.get(pointerId);
    if (!q || !q.captured || !this.ws) return;
    q.timer = 0;
    q.captured = false; // LongPress ends the press (docs/blocks.md): the up that follows is not sent
    this.dragBase = null; // a long press ends the press: no release follows
    this._longFeel();
    this._send('long_press', { pointerId }, q);
    if (navigator.vibrate && q.touch) { try { navigator.vibrate(12); } catch { /* not allowed */ } }
  }

  /** The user moved the view (a pan, a zoom, a focus): follow pauses for FOLLOW_PAUSE_SECS or until the next section. */
  _manual() {
    this.camAnim = null;
    if (this.app.follow && this.app.follow.on) this.followPause = { until: performance.now() / 1000 + FOLLOW_PAUSE_SECS, sec: this.followSec };
  }

  /** A press that hit something: remember the piece under it (its look and place, to find it again where it lands) and what was on the stage before it. */
  _pressed(p) {
    const cam = this.cam;
    const w = { x: cam.x + p.x / cam.zoom, y: cam.y + p.y / cam.zoom };
    const box = pieceAt(this.pieces, w.x, w.y);
    this.pressId = box ? box.piece_id : 0;
    this.grab = box ? { kind: box.kind, label: box.label, w: box.rect.w, h: box.rect.h, dx: box.rect.x + box.rect.w / 2 - w.x, dy: box.rect.y + box.rect.h / 2 - w.y } : null;
    if (this.themeId !== 'classic') {
      this.dragBase = new Set();
      for (const op of this.ops) if (op.piece_id > 0) this.dragBase.add(op.piece_id);
      // no repaint here: the press's own effect schedules one, and a heavy paint at touch-down would delay the first move past the long-press timer
    }
  }

  _released(p) {
    const cam = this.cam;
    this.upAt = { x: cam.x + p.x / cam.zoom, y: cam.y + p.y / cam.zoom };
    this.dragBase = null;
  }

  /** The text is about to change: the next layout's new pieces land, and the piece that was carried lands where it was let go. */
  _landHint() {
    if (this.themeId === 'classic') return;
    const g = this.grab;
    this.landNext = { grab: g, at: g && this.upAt ? { x: this.upAt.x + g.dx, y: this.upAt.y + g.dy } : null };
    this.grab = null;
    this.upAt = null;
  }

  /** C on a mouse: the piece under it lifts (no hover on touch: a press feels instead). */
  _hover(p) {
    if (this.themeId !== 'c' || !this.cam) return;
    const w = { x: this.cam.x + p.x / this.cam.zoom, y: this.cam.y + p.y / this.cam.zoom };
    let best = null;
    for (const b of this.pieces) {
      if (!(b.piece_id > 0) || b.kind === 'Field' || b.kind === 'Param' || b.kind === 'Header') continue;
      const r = b.rect;
      if (w.x < r.x || w.y < r.y || w.x > r.x + r.w || w.y > r.y + r.h) continue;
      if (!best || r.w * r.h < best.rect.w * best.rect.h) best = b;
    }
    const id = best ? best.piece_id : 0;
    if (id !== this.hoverId) { this.hoverId = id; this.draw(); }
  }

  /** Over a call's value, the canvas's title is its parameter's name (`drop`, `seed`: blocks-params.js); elsewhere none. */
  _paramTitle(p) {
    if (!this.cam) return;
    const w = toWorld(this.cam, p.x, p.y);
    let best = null;
    for (const b of this.pieces) {
      if (b.kind !== 'Field' || !b.rect) continue;
      const r = b.rect;
      if (w.x < r.x || w.y < r.y || w.x > r.x + r.w || w.y > r.y + r.h) continue;
      if (!best || r.w * r.h < best.rect.w * best.rect.h) best = b;
    }
    const name = best ? fieldParam(this.pieces, best.piece_id) || '' : '';
    if (this.canvas.title !== name) this.canvas.title = name;
  }

  /** A held press turns into the menu: the piece blinks once, so a finger knows it was heard. */
  _longFeel() {
    const T = THEMES[this.themeId];
    const box = this.pieceRect && this.pressId ? this.pieceRect.get(this.pressId) : null;
    if (!box || !T.play) return;
    this._land(box.rect, performance.now() / 1000, { ...T.play, dur: 0.45, flash: 0.55, squash: 0.1, blinks: 2 }, 1, 'piece', box.piece_id);
    this.pressId = 0;
    if (this.themeId !== 'classic') this.draw();
  }

  /** The transport's bar and section for the arcade's HUD, and the beat for its glow. */
  _hudFrame(f) {
    const m = f && f.marks;
    if (!m || !m.running || !Number.isFinite(m.bar)) { if (this.hud.bar) { this.hud = { bar: 0, section: '', combo: 0 }; if (this.themeId !== 'classic') this.draw(); } return; }
    const bar = Math.floor(m.bar) + 1;
    let sec = this.hud.section;
    const hs = m.header && m.header.span;
    const a = Array.isArray(hs) ? hs[0] : hs && hs.start;
    const b = Array.isArray(hs) ? hs[1] : hs && hs.end;
    if (Number.isFinite(a) && Number.isFinite(b) && typeof f.evalText === 'string') sec = sectionName(f.evalText.slice(a, b));
    const beat = Math.floor((m.bar - Math.floor(m.bar)) * 4);
    const changed = bar !== this.hud.bar || sec !== this.hud.section;
    this.hud = { ...this.hud, bar, section: sec };
    if (beat !== this.beatN) { this.beatN = beat; this.beatT = performance.now() / 1000; if (this.themeId === 'b') this.draw(); }
    else if (changed && this.themeId !== 'classic') this.draw();
  }

  /**
   * One transport frame (null: stopped). The workspace is told the step and, with follow on and the text the one playing,
   * the spans of what sounds (its follow(): the sounding lines outlined, the section and repeat lit, folded pieces held
   * open while they sound); then the camera keeps it in view unless the user has paused that.
   */
  _follow(f) {
    if (!this.ws || !this.shown) return;
    if (typeof this.ws.follow !== 'function') { this._play(f ? playStep(f.marks) : -1); return; }
    const on = !!(this.app.follow && this.app.follow.on);
    const step = f ? playStep(f.marks) : -1;
    this._hudFrame(f);
    // spans are bytes of the text that was evaluated: only when that is the workspace's own printing do they land on pieces
    const fresh = !!f && f.evalText === this.wsText && this.wsCanonical !== false;
    const spans = on && fresh ? followSpans(f.marks) : [];
    const key = `${step}|${spans.map((s) => s.join(':')).join(',')}`;
    if (key !== this.followKey) {
      this.followKey = key;
      this.playhead = step;
      let st;
      try { st = parsed(this.ws.follow(JSON.stringify({ step: step < 0 ? null : step, spans })), null); } catch (e) { console.warn('beatscript: blocks follow', e); this._trapped(e); st = null; }
      this.followState = st;
      if (this.mobile && st) this.mob.live(st, on && !(this.followPause && performance.now() / 1000 < this.followPause.until));
      if (st && st.redraw) this.draw();
      const sec = st && st.active && st.active.length ? st.active[0] : null;
      if (sec !== this.followSec) {
        this.followSec = sec;
        if (this.followPause && this.followPause.sec !== sec) this.followPause = null; // the next section lifts a pause
      }
    }
    if (on && spans.length && !(this.mobile && !this.mob.sheetOpen)) this._followCam();
  }

  _followCam() {
    const st = this.followState;
    if (!st || !this.cam) return;
    const now = performance.now() / 1000;
    if (this.followPause && now < this.followPause.until) return;
    this.followPause = null;
    if (st.leave_focus && this.focus != null && typeof this.ws.set_focus === 'function') {
      // the focus holds nothing that plays now: back out to the program (follow's move, not the user's)
      try { this._apply(this.ws.set_focus(0)); } catch { /* an older package */ }
      return;
    }
    if (this.refocus || this.dirty) return; // a layout is due: its geometry is what follow reads next frame
    const to = followCamera(this.cam, st, this.cssW, this.cssH, { focus: this.focus != null });
    if (!to) return;
    const goal = this.camAnim ? this.camAnim.to : null;
    if (goal && Math.abs(goal.x - to.x) < 2 && Math.abs(goal.y - to.y) < 2 && Math.abs(goal.zoom - to.zoom) < 0.01) return;
    this.camAnim = { from: { ...this.cam }, to, t0: now };
    this.draw();
  }

  /** The transport's step within the bar (-1: stopped): the grids light that step's cells. Sent only when it changes. */
  _play(step) {
    if (step === this.playhead) return;
    this.playhead = step;
    if (!this.ws || !this.shown || typeof this.ws.set_playhead !== 'function') return;
    try { this._apply(this.ws.set_playhead(step)); } catch (e) { console.warn('beatscript: blocks playhead', e); this._trapped(e); }
  }

  /** Bring the piece a problem (line, col) is on into view, and select nothing else. True when there was one. */
  reveal(line, col) {
    if (!this.ws || typeof this.ws.diagnostics !== 'function') return false;
    let id;
    try { id = pieceForDiag(this.ws.diagnostics(), line, col); } catch { return false; }
    if (id == null) return false;
    if (this.dirty) this.paint();
    const box = this.pieces.find((b) => b.piece_id === id);
    const rect = box ? box.rect : (this.ops.find((o) => o.op === 'path' && o.piece_id === id && o.bbox) || {}).bbox;
    if (!rect) return false;
    this.cam = cameraFor(this.cam || this._home(this.cssW), rect, this.cssW, this.cssH);
    this.draw();
    this.canvas.focus({ preventScroll: true });
    return true;
  }

  // ---- the long-press menu ---------------------------------------------------------------------------------------------------------

  _openMenu(m) {
    this._closeMenu();
    const r = m.rect ? rectToCss(this.cam, m.rect) : { x: 16, y: 16, w: 0, h: 0 };
    const el = h('div', { class: 'blk-menu', role: 'menu', 'aria-label': 'Piece' });
    for (const a of m.actions) {
      const b = h('button', { type: 'button', role: 'menuitem', class: `tb tb-sm${a === 'delete' ? ' danger' : ''}`, 'data-act': a }, MENU_LABELS[a]);
      b.addEventListener('click', () => {
        const id = m.pieceId;
        this._closeMenu();
        if (!this.ws) return;
        try { this._apply(this.ws.act(id, a)); } catch (e) { console.warn('beatscript: blocks menu', e); this._trapped(e); }
        if (a === 'duplicate' || a === 'delete') this.canvas.focus({ preventScroll: true });
      });
      el.append(b);
    }
    el.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); this._closeMenu(); this.canvas.focus({ preventScroll: true }); return; }
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      const items = [...el.querySelectorAll('button')];
      const i = items.indexOf(document.activeElement);
      items[(i + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length].focus();
    });
    // below the piece, kept on the canvas
    el.style.left = `${Math.max(4, Math.min(r.x, this.cssW - 180))}px`;
    el.style.top = `${Math.max(4, Math.min(r.y + r.h + 4, this.cssH - 44 * m.actions.length - 8))}px`;
    this.root.append(el);
    this.menu = { el, pieceId: m.pieceId };
    el.querySelector('button').focus({ preventScroll: true });
  }

  _closeMenu() {
    if (!this.menu) return;
    this.menu.el.remove();
    this.menu = null;
  }

  async _copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      if (this.app.toast) this.app.toast('Copied the piece as text.', 'ok');
    } catch {
      if (this.app.toast) this.app.toast('This browser did not allow the copy.', 'warn');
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
      if (edit.suggestions.length) {
        // words worth offering as it is typed (the grammar's and the program's own): the browser's own list, the field still takes anything
        const id = 'blk-suggest';
        let dl = document.getElementById(id);
        if (!dl) { dl = h('datalist', { id }); document.body.append(dl); }
        dl.replaceChildren(...edit.suggestions.map((v) => h('option', { value: v })));
        el.setAttribute('list', id);
      }
      el.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !(e.metaKey || e.ctrlKey)) { e.preventDefault(); this._closeField(true); this.canvas.focus({ preventScroll: true }); }
      });
    }
    el.addEventListener('blur', () => { if (this.field && this.field.el === el) this._closeField(true); });
    // a call's value says which parameter it is (`seed`, `drop`: blocks-params.js), as the field's name and over its hint
    const pname = fieldParam(this.pieces, edit.piece_id);
    if (pname) el.setAttribute('aria-label', pname);
    // where the step's sound comes from, and links to the pieces that say so (the key line, oct=, the let or def)
    let tip = null;
    if (pname || edit.hint || edit.links.length) {
      tip = h('div', { class: 'blk-hint', role: 'note' }, pname ? h('b', { class: 'blk-hint-name' }, pname) : null, pname && edit.hint ? ' ' : null, edit.hint ? h('span', {}, edit.hint) : null);
      for (const l of edit.links) {
        const b = h('button', { type: 'button', class: 'blk-hint-link', 'data-piece': String(l.pieceId) }, l.label);
        b.addEventListener('click', () => { this._closeField(false); try { this._apply(this.ws.reveal(l.pieceId)); } catch (e) { console.warn('beatscript: blocks reveal', e); this._trapped(e); } });
        tip.append(' ', b);
      }
      // a press on the hint must not blur the picker before the click lands
      tip.addEventListener('mousedown', (e) => e.preventDefault());
      tip.addEventListener('pointerdown', (e) => e.preventDefault());
    }
    const minH = 30; // a finger-sized field even when the piece is drawn small
    el.style.left = `${Math.max(0, r.x)}px`;
    el.style.top = `${Math.max(0, r.y + Math.min(0, (r.h - minH) / 2))}px`;
    el.style.width = `${Math.max(80, Math.min(r.w, this.cssW - r.x - 8))}px`;
    el.style.height = `${Math.max(minH, r.h)}px`;
    el.style.fontSize = `${Math.max(16, Math.min(18, r.h * 0.55))}px`; // 16px or more: iOS does not zoom the page into it
    this.root.append(el);
    if (tip) {
      tip.style.left = `${Math.max(0, r.x)}px`;
      tip.style.top = `${Math.min(this.cssH - 40, r.y + Math.max(minH, r.h) + 4)}px`;
      this.root.append(tip);
    }
    this.field = { el, tip, pieceId: edit.piece_id, initial: el.value };
    el.focus({ preventScroll: true });
    if (el.select) el.select();
  }

  _closeField(commit) {
    const f = this.field;
    if (!f) return;
    this.field = null;
    const v = f.el.value;
    f.el.remove();
    if (f.tip) f.tip.remove();
    if (commit && this.ws && v !== f.initial) {
      try { this._apply(this.ws.edit_field(f.pieceId, v)); } catch (e) { console.warn('beatscript: blocks field', e); this._trapped(e); }
    }
  }

  // ---- for the tests and the MCP report -----------------------------------------------------------------------------------------

  /** The last display list with the camera, so a test can find a piece and the CSS point over it. */
  debug() {
    const r = this.canvas.getBoundingClientRect();
    return { view: this.view, pkg: this.pkg && this.pkg.kind, cam: this.cam, canvas: { x: r.x, y: r.y, w: r.width, h: r.height }, ops: this.ops, pieces: this.pieces, focus: this.focus, crumbs: this.crumbs, nav: this.nav, anim: this.camAnim ? { to: this.camAnim.to, dur: this.camAnim.dur || FOLLOW_EASE_SECS } : null, follow: this.followState, followPaused: !!(this.followPause && performance.now() / 1000 < this.followPause.until), playhead: this.playhead, menu: this.menu ? [...this.menu.el.querySelectorAll('button')].map((b) => b.dataset.act) : null, text: this.wsText, error: this.note.hidden ? null : this.note.textContent };
  }

  /** The CSS client point over a world point (tests). */
  clientOf(wx, wy) {
    const r = this.canvas.getBoundingClientRect();
    const p = { x: (wx - this.cam.x) * this.cam.zoom, y: (wy - this.cam.y) * this.cam.zoom };
    return { x: r.x + p.x, y: r.y + p.y };
  }
}

