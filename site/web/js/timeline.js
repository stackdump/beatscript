// The Timeline view: the program as sections, lanes and blocks, READ-ONLY, with a playhead that follows the running program.
// What it draws is the engine's timeline of the text in the editor (BeatscriptTimeline, djlive::view: the view's bytes are
// the ones the booth embeds); timeline-model.js turns it into rows and keeps the page's own geometry; this file builds the DOM
// from it and moves the playhead each frame. It is shown from the header's view switch beside Code and Blocks (blocks.js owns
// the switch).
//
// The engine answers everything about the program: the view (how far to draw, the song's length and seconds), the section under
// the playhead, where the playhead is drawn (a song held to its length, a program that plays on round its drawing) and the bar
// a tap lands on. Nothing here edits the program: no drag, resize, split, mute, solo or bake, no draft / apply bar
// (docs/TIMELINE.md §8.8: the editor is the desktop's). A tap on the lanes seeks, as the booth's does, when what plays can seek:
// a render of this very program (the Render source), which goes to the start of the tapped bar at the second the program's
// clock gives it (the engine's BeatscriptClock: its tempo map), so the tap, the playhead and the header are on one clock. The
// engine and the stream cannot start from a bar yet: there a tap says what would seek, with a button for it. A render holds at
// most 256 bars / 600 s; the bars after it are shaded and a tap there is refused, in words. A mouse shows the bar and section
// under the pointer; after a seek the bar and section it went to show for a moment, so a mis-tap is easy to see and redo.
//
// Phones: the lanes are laid out for landscape. In portrait a compact fallback is drawn with a "Rotate for timeline" hint
// over it; screen.orientation.lock('landscape') is tried only in an installed PWA or fullscreen, and a refusal is ignored. On
// its side a short screen draws the lanes thin. Desktop is unchanged by any of that.

import { h } from './util.js';
import {
  drawing, songPosition, barPx, rulerBars, barAtX, isTap, followScroll, timelineLayout, shouldLockLandscape, ROTATE_HINT,
  whereLabel, renderCutNote, seekHint, SEEK_SHOW_MS,
} from './timeline-model.js';

