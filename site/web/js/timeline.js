// The Timeline view: the program as sections, lanes and blocks, READ-ONLY, with a playhead that follows the running program.
// Its model (what to draw, where the playhead is, the phone's layout) is timeline-model.js; this file only builds the DOM
// from it and moves the playhead each frame. It is shown from the header's view switch beside Code and Blocks
// (blocks.js owns the switch), and draws the checker's `timeline` report of the text in the editor: the wasm's check,
// the same report `/api/check` and the MCP check give.
//
// Nothing here edits the program: no drag, resize, split, mute, solo or bake, no draft / apply bar (docs/TIMELINE.md §8.8:
// the editor is the desktop's). A block says where its text is in a tooltip; the text stays the code view's.
//
// Phones: the lanes are laid out for landscape. In portrait a compact fallback is drawn with a "Rotate for timeline" hint
// over it; screen.orientation.lock('landscape') is tried only in an installed PWA or fullscreen, and a refusal is ignored.
// Desktop is unchanged by any of that.

import { h } from './util.js';
import {
  timelineModel, playheadBar, sectionAt, barPx, followScroll, timelineLayout, shouldLockLandscape, ROTATE_HINT,
} from './timeline-model.js';

const LABEL_W = { full: 120, compact: 64 };
/** No frame for this long: the program is not playing any more, the playhead goes. */
const STALE_MS = 700;

function mmss(secs) {
  if (typeof secs !== 'number' || !Number.isFinite(secs)) return '';
  const t = Math.max(0, Math.round(secs));
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}

export class TimelineView {
  /** app: the page (app.js). root: the .tl element. */
  constructor(app, root) {
    this.app = app;
    this.root = root;
    this.shown = false;
    this.model = null;
    this.goodText = null; // the text the drawn model is of
    this.note = '';
    this.px = 0;
    this.labelW = LABEL_W.full;
    this.layout = 'full';
    this.head = null; // the playhead's bar, or null
    this.lastFrame = 0;
    this.locked = false;
    this.userScrolled = 0; // when the person last scrolled the lanes by hand (the follow waits a little after)

    this.hint = h('div', { class: 'tl-hint', role: 'status', hidden: true }, h('span', { class: 'tl-rot', 'aria-hidden': 'true' }, '⟳'), ROTATE_HINT);
    this.noteEl = h('div', { class: 'tl-note', role: 'status', hidden: true });
    this.grid = h('div', { class: 'tl-grid' });
    this.scroller = h('div', { class: 'tl-scroll' }, this.grid);
    this.root.replaceChildren(this.hint, this.noteEl, this.scroller);
    this.root.setAttribute('role', 'region');
    this.root.setAttribute('aria-label', 'Timeline (read-only): the program’s sections and lanes, and where it is playing');

    this.scroller.addEventListener('scroll', () => { if (!this._scrolling) this.userScrolled = performance.now(); }, { passive: true });
    app.on((type, data) => {
      if (!this.shown) return;
      if (type === 'check') this.refresh();
      else if (type === 'frame') this.frame(data);
    });
    if (typeof ResizeObserver === 'function') new ResizeObserver(() => { if (this.shown) this.draw(); }).observe(this.root);
    const relayout = () => { if (this.shown) { this._layoutSync(); this.draw(); } };
    window.addEventListener('resize', relayout);
    if (screen.orientation && screen.orientation.addEventListener) screen.orientation.addEventListener('change', relayout);
    // the playhead leaves when the frames stop (stop, the song ended, the tab hidden)
    this._stale = setInterval(() => {
      if (this.shown && this.head != null && performance.now() - this.lastFrame > STALE_MS) this._setHead(null);
    }, 400);
    // for the browser tests (site/test/timeline-browser.mjs)
    window.__timeline = () => ({
      shown: this.shown, layout: this.layout, note: this.note, hint: !this.hint.hidden, playhead: this.head,
      bars: this.model ? this.model.bars : 0, px: this.px,
      lanes: this.model ? this.model.lanes.map((l) => ({ id: l.id, label: l.label, kind: l.kind, blocks: l.blocks.map((b) => ({ label: b.label, kind: b.kind, start: b.start, bars: b.bars })), chips: l.chips.length })) : [],
      sections: this.model ? this.model.sections.map((s) => s.name) : [],
      handles: this.root.querySelectorAll('[draggable="true"], .tl-handle, input, select, textarea').length,
    });
  }

