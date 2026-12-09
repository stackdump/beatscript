// The phone's Blocks view (docs/blocks-mobile.md): the program as a vertical, full-width stack of rows, edited in a bottom sheet.
// A different view of the same tree: every edit goes through the workspace (a tap opens the piece in the sheet, where the canvas
// shows it focused; "+ add" calls the workspace's insert_template; a row's menu is its act()), so the grammar, the snapping and the
// CID are exactly the canvas's. The canvas itself stays for desktop and tablet.
import { h } from './util.js';
import { rowsOf, problemIds, fillsOf, liveRows, isDismissSwipe, backLabel, groupTemplates, navSwipe } from './blocks-mobile-model.js';

const hex6 = (c) => (typeof c === 'string' && /^#[0-9a-f]{6}/i.test(c) ? c.slice(0, 7) : '#8c959f');

export class MobileBlocks {
  constructor(v) {
    this.v = v;
    this.rows = [];
    this.sel = 0; // the row "+ add" inserts after (the last one opened or chosen)
    this.sheetOpen = false;
    this.addOpen = false;
    this.sig = '';
    this.prev = new Map(); // row id -> signature, for the landing blink
    this.liveId = 0;
    this.list = h('div', { class: 'blk-m-list', role: 'list', 'aria-label': 'The program, one statement per row' });
    this.addBtn = h('button', { type: 'button', class: 'tb blk-m-add', 'aria-haspopup': 'dialog', 'aria-label': 'Add a block' }, h('span', { 'aria-hidden': 'true' }, '+'), h('span', {}, 'add'));
    this.head = h('div', { class: 'blk-m-head' }, this.addBtn);
    this.el = h('div', { class: 'blk-m', hidden: true }, this.head, this.list);
    // the sheet's header: a handle to swipe down, the breadcrumb (tap a name to go up to it), Done
    this.crumbBox = h('nav', { class: 'blk-sheet-crumbs', 'aria-label': 'Where you are' });
    this.done = h('button', { type: 'button', class: 'tb blk-sheet-done' }, 'Done');
    this.navBack = h('button', { type: 'button', class: 'tb blk-sheet-nav', 'aria-label': 'Back to the previous view', title: 'Back' }, h('span', { 'aria-hidden': 'true' }, '‹'));
    this.navFwd = h('button', { type: 'button', class: 'tb blk-sheet-nav', 'aria-label': 'Forward to the next view', title: 'Forward' }, h('span', { 'aria-hidden': 'true' }, '›'));
    this.grip = h('div', { class: 'blk-sheet-grip', 'aria-hidden': 'true' }, h('i', {}));
    this.sheetHd = h('div', { class: 'blk-sheet-hd', hidden: true }, this.grip, h('div', { class: 'blk-sheet-row' }, this.navBack, this.navFwd, this.crumbBox, this.done));
    this.scrim = h('div', { class: 'blk-scrim', hidden: true });
    this.addTabs = h('div', { class: 'blk-add-tabs', role: 'tablist' });
    this.addList = h('div', { class: 'blk-add-list', role: 'list' });
    this.addTitle = h('div', { class: 'blk-add-title' }, 'Add after the chosen row');
    this.addSheet = h('div', { class: 'blk-add', role: 'dialog', 'aria-label': 'Add a block', hidden: true }, h('div', { class: 'blk-sheet-grip', 'aria-hidden': 'true' }, h('i', {})), this.addTitle, this.addTabs, this.addList);
    this.menuEl = null;
    this.group = null;
    this._wire();
  }

  mount() {
    const root = this.v.root;
    root.after(this.el);
    root.parentNode.append(this.scrim, this.sheetHd, this.addSheet);
  }

  /** Show the list (or not): the view is Blocks, on a phone. */
  setShown(on) {
    this.el.hidden = !on;
    if (!on) { this.closeSheet(); this.closeAdd(); }
  }

  _wire() {
    this.addBtn.addEventListener('click', () => this.openAdd());
    this.scrim.addEventListener('click', () => { if (this.addOpen) this.closeAdd(); else this.closeSheet(); });
    this.done.addEventListener('click', () => this.closeSheet());
    const step = (dir) => { const v = this.v; if (v.ws && typeof v.ws.focus_back === 'function') { v._manual(); v._apply(dir === 'back' ? v.ws.focus_back() : v.ws.focus_forward()); } };
    this.navBack.addEventListener('click', () => step('back'));
    this.navFwd.addEventListener('click', () => step('forward'));
    this.step = step;
    window.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape') return;
      if (this.menuEl) { this.closeMenu(); return; }
      if (this.addOpen) { e.stopPropagation(); this.closeAdd(); } else if (this.sheetOpen && !this.v.field && !this.v.menu) { e.stopPropagation(); this.closeSheet(); }
    }, true);
    // swipe down on the handle or the header dismisses the sheet
    let from = null;
    const down = (e) => { from = { x: e.clientX, y: e.clientY }; };
    const up = (e, close) => { if (from) { const dx = e.clientX - from.x, dy = e.clientY - from.y; const n = this.sheetOpen ? navSwipe(dx, dy) : null; if (n) this.step(n); else if (isDismissSwipe(dx, dy)) close(); } from = null; };
    this.sheetHd.addEventListener('pointerdown', down);
    this.sheetHd.addEventListener('pointerup', (e) => up(e, () => this.closeSheet()));
    this.addSheet.addEventListener('pointerdown', down);
    this.addSheet.addEventListener('pointerup', (e) => up(e, () => this.closeAdd()));
    document.addEventListener('pointerdown', (e) => { if (this.menuEl && !this.menuEl.contains(e.target)) this.closeMenu(); }, true);
  }

  // ---- the rows -------------------------------------------------------------------------------------------------------------

  /** Build the rows from a display list (the layout of the whole program: no focus). Only when something a row shows changed. */
  render(list, force = false) {
    if (!list || !Array.isArray(list.pieces)) return;
    const { err, warn } = problemIds(list.ops);
    const rows = rowsOf(list.pieces, { errIds: err, warnIds: warn });
    const fills = fillsOf(list.ops);
    const sigOf = (r) => `${r.depth}|${r.label}|${r.strips.map((s) => s.cells.map((c) => c.label).join(' ')).join('/')}|${r.err ? 'E' : ''}${r.warn ? 'W' : ''}|${hex6(fills.get(r.id))}`;
    const sig = rows.map((r) => `${r.id}:${sigOf(r)}`).join('\n');
    if (!force && sig === this.sig) return;
    const first = !this.sig;
    this.sig = sig;
    this.rows = rows;
    const prev = this.prev;
    this.prev = new Map();
    const keep = this.list.scrollTop;
    this.list.textContent = '';
    for (const r of rows) {
      const s = sigOf(r);
      this.prev.set(r.id, s);
      const changed = !first && prev.get(r.id) !== s;
      const head = h('span', { class: 'blk-row-head' }, r.head || r.kind);
      const main = h('button', { type: 'button', class: 'blk-row-main', 'aria-label': `${r.label || r.kind}. Open to edit` }, head);
      for (const st of r.strips) {
        // a call's values are chips with their parameter's name over the value (`drop` / `0.4`: blocks-params.js); a pattern's
        // steps are cells, lit or not
        const named = Array.isArray(st.params) && st.params.length === st.cells.length;
        const strip = h('span', { class: `blk-strip${named ? ' blk-params' : ''}`, 'aria-hidden': 'true' });
        if (st.part) strip.append(h('b', { class: 'blk-strip-part' }, st.part));
        st.cells.forEach((c, k) => {
          if (named) { strip.append(h('i', { class: `blk-param${st.params[k] ? '' : ' bare'}` }, st.params[k] ? h('small', {}, st.params[k]) : null, h('span', {}, c.label))); return; }
          const t = c.on && c.label !== 'x' ? c.label : '';
          strip.append(h('i', { class: `blk-cell${c.on ? ' on' : ''}${t.length > 2 ? ' lg' : ''}` }, t));
        });
        main.append(strip);
      }
      const more = h('button', { type: 'button', class: 'blk-row-more', 'aria-label': `Actions for ${r.head || r.kind}`, 'aria-haspopup': 'menu' }, h('span', { 'aria-hidden': 'true' }, '⋮'));
      const el = h('div', { class: 'blk-row', role: 'listitem', 'data-id': String(r.id), 'data-kind': r.kind, 'data-cat': String(r.category || '') }, main, more);
      el.style.setProperty('--d', String(Math.min(r.depth, 6)));
      el.style.setProperty('--c', hex6(fills.get(r.id)));
      if (r.err) el.classList.add('err'); else if (r.warn) el.classList.add('warn');
      if (r.id === this.sel) el.classList.add('sel');
      if (changed) el.classList.add('land');
      main.addEventListener('click', () => this.openSheet(r.id));
      more.addEventListener('click', (e) => { e.stopPropagation(); this.openMenu(r, more); });
      this.list.append(el);
    }
    this.list.scrollTop = keep;
    this.liveId = 0;
    this.v.root.dataset.rows = String(rows.length);
    if (this.v.followState) this.live(this.v.followState, false);
  }

  /** The playhead: the row that sounds is lit; with follow on it is kept in view (unless the user has scrolled it away: followPause). */
  live(state, scroll) {
    if (!this.rows.length) return;
    const on = liveRows(this.rows, state);
    for (const el of this.list.children) el.classList.toggle('live', on.has(Number(el.dataset.id)));
    const first = this.rows.find((r) => on.has(r.id));
    const id = first ? first.id : 0;
    if (scroll && id && id !== this.liveId && !this.sheetOpen) {
      const el = this.list.querySelector(`[data-id="${id}"]`);
      if (el && typeof el.scrollIntoView === 'function') el.scrollIntoView({ block: 'center', behavior: this.v._reduced() ? 'auto' : 'smooth' });
    }
    this.liveId = id;
  }

  // ---- a row's menu -------------------------------------------------------------------------------------------------------

  openMenu(r, anchor) {
    this.closeMenu();
    this.sel = r.id;
    this._markSel();
    const acts = [['add', 'Add below'], ['duplicate', 'Duplicate'], ['copy', 'Copy'], ['delete', 'Delete']];
    const el = h('div', { class: 'blk-m-menu', role: 'menu' }, ...acts.map(([k, t]) => h('button', { type: 'button', role: 'menuitem', class: k === 'delete' ? 'tb danger' : 'tb', 'data-act': k }, t)));
    el.addEventListener('click', (e) => {
      const b = e.target.closest('button');
      if (!b) return;
      const k = b.dataset.act;
      this.closeMenu();
      if (k === 'add') this.openAdd();
      else if (this.v.ws) this.v._apply(this.v.ws.act(r.id, k));
    });
    const row = anchor.closest('.blk-row');
    row.append(el);
    this.menuEl = el;
    el.querySelector('button').focus({ preventScroll: true });
  }

  closeMenu() {
    if (this.menuEl) { this.menuEl.remove(); this.menuEl = null; }
  }

  _markSel() {
    for (const el of this.list.children) el.classList.toggle('sel', Number(el.dataset.id) === this.sel);
  }

  // ---- the editing sheet --------------------------------------------------------------------------------------------------

  openSheet(id) {
    const v = this.v;
    if (!v.ws || typeof v.ws.set_focus !== 'function') return;
    this.closeMenu();
    this.sel = id;
    this._markSel();
    this.sheetOpen = true;
    v.root.classList.add('sheet');
    this.sheetHd.hidden = false;
    this.scrim.hidden = false;
    document.documentElement.classList.add('blk-sheet-open');
    v._manual();
    v.refocus = true;
    v._resize(); // the canvas is on screen now: its size is the sheet's
    v._apply(v.ws.set_focus(id));
    v.draw();
    this.crumbs();
  }

  /** The sheet is as tall as the piece in it needs (a step grid is one short row), up to 62% of the screen. */
  fit(bounds, zoom) {
    if (!bounds || !(zoom > 0)) return;
    const px = Math.round(Math.min(window.innerHeight * 0.62, Math.max(300, (bounds.h + 40) * zoom + 28 + 150)));
    document.documentElement.style.setProperty('--sheet-h', `${px}px`);
  }

  closeSheet() {
    if (!this.sheetOpen) return;
    const v = this.v;
    this.sheetOpen = false;
    v._closeField(false);
    v._closeMenu();
    if (v.ws && typeof v.ws.set_focus === 'function') { try { v._apply(v.ws.set_focus(0)); } catch { /* an older package */ } }
    v.root.classList.remove('sheet');
    this.sheetHd.hidden = true;
    this.scrim.hidden = this.addOpen ? false : true;
    document.documentElement.classList.remove('blk-sheet-open');
    this.sig = ''; // the layout of the whole program comes next: rebuild from it (an edit may have changed any row)
    v.refocus = true;
    v.draw();
    const el = this.list.querySelector(`[data-id="${this.sel}"] .blk-row-main`);
    if (el) el.focus({ preventScroll: true });
  }

  /** The sheet's breadcrumb from the last layout's crumbs: the program, then each piece in; a tap on a name goes there. The branch the view came up from stays to the right, dimmed: a tap goes back down. */
  crumbs() {
    const v = this.v;
    this.crumbBox.textContent = '';
    const all = Array.isArray(v.crumbs) ? v.crumbs : [];
    const path = all.filter((c) => !c.ahead);
    all.forEach((c, i) => {
      const cur = !c.ahead && i === path.length - 1;
      const name = c.piece_id === 0 ? 'Program' : String(c.label || '').slice(0, 24);
      if (i) this.crumbBox.append(h('span', { class: 'blk-crumb-sep', 'aria-hidden': 'true' }, '›'));
      if (cur) { this.crumbBox.append(h('b', { class: 'blk-crumb cur', 'aria-current': 'location' }, name)); return; }
      const b = h('button', { type: 'button', class: c.ahead ? 'blk-crumb ahead' : 'blk-crumb' }, name);
      b.addEventListener('click', () => {
        if (c.piece_id === 0) this.closeSheet();
        else { v.refocus = true; v._manual(); v._apply(v.ws.set_focus(c.piece_id)); }
      });
      this.crumbBox.append(b);
    });
    this.crumbBox.setAttribute('aria-label', `Where you are: ${backLabel(all)}`);
    const nav = v.nav || {};
    this.navBack.disabled = !nav.back;
    this.navFwd.disabled = !nav.forward;
  }

  /** After a layout: the sheet follows the workspace's focus (it left the focus by a crumb or Escape: the sheet goes). */
  afterLayout() {
    if (this.sheetOpen) {
      if (this.v.focus == null) { this.sheetOpen = false; this.closeSheetQuiet(); } else this.crumbs();
    }
  }

  closeSheetQuiet() {
    const v = this.v;
    v.root.classList.remove('sheet');
    this.sheetHd.hidden = true;
    if (!this.addOpen) this.scrim.hidden = true;
    document.documentElement.classList.remove('blk-sheet-open');
    this.sig = '';
    v.draw();
  }

  // ---- the add sheet --------------------------------------------------------------------------------------------------------

  openAdd() {
    const v = this.v;
    if (!v.ws || typeof v.ws.palette_items !== 'function') return;
    this.closeMenu();
    let items = [];
    try { items = JSON.parse(v.ws.palette_items()); } catch { items = []; }
    this.groups = groupTemplates(items);
    if (!this.group || !this.groups.some((g) => g.group === this.group)) this.group = (this.groups.find((g) => g.group === 'Blocks') || this.groups[0] || {}).group;
    this._fillAdd();
    const at = this.rows.find((r) => r.id === this.sel);
    this.addTitle.textContent = at ? `Add after “${(at.head || at.kind).slice(0, 28)}”` : 'Add at the end';
    this.addOpen = true;
    this.addSheet.hidden = false;
    this.scrim.hidden = false;
    document.documentElement.classList.add('blk-sheet-open');
  }

  _fillAdd() {
    this.addTabs.textContent = '';
    for (const g of this.groups) {
      const b = h('button', { type: 'button', role: 'tab', class: 'blk-add-tab', 'aria-selected': String(g.group === this.group) }, g.group);
      b.addEventListener('click', () => { this.group = g.group; this._fillAdd(); });
      this.addTabs.append(b);
    }
    this.addList.textContent = '';
    const g = this.groups.find((x) => x.group === this.group);
    for (const it of (g && g.items) || []) {
      const b = h('button', { type: 'button', class: 'blk-add-item', role: 'listitem' }, h('code', {}, it.text.split('\n')[0] + (it.text.includes('\n') ? ' …' : '')));
      b.addEventListener('click', () => this._insert(it));
      this.addList.append(b);
    }
  }

  _insert(it) {
    const v = this.v;
    if (!v.ws) return;
    let raw;
    try { raw = v.ws.insert_template(it.id, this.sel || 0); } catch (e) { console.warn('beatscript: blocks insert', e); return; }
    const fx = v._apply(raw);
    if (fx && !fx.error && !fx.snapRejected) this.closeAdd();
  }

  closeAdd() {
    if (!this.addOpen) return;
    this.addOpen = false;
    this.addSheet.hidden = true;
    if (!this.sheetOpen) { this.scrim.hidden = true; document.documentElement.classList.remove('blk-sheet-open'); }
    this.addBtn.focus({ preventScroll: true });
  }
}
