// The Timeline view: the program as sections, lanes and blocks, READ-ONLY, with a playhead that follows the running program.
// What it draws is the engine's timeline view of the text in the editor (`beatscript_timeline_view`, djlive::view: the same
// bytes the booth embeds); timeline-model.js turns it into rows and keeps the page's own geometry; this file builds the DOM
// from it and moves the playhead each frame. It is shown from the header's view switch beside Code and Blocks (blocks.js owns
// the switch).
//
// Nothing here edits the program: no drag, resize, split, mute, solo or bake, no draft / apply bar (docs/TIMELINE.md §8.8:
// the editor is the desktop's). A tap on the lanes seeks, as the booth's does, when what plays can seek: a render of this very
// program (the Render source), which goes to the start of the tapped bar (`beatscript_snap_bar`, then `beatscript_bar_seconds`
// through the program's tempo). The engine and the stream cannot start from a bar yet, so there a tap does nothing.
//
// Phones: the lanes are laid out for landscape. In portrait a compact fallback is drawn with a "Rotate for timeline" hint
// over it; screen.orientation.lock('landscape') is tried only in an installed PWA or fullscreen, and a refusal is ignored.
// Desktop is unchanged by any of that.

import { h } from './util.js';
import {
  drawing, playheadBar, sectionAt, barPx, rulerBars, barAtX, isTap, followScroll, timelineLayout, shouldLockLandscape, ROTATE_HINT,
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
    this.model = null; // timeline-model.js drawing() of the view
    this.json = null; // the engine's view, as it gave it (the gate hashes these bytes)
    this.goodText = null; // the text the drawn view is of
    this.note = '';
    this.px = 0;
    this.step = 0; // the ruler's step, from the engine
    this.labelW = LABEL_W.full;
    this.layout = 'full';
    this.head = null; // the playhead's bar, or null
    this.lastFrame = 0;
    this.locked = false;
    this.userScrolled = 0; // when the person last scrolled the lanes by hand (the follow waits a little after)
    this.press = null; // a press on the lanes that may be a tap
    this.seeks = 0; // taps that sought (the browser test reads it)

    this.hint = h('div', { class: 'tl-hint', role: 'status', hidden: true }, h('span', { class: 'tl-rot', 'aria-hidden': 'true' }, '⟳'), ROTATE_HINT);
    this.noteEl = h('div', { class: 'tl-note', role: 'status', hidden: true });
    this.grid = h('div', { class: 'tl-grid' });
    this.scroller = h('div', { class: 'tl-scroll' }, this.grid);
    this.root.replaceChildren(this.hint, this.noteEl, this.scroller);
    this.root.setAttribute('role', 'region');
    this.root.setAttribute('aria-label', 'Timeline (read-only): the program’s sections and lanes, and where it is playing');

    this.scroller.addEventListener('scroll', () => { if (!this._scrolling) this.userScrolled = performance.now(); }, { passive: true });
    // a still tap seeks; a press that moves is the lanes scrolling (the browser's pan cancels it), never an edit
    this.scroller.addEventListener('pointerdown', (e) => this._down(e));
    this.scroller.addEventListener('pointerup', (e) => this._up(e));
    this.scroller.addEventListener('pointercancel', () => { this.press = null; });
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
      if (this.shown) this._syncSeekable();
    }, 400);
    // for the browser tests (site/test/timeline-browser.mjs) and the gate (the view's bytes)
    window.__timeline = () => ({
      shown: this.shown, layout: this.layout, note: this.note, hint: !this.hint.hidden, playhead: this.head,
      bars: this.model ? this.model.bars : 0, px: this.px, step: this.step, json: this.json, cid: this.model ? this.model.cid : null,
      seekable: this.canSeek(), seeks: this.seeks,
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

  /** Ask the engine for the view of the text in the editor again (after a check, or on show). */
  refresh() {
    const bs = this.app.beatscript;
    const text = this.app.editor ? this.app.editor.text : '';
    if (!bs) {
      this.note = 'The language module is still loading.';
    } else if (!bs.timelineView || !bs.rulerStep) {
      this.model = null;
      this.json = null;
      this.note = 'This page’s module has no timeline yet: reload to get the new one.';
    } else if (text === this.goodText && this.model) {
      this.note = ''; // the same text: the same view
    } else {
      let json = null;
      let err = null;
      try { json = bs.timelineView(text); } catch (e) { err = e; }
      const model = json ? drawing(JSON.parse(json)) : null;
      if (model) {
        this.model = model;
        this.json = json;
        this.goodText = text;
        this.note = '';
      } else if (this._checks(text)) {
        // the page's own check takes it (it has the programs it imports to hand); the view is checked with nothing to look up in
        this.note = `The timeline cannot draw this program yet${err && err.message ? ` (${err.message})` : ''}${this.model ? ': it shows the last one it could' : ''}.`;
      } else if (this.model) {
        this.note = 'The text does not check: the timeline shows the last version that did.';
      } else {
        this.note = 'Fix the problems in the code and the timeline draws it.';
      }
    }
    this.draw();
  }

  /** The page's last check of `text` said it is fine. */
  _checks(text) {
    const app = this.app;
    return app.reportText === text && !!(app.report && app.report.ok);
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

    // the section strip and the ruler (its step is the engine's: labels far enough apart to read, bars from 1 for people)
    const secs = m.sections.map((s, i) => h('div', {
      class: `tl-sec s${s.shade}`, 'data-i': String(i), title: `${s.name} · bars ${s.start + 1}–${s.start + s.bars}`,
      style: { left: x(s.start), width: w(s.bars) },
    }, h('span', null, s.name)));
    this.step = this.app.beatscript.rulerStep(px);
    const ticks = rulerBars(m.bars, this.step).map((b) => h('span', { class: 'tl-tick', style: { left: x(b) } }, b < m.bars ? String(b + 1) : ''));
    const secsTotal = this._checks(this.goodText) ? mmss(this.app.report.seconds) : '';
    const corner = m.playsOn ? 'plays on' : `${m.songBars} bars${secsTotal ? ` · ${secsTotal}` : ''}`;
    const head = h('div', { class: 'tl-row tl-head' },
      h('div', { class: 'tl-lab tl-corner', title: corner }, corner),
      h('div', { class: 'tl-track' }, ...secs));
    const ruler = h('div', { class: 'tl-row tl-ruler', 'aria-hidden': 'true' }, h('div', { class: 'tl-lab' }), h('div', { class: 'tl-track' }, ...ticks));

    // the lanes
    const rows = m.lanes.map((lane) => {
      const kids = [];
      for (const s of m.sections) kids.push(h('div', { class: `tl-band s${s.shade}`, style: { left: x(s.start), width: x(s.bars) } }));
      for (const b of lane.blocks) {
        kids.push(h('div', {
          class: `tl-blk k-${b.kind}`, title: b.title, 'aria-label': b.title,
          style: { left: x(b.start), width: w(b.bars) },
        }, h('span', null, b.label)));
      }
      for (const c of lane.chips) {
        c.at.forEach((bar, i) => {
          kids.push(h('div', {
            class: `tl-chip${i ? ' rep' : ''}${c.bars ? ' span' : ''}`, title: c.title, ...(i ? { 'aria-hidden': 'true' } : { 'aria-label': c.title }),
            style: { left: x(bar), width: c.bars && !i ? w(c.bars) : null },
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
    this._syncSeekable();
    this._placeHead();
  }

  // ---- a tap seeks ----------------------------------------------------------------------------------------------------------

  /** What plays can go to a bar of the drawn program: a render of this very program (same CID) that has its audio. */
  canSeek() {
    const bs = this.app.beatscript;
    const p = this.app.player;
    const m = this.model;
    return !!(m && bs && bs.snapBar && bs.barSeconds && p && p.kind === 'render' && typeof p.seek === 'function'
      && p.cid === m.cid && ['playing', 'paused', 'ended'].includes(p.state));
  }

  _syncSeekable() {
    const on = this.canSeek() ? 'on' : 'off';
    if (this.root.dataset.seek !== on) this.root.dataset.seek = on;
  }

  _down(e) {
    if ((e.button && e.button !== 0) || !e.isPrimary) { this.press = null; return; }
    const sc = this.scroller;
    this.press = { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now(), left: sc.scrollLeft, top: sc.scrollTop };
  }

  _up(e) {
    const p = this.press;
    this.press = null;
    if (!p || p.id !== e.pointerId || !this.model) return;
    const sc = this.scroller;
    const still = isTap({ dx: e.clientX - p.x, dy: e.clientY - p.y, ms: performance.now() - p.t, scrolled: Math.abs(sc.scrollLeft - p.left) + Math.abs(sc.scrollTop - p.top) });
    // a tap on a lane's or the corner's label is not on the bars
    if (!still || (e.target && e.target.closest && e.target.closest('.tl-lab'))) return;
    const bar = barAtX(e.clientX - this.grid.getBoundingClientRect().left - this.labelW, this.px);
    if (bar != null) this.seekBar(bar);
  }

  /** Go to the start of the bar `bar` (from 0, fractional) is in, when what plays can: true if it did. */
  seekBar(bar) {
    if (!this.canSeek()) return false;
    const bs = this.app.beatscript;
    const p = this.app.player;
    const to = bs.snapBar(bar, this.model.songBars || this.model.bars);
    let secs;
    try { secs = bs.barSeconds(p.text, to); } catch { return false; }
    if (!Number.isFinite(secs)) return false;
    p.seek(secs);
    this.seeks++;
    // the playhead goes there at once; the next frame says where the run is
    this.lastFrame = performance.now();
    this._setHead(to);
    return true;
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