  setShown(on) {
    on = !!on;
    if (on === this.shown) return;
    this.shown = on;
    this.root.hidden = !on;
    document.documentElement.classList.toggle('view-timeline', on);
    if (on) {
      this._layoutSync();
      this._lock();
      this.refresh();
    } else {
      this._unlock();
      this._setHead(null);
    }
  }

  // ---- the program ----------------------------------------------------------------------------------------------------------

  /** Read the editor's check report again (after a check, or on show). */
  refresh() {
    const app = this.app;
    const text = app.editor ? app.editor.text : '';
    let rep = app.reportText === text ? app.report : null;
    if (!rep && app.beatscript) rep = app.runCheckNow();
    const m = rep && rep.ok ? timelineModel(rep, text) : null;
    if (m) {
      this.model = m;
      this.goodText = text;
      this.report = rep;
      this.note = '';
    } else if (rep && rep.ok && !rep.timeline) {
      this.model = null;
      this.note = 'This page’s checker has no timeline yet: reload to get the new one.';
    } else if (this.model) {
      this.note = 'The text does not check: the timeline shows the last version that did.';
    } else if (!app.beatscript) {
      this.note = 'The language module is still loading.';
    } else {
      this.note = 'Fix the problems in the code and the timeline draws it.';
    }
    this.draw();
  }

  // ---- drawing --------------------------------------------------------------------------------------------------------------

  _layoutSync() {
    const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
    this.layout = timelineLayout({ width: window.innerWidth, height: window.innerHeight, coarse });
    this.root.dataset.layout = this.layout;
    this.hint.hidden = this.layout !== 'compact';
    this.labelW = LABEL_W[this.layout] || LABEL_W.full;
  }

  draw() {
    if (!this.shown) return;
    this.noteEl.hidden = !this.note;
    this.noteEl.textContent = this.note;
    const m = this.model;
    if (!m) { this.grid.replaceChildren(); this.ph = null; return; }
    const avail = Math.max(0, this.scroller.clientWidth - this.labelW - 8);
    this.px = barPx(m.bars, avail);
    const px = this.px;
    const W = m.bars * px;
    this.grid.style.setProperty('--tl-label', `${this.labelW}px`);
    this.grid.style.width = `${this.labelW + W}px`;
    const x = (bar) => `${bar * px}px`;
    const w = (bars) => `${Math.max(2, bars * px - 2)}px`;

    // the section strip and the ruler
    const secs = m.sections.map((s, i) => h('div', {
      class: `tl-sec s${s.shade}`, 'data-i': String(i), title: `${s.name} · bars ${s.start + 1}–${s.start + s.bars}`,
      style: `left:${x(s.start)};width:${w(s.bars)}`,
    }, h('span', null, s.name)));
    const every = px >= 24 ? 4 : px >= 10 ? 8 : 16;
    const ticks = [];
    for (let b = 0; b <= m.bars; b += every) ticks.push(h('span', { class: 'tl-tick', style: `left:${x(b)}` }, b < m.bars ? String(b + 1) : ''));
    const total = this.report && typeof this.report.seconds === 'number' ? mmss(this.report.seconds) : '';
    const corner = m.playsOn ? 'plays on' : `${m.songBars} bars${total ? ` · ${total}` : ''}`;
    const head = h('div', { class: 'tl-row tl-head' },
      h('div', { class: 'tl-lab tl-corner', title: corner }, corner),
      h('div', { class: 'tl-track' }, ...secs));
    const ruler = h('div', { class: 'tl-row tl-ruler', 'aria-hidden': 'true' }, h('div', { class: 'tl-lab' }), h('div', { class: 'tl-track' }, ...ticks));

    // the lanes
    const rows = m.lanes.map((lane) => {
      const kids = [];
      for (const s of m.sections) kids.push(h('div', { class: `tl-band s${s.shade}`, style: `left:${x(s.start)};width:${x(s.bars)}` }));
      for (const b of lane.blocks) {
        kids.push(h('div', {
          class: `tl-blk k-${b.kind}`, title: b.title, 'aria-label': b.title,
          style: `left:${x(b.start)};width:${w(b.bars)}`,
        }, h('span', null, b.label)));
      }
      for (const c of lane.chips) {
        c.at.forEach((bar, i) => {
          kids.push(h('div', {
            class: `tl-chip${i ? ' rep' : ''}${c.bars ? ' span' : ''}`, title: c.title, ...(i ? { 'aria-hidden': 'true' } : { 'aria-label': c.title }),
            style: `left:${x(bar)}${c.bars && !i ? `;width:${w(c.bars)}` : ''}`,
          }, i ? null : h('span', null, c.call || c.label)));
        });
      }
      return h('div', { class: `tl-row tl-lane k-${lane.kind}`, 'data-lane': lane.id },
        h('div', { class: 'tl-lab', title: lane.label }, lane.label),
        h('div', { class: 'tl-track' }, ...kids));
    });
    const empty = m.lanes.length ? null : h('div', { class: 'tl-empty' }, 'Nothing is placed yet: a deck line or a section draws a lane.');
    this.ph = h('div', { class: 'tl-ph', 'aria-hidden': 'true', hidden: true });
    this.grid.replaceChildren(head, ruler, ...rows, ...(empty ? [empty] : []), this.ph);
    this._placeHead();
  }