const LABEL_W = { full: 120, short: 120, compact: 64 };
/** No frame for this long: the program is not playing any more, the playhead goes. */
const STALE_MS = 700;
/** While it plays, how long the playhead waits at a bar it was sent to for the runtime to report it. */
const CATCH_UP_MS = 1500;
/** A seek lands this far into its bar (s): inside it whatever a media clock rounds (an audio element's time is coarser). */
const INTO_BAR_S = 0.001;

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
    this.tl = null; // the engine's Timeline of goodText (app.programTimeline: the page keeps it, and frees it)
    this.goodText = null; // the text the drawn view is of
    this.note = '';
    this.px = 0;
    this.step = 0; // the ruler's step, from the engine
    this.labelW = LABEL_W.full;
    this.layout = 'full';
    this.head = null; // the playhead's bar, or null
    this.target = null; // a bar a tap sent the render to, until the runtime reports it: {bar, at}
    this.lastFrame = 0;
    this.locked = false;
    this.userScrolled = 0; // when the person last scrolled the lanes by hand (the follow waits a little after)
    this.press = null; // a press on the lanes that may be a tap
    this.seeks = 0; // taps that sought (the browser test reads it)
    this.hinted = null; // the words of the last hint a tap brought up
    this.cut = 0; // the bars of the render the shading was drawn for (0: none)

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
    // a mouse: the bar and section under the pointer
    this.scroller.addEventListener('pointermove', (e) => this._hover(e));
    this.scroller.addEventListener('pointerleave', () => this._hover(null));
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
      if (this.shown && this.head != null && performance.now() - this.lastFrame > STALE_MS && !this._holding()) this._setHead(null);
      if (this.shown) this._syncSeekable();
    }, 400);
    // for the browser tests (site/test/timeline-browser.mjs) and the gate (the view's bytes)
    window.__timeline = () => ({
      shown: this.shown, layout: this.layout, note: this.note, hint: !this.hint.hidden, playhead: this.head,
      bars: this.model ? this.model.bars : 0, songBars: this.model ? this.model.songBars : null, seconds: this.model ? this.model.seconds : null,
      px: this.px, step: this.step, json: this.json, cid: this.model ? this.model.cid : null,
      seekable: this.canSeek(), seeks: this.seeks, seekHint: this.hinted, cut: this.cut, target: this.target ? this.target.bar : null,
      flash: this.flashEl && !this.flashEl.hidden ? this.flashEl.textContent : null,
      corner: this.cornerEl ? this.cornerEl.textContent : null,
      lanes: this.model ? this.model.lanes.map((l) => ({ id: l.id, label: l.label, kind: l.kind, blocks: l.blocks.map((b) => ({ label: b.label, kind: b.kind, start: b.start, bars: b.bars })), chips: l.chips.length, chipAt: l.chips.map((c) => c.at) })) : [],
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
      this._hideHint();
    }
  }

  // ---- the program ----------------------------------------------------------------------------------------------------------

  /** The engine's Timeline of the drawn text, asked again of the page if the page let it go. */
  _tl() {
    if (this.tl && this.tl.freed && this.goodText != null) {
      try { this.tl = this.app.programTimeline(this.goodText); } catch { this.tl = null; }
    }
    return this.tl && !this.tl.freed ? this.tl : null;
  }

  /** Nothing drawn: never another program's lanes under this one's name. */
  _clear() {
    this.model = null;
    this.json = null;
    this.tl = null;
    this.goodText = null;
    this.target = null;
    this.head = null;
  }

  /** Ask the engine for the Timeline of the text in the editor again (after a check, or on show). */
  refresh() {
    const bs = this.app.beatscript;
    const text = this.app.editor ? this.app.editor.text : '';
    this.noteEl.title = '';
    if (!bs) {
      this._clear();
      this.note = 'The language module is still loading.';
    } else if (!bs.newTimeline || !bs.rulerStep) {
      this._clear();
      this.note = 'Reload the page to get the Timeline: this page’s language module is older than it.';
    } else if (text === this.goodText && this.model && this._tl()) {
      this.note = ''; // the same text: the same view
    } else {
      let tl = null;
      let err = null;
      try { tl = this.app.programTimeline(text); } catch (e) { err = e; }
      let model = null;
      let json = null;
      if (tl) {
        try { json = tl.json(); model = drawing(JSON.parse(json), { beatsPerBar: this.app.beatscript && this.app.beatscript.beatsPerBar }); } catch (e) { err = e; model = null; }
      }
      if (model) {
        this.model = model;
        this.json = json;
        this.tl = tl;
        this.goodText = text;
        this.note = '';
      } else {
        this._clear();
        // words for people; the engine's own (line:col) is the note's tooltip
        if (err && err.message) this.noteEl.title = err.message;
        const r = this.app.reportText === text ? this.app.report : null;
        if (!r) this.note = 'Checking the code…';
        else if (Array.isArray(r.waiting) && r.waiting.length) this.note = 'Fetching the programs this one uses: it draws when they are here.';
        else if (r.ok) this.note = 'The Timeline can’t draw this program yet.';
        else this.note = 'This code doesn’t check yet, so there is nothing to draw: Code shows what to fix.';
      }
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

  /** The bars a render of the drawn program holds when it holds less than the drawing (0: it holds it all, or none plays). */
  _renderCut() {
    const p = this.app.player;
    const m = this.model;
    if (!m || !p || p.kind !== 'render' || p.cid !== m.cid || !(p.renderedBars > 0)) return 0;
    return p.renderedBars < (m.songBars || m.bars) ? p.renderedBars : 0;
  }

  draw() {
    if (!this.shown) return;
    this.noteEl.hidden = !this.note;
    this.noteEl.textContent = this.note;
    const m = this.model;
    this.cut = this._renderCut();
    if (!m) { this.grid.replaceChildren(); this.ph = null; this.cornerEl = null; this.flashEl = null; this.hoverEl = null; this.guideEl = null; this._syncSeekable(); return; }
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
    // the corner says the song from the same view it draws: its bars, and on the ruler's row under them its seconds (a program
    // that plays on has neither). Two short lines, so a narrow label column shows both whole: a tooltip is nothing to a finger
    const bars = m.songBars == null ? 'plays on' : `${m.songBars} bars`;
    const time = m.songBars != null && m.seconds != null ? mmss(m.seconds) : '';
    const corner = time ? `${bars} · ${time}` : bars;
    this.cornerEl = h('div', { class: 'tl-lab tl-corner', title: corner }, bars, time ? h('span', { class: 'sr' }, ` · ${time}`) : null);
    const head = h('div', { class: 'tl-row tl-head' }, this.cornerEl, h('div', { class: 'tl-track' }, ...secs));
    const ruler = h('div', { class: 'tl-row tl-ruler', 'aria-hidden': 'true' }, h('div', { class: 'tl-lab tl-time', title: corner }, time), h('div', { class: 'tl-track' }, ...ticks));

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
            class: `tl-chip${i ? ' rep' : ''}${c.bars ? ' span' : ''}${c.sub ? ' sub' : ''}`, title: c.title, ...(i ? { 'aria-hidden': 'true' } : { 'aria-label': c.title }),
            style: { left: x(bar), width: c.bars && !i ? w(c.bars) : null },
          }, i ? null : h('span', null, c.call || c.label)));
        });
      }
      return h('div', { class: `tl-row tl-lane k-${lane.kind}`, 'data-lane': lane.id },
        h('div', { class: 'tl-lab', title: lane.label }, lane.label),
        h('div', { class: 'tl-track' }, ...kids));
    });
    const empty = m.lanes.length ? null : h('div', { class: 'tl-empty' }, 'Nothing is placed yet: a deck line or a section draws a lane.');
    // past the song's end (a chip placed after it), and past what a render of it holds: shaded, said in words
    const veils = [];
    if (m.songBars != null && m.bars > m.songBars) {
      veils.push(h('div', { class: 'tl-veil past', title: `After the song’s end (bar ${m.songBars})`, style: { left: `${this.labelW + m.songBars * px}px`, width: x(m.bars - m.songBars) } }));
    }
    if (this.cut > 0) {
      const from = this.cut;
      veils.push(h('div', { class: 'tl-veil cut', title: renderCutNote(this.cut, m.songBars || m.bars), style: { left: `${this.labelW + from * px}px`, width: x(m.bars - from) } },
        h('span', null, `not in the render (it stops at bar ${this.cut})`)));
    }
    this.hoverEl = h('div', { class: 'tl-where hover', 'aria-hidden': 'true', hidden: true });
    this.guideEl = h('div', { class: 'tl-guide', 'aria-hidden': 'true', hidden: true });
    this.flashEl = h('div', { class: 'tl-where flash', role: 'status', 'aria-live': 'polite', hidden: true });
    this.ph = h('div', { class: 'tl-ph', 'aria-hidden': 'true', hidden: true });
    this.grid.replaceChildren(head, ruler, ...rows, ...(empty ? [empty] : []), ...veils, this.guideEl, this.hoverEl, this.flashEl, this.ph);
    this._lit = undefined;
    this._syncSeekable();
    this._placeHead();
  }

  // ---- a tap seeks ----------------------------------------------------------------------------------------------------------

  /** What plays can go to a bar of the drawn program: a render of this very program (same CID) that has its audio. */
  canSeek() {
    const p = this.app.player;
    const m = this.model;
    return !!(m && this._tl() && p && p.kind === 'render' && typeof p.seek === 'function' && typeof p.secondsAt === 'function'
      && p.cid === m.cid && p.renderedBars > 0 && ['playing', 'paused', 'ended'].includes(p.state));
  }

  _syncSeekable() {
    const on = this.canSeek() ? 'on' : 'off';
    if (this.root.dataset.seek !== on) this.root.dataset.seek = on;
    // a render that came (or went) changes what is shaded
    if (this.model && this._renderCut() !== this.cut) this.draw();
    // a hint that is answered (the render plays now) goes
    if (this.hinted && on === 'on' && !this._hintStill) this._hideHint();
  }

  _down(e) {
    if ((e.button && e.button !== 0) || !e.isPrimary) { this.press = null; return; }
    const sc = this.scroller;
    this.press = { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now(), left: sc.scrollLeft, top: sc.scrollTop };
  }

  /** The bar (from 0, fractional) under a pointer on a row's bars; null on a label, below the last lane, or off the lanes. */
  _barUnder(e) {
    const t = e && e.target && e.target.closest ? e.target : null;
    // the section strip, the ruler and the lanes are rows; the empty space under the last lane is not, nor are the labels
    if (!t || !t.closest('.tl-row') || t.closest('.tl-lab')) return null;
    return barAtX(e.clientX - this.grid.getBoundingClientRect().left - this.labelW, this.px);
  }

  _up(e) {
    const p = this.press;
    this.press = null;
    if (!p || p.id !== e.pointerId || !this.model) return;
    const sc = this.scroller;
    const still = isTap({ dx: e.clientX - p.x, dy: e.clientY - p.y, ms: performance.now() - p.t, scrolled: Math.abs(sc.scrollLeft - p.left) + Math.abs(sc.scrollTop - p.top) });
    if (!still) return;
    const bar = this._barUnder(e);
    // the lanes, as far as the song goes (what is drawn after its end, shaded, is not in it)
    if (bar == null || bar >= this.model.bars || (this.model.songBars != null && bar >= this.model.songBars)) return;
    if (!this.seekBar(bar)) this._hintFor(bar);
  }

  /** Go to the start of the bar `bar` (from 0, fractional) is in, when what plays can: true if it did. */
  seekBar(bar) {
    if (!this.canSeek()) return false;
    const tl = this._tl();
    const p = this.app.player;
    const to = tl.snapBar(bar);
    // the render holds so many bars: a bar after them is not in it (refused, in words, by the caller)
    if (!(to < p.renderedBars)) return false;
    // the second the program's clock puts the bar at: the engine's, which the render's grid, its playhead and the header run on
    const secs = p.secondsAt(to);
    if (!Number.isFinite(secs)) return false;
    p.seek(Math.min(secs + INTO_BAR_S, Math.max(secs, p.duration - INTO_BAR_S)));
    this.seeks++;
    this._hideHint();
    // the playhead goes there at once, and stays (paused, or while the runtime catches up) until the runtime reports it
    this.lastFrame = performance.now();
    this.target = { bar: to, at: performance.now() };
    this._setHead(to);
    this._flash(to);
    return true;
  }

  /** The playhead is held at a bar a tap sent it to: paused, or for a moment while the runtime catches up. */
  _holding() {
    const t = this.target;
    if (!t) return false;
    const p = this.app.player;
    return !!(p && p.kind === 'render' && (p.state === 'paused' || performance.now() - t.at < CATCH_UP_MS));
  }

  // ---- what the page says about a tap ---------------------------------------------------------------------------------------

  /** A still tap that did not seek: say what would, with a button for it (once for the same words, until it is answered). */
  _hintFor(bar) {
    const app = this.app;
    const p = app.player;
    const m = this.model;
    const s = seekHint({
      pref: app.sourcePref, canRender: app.canRender(app.reportText === app.editor.text ? app.report : null), rendering: !!(app.pendingPlayer && app.pendingPlayer.kind === 'render'), playing: app.isPlaying(),
      render: !!(p && p.kind === 'render'), same: !!(p && m && p.cid === m.cid), bar, renderedBars: p && p.kind === 'render' ? p.renderedBars : 0,
    });
    // the same words once while they are up (the page may have put its own strip up since: then again)
    if (!s || (s.text === this.hinted && this.app.bannerFrom() === 'timeline')) return;
    this.hinted = s.text;
    this._hintStill = s.action == null && /stops at bar/.test(s.text);
    const actions = [];
    // Use render: the Render source, and the program played from it (setSourcePref switches what plays; else Play)
    if (s.action === 'render') actions.push({ label: 'Use render', primary: true, run: () => { this._hideHint(); const was = app.isPlaying(); app.setSourcePref('render'); if (!was) app.play('eval'); } });
    if (s.action === 'play') actions.push({ label: 'Play', primary: true, run: () => { this._hideHint(); app.play('eval'); } });
    actions.push({ label: 'Not now', run: () => this._hideHint() });
    app.banner({ kind: 'info', html: [h('span', { class: 'grow' }, s.text)], actions, from: 'timeline' });
  }

  _hideHint() {
    if (!this.hinted) return;
    this.hinted = null;
    this._hintStill = false;
    // only the strip this view put up (another part of the page may have put its own up since)
    if (this.app.bannerFrom() === 'timeline') this.app.banner(null);
  }

  /** A mouse over the lanes: the bar a click would go to and its section, at the pointer. */
  _hover(e) {
    const el = this.hoverEl;
    const g = this.guideEl;
    if (!el || !g) return;
    const fine = e && e.pointerType === 'mouse' && !this.press;
    const bar = fine && this.model ? this._barUnder(e) : null;
    const tl = this._tl();
    if (bar == null || !tl || bar >= this.model.bars) { el.hidden = true; g.hidden = true; return; }
    const at = tl.snapBar(bar);
    this._placeWhere(el, at);
    g.style.transform = `translateX(${this.labelW + at * this.px}px)`;
    g.style.width = `${Math.max(2, this.px)}px`;
    g.hidden = false;
  }

  /** `bar 13 · build`: a bar (from 0) and the section the engine says it is in. */
  _where(bar) {
    const tl = this._tl();
    const i = tl ? tl.sectionAt(bar) : -1;
    const s = i >= 0 && this.model ? this.model.sections[i] : null;
    return whereLabel(bar, s ? s.name : '');
  }

  /** A bar's words at the bar, on its right (near the end of the lanes, on its left: they never widen the lanes). */
  _placeWhere(el, bar) {
    el.textContent = this._where(bar);
    el.style.left = `${this.labelW + bar * this.px}px`;
    el.classList.toggle('end', this.model ? (this.model.bars - bar) * this.px < 160 : false);
    el.hidden = false;
  }

  /** After a seek: the bar and section it went to, for a moment. */
  _flash(bar) {
    const el = this.flashEl;
    if (!el) return;
    this._placeWhere(el, bar);
    clearTimeout(this._flashT);
    this._flashT = setTimeout(() => { el.hidden = true; }, SEEK_SHOW_MS);
  }

  // ---- the playhead ---------------------------------------------------------------------------------------------------------

  /** Each frame of the page (app.js renderFrame): the runtime's status says where the song is; the engine where to draw it. */
  frame(f) {
    this.lastFrame = performance.now();
    this._syncSeekable();
    const fresh = f && f.evalText != null ? f.evalText === this.goodText : true;
    const pos = fresh && f ? songPosition(f.status, f.marks) : null;
    const tl = this._tl();
    let bar = pos != null && tl ? tl.playhead(pos) : null;
    const t = this.target;
    if (t) {
      // the runtime has reached the bar a tap sent it to (forward or back): it leads again; until then the playhead waits there
      if (bar != null && bar >= t.bar - 0.01 && bar < t.bar + 1.5) this.target = null;
      else if (this._holding()) bar = t.bar;
      else this.target = null;
    }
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
    const tl = this._tl();
    this._litSection(tl ? tl.sectionAt(this.head) : -1);
    // Follow (the header's button, L) keeps it in view while it plays, unless the lanes were scrolled by hand a moment ago
    const follow = !this.app.follow || this.app.follow.on;
    if (follow && performance.now() - this.userScrolled > 3000) {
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