  // ---- the playhead ---------------------------------------------------------------------------------------------------------

  /** Each frame of the page (app.js renderFrame): the runtime's status says where the song is. */
  frame(f) {
    this.lastFrame = performance.now();
    const fresh = f && f.evalText != null ? f.evalText === this.goodText : true;
    const bar = fresh && f ? playheadBar(f.status, this.model, f.marks) : null;
    this._setHead(bar);
  }

  _setHead(bar) {
    if (bar === this.head) return;
    this.head = bar;
    this._placeHead();
  }

  _placeHead() {
    const ph = this.ph;
    if (!ph) return;
    if (this.head == null || !this.model) {
      ph.hidden = true;
      this._litSection(-1);
      return;
    }
    const xpx = this.head * this.px;
    ph.hidden = false;
    ph.style.transform = `translateX(${this.labelW + xpx}px)`;
    this._litSection(sectionAt(this.model, this.head));
    // keep it in view while it plays, unless the lanes were scrolled by hand a moment ago
    if (performance.now() - this.userScrolled > 3000) {
      const sc = this.scroller;
      const view = sc.clientWidth - this.labelW;
      const want = followScroll(xpx, sc.scrollLeft, view, this.model.bars * this.px);
      if (Math.abs(want - sc.scrollLeft) > 1) {
        this._scrolling = true;
        sc.scrollLeft = want;
        requestAnimationFrame(() => { this._scrolling = false; });
      }
    }
  }

  _litSection(i) {
    if (i === this._lit) return;
    this._lit = i;
    for (const el of this.grid.querySelectorAll('.tl-sec')) el.classList.toggle('now', Number(el.dataset.i) === i);
  }

  // ---- landscape on a phone ---------------------------------------------------------------------------------------------------

  _lock() {
    const so = screen.orientation;
    const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
    const phone = coarse && Math.min(window.innerWidth, window.innerHeight) < 600;
    const standalone = (typeof matchMedia === 'function' && matchMedia('(display-mode: standalone)').matches) || navigator.standalone === true;
    const fullscreen = !!document.fullscreenElement;
    if (!shouldLockLandscape({ phone, standalone, fullscreen, canLock: !!(so && typeof so.lock === 'function') })) return;
    try {
      so.lock('landscape').then(() => { this.locked = true; }, () => { /* refused: the hint stays */ });
    } catch { /* not allowed here */ }
  }

  _unlock() {
    if (!this.locked) return;
    this.locked = false;
    try { screen.orientation.unlock(); } catch { /* nothing to undo */ }
  }
}
