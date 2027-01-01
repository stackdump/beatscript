// The landing: what a new visitor sees in the stage in place of the editor. One big Play (the transport's play and stop, kept
// in step), the track's name and its genre line, where the song is while it plays, Another one (the seeded generator, a random
// seed, the picked genre), a genre picker that generates in the genre it is set to, Likstatik and the other music boxes one tap away, and See the code.
// The editor stays behind See the code until it is chosen once (the `codeSeen` preference); `hide code` in the code view's
// header comes back here. Links, shared programs, an assistant's eval or load and a draft or a mark open the code view
// (app.js showCode).
//
// The pure parts (whether it shows, what it says, the generator's request) are landing-model.js; this file is the DOM, built
// with h() and the CSSOM (no inline style attributes or handlers: the page runs under a strict CSP).

import { h } from './util.js';
import { describeError } from './errors.js';
import { SEEDED_GENRES } from './station-model.js';
import { heroLabel, tempoOf, pickerGenre, anotherRequest, whereNow, genreLabel } from './landing-model.js';
import { LANDING_TRACK } from './landing-track.js';
import { generateAndPlay } from './generate.js';

// how long the genre picker waits after a key moved it before it generates: a run of arrow keys is one pick
const PICK_SETTLE_MS = 400;

export class Hero {
  /** app: the page (app.js). shown: whether this load opens on the hero (landing-model.js heroShows). */
  constructor(app, { shown = false } = {}) {
    this.app = app;
    this.shown = false;
    this.waiting = false; // Play pressed before the language module was here: it plays once the module is
    this.busy = false; // Another one, or a genre pick, under way: from the press until its track plays (or does not)
    this.lastGenre = 'trance';
    this.pickGenre = 'trance'; // the genre of the track under way while busy
    this._keyed = false; // the picker's last move was a key (its change waits to settle: PICK_SETTLE_MS)
    this._pickTimer = null;
    this._text = {};
    this.build();
    this.setShown(shown);
  }

  build() {
    const play = h('button', { type: 'button', class: 'hero-play', id: 'hero-play', 'aria-label': 'Play', title: 'Play' }, h('span', { class: 'hero-ic', 'aria-hidden': 'true' }));
    const title = h('h1', { class: 'hero-title', id: 'hero-title' });
    const line = h('p', { class: 'hero-line', id: 'hero-line' });
    const fill = h('i', {});
    const where = h('p', { class: 'hero-where', id: 'hero-where', 'aria-hidden': 'true' });
    const prog = h('div', { class: 'hero-prog', 'aria-hidden': 'true' }, fill);
    const another = h('button', { type: 'button', class: 'tb hero-another', id: 'hero-another', title: 'A new track in this genre' }, 'Another one');
    const genre = h('select', { id: 'hero-genre', 'aria-label': 'Genre' }, ...SEEDED_GENRES.map((g) => h('option', { value: g }, genreLabel(g))));
    genre.value = this.lastGenre;
    // a tab of their own, as the bar's: what is in the editor stays (the drawing is the bar's, index.html)
    const tv = document.querySelector('.lk .lk-tv');
    const lk = h('a', { class: 'tb hero-lk', id: 'hero-likstatik', href: '/boxes/likstatik/', target: '_blank', rel: 'noopener' }, tv ? tv.cloneNode(true) : null, 'Likstatik: press the tongue');
    const boxes = h('a', { class: 'hero-code hero-boxes', id: 'hero-boxes', href: '/boxes/', target: '_blank', rel: 'noopener' }, 'All music boxes');
    const code = h('button', { type: 'button', class: 'hero-code', id: 'hero-code', 'aria-controls': 'ed', 'aria-expanded': 'false' }, 'See the code');
    const msg = h('p', { class: 'hero-msg', id: 'hero-msg', role: 'status', 'aria-live': 'polite' });
    this.root = h('section', { class: 'hero', id: 'hero', 'aria-label': 'Player', hidden: true },
      play,
      h('div', { class: 'hero-txt' }, title, line, prog, where),
      h('div', { class: 'hero-row' }, another, h('label', { class: 'hero-genre' }, h('span', { class: 'hero-genre-lbl' }, 'Genre'), genre)),
      lk,
      h('div', { class: 'hero-row' }, boxes, code),
      msg);
    this.el = { play, title, line, fill, where, another, genre, lk, boxes, code, msg };
    const stage = document.querySelector('main.stage');
    stage.prepend(this.root);
    this.hideBtn = document.getElementById('btn-hide-code');

    play.addEventListener('click', () => this.onPlay());
    another.addEventListener('click', () => this.another(genre.value));
    // the picker generates on a pick that is made: a mouse or touch pick at once; by keys (a closed <select> changes on every
    // arrow key on Windows and Linux) once they stop, PICK_SETTLE_MS after the last, or at once on Enter or leaving the picker.
    // While a track is on its way it is aria-disabled (keeping the focus): its keys and clicks do nothing
    genre.addEventListener('pointerdown', () => { this._keyed = false; });
    genre.addEventListener('mousedown', (e) => { if (this.busy) e.preventDefault(); });
    genre.addEventListener('keydown', (e) => {
      if (e.key === 'Tab' || e.key === 'Escape' || e.metaKey || e.ctrlKey) return;
      if (e.key === 'Enter') { if (this._pickTimer) { e.preventDefault(); this.commitPick(); } return; }
      if (this.busy) { e.preventDefault(); return; }
      this._keyed = true;
    });
    genre.addEventListener('change', () => {
      // a pick that got through while a track is on its way is not taken, and the picker does not pretend it was
      if (this.busy) { genre.value = this.pickGenre; return; }
      const keyed = this._keyed;
      this._keyed = false;
      clearTimeout(this._pickTimer);
      this._pickTimer = keyed ? setTimeout(() => this.commitPick(), PICK_SETTLE_MS) : null;
      if (!keyed) this.another(genre.value);
    });
    genre.addEventListener('blur', () => { if (this._pickTimer) this.commitPick(); });
    code.addEventListener('click', () => {
      this.app.showCode();
      this.focusView();
    });
    // the page's skip link goes to what shows: the player's Play while the hero is on, else the code view. Its #fragment is
    // not followed: the page reads a fragment as a program link (app.js openHash)
    this.skip = document.querySelector('a.skip');
    if (this.skip) {
      this.skip.addEventListener('click', (e) => {
        e.preventDefault();
        if (this.shown) this.el.play.focus({ preventScroll: true });
        else this.focusView();
      });
    }
    if (this.hideBtn) {
      this.hideBtn.addEventListener('click', () => {
        this.app.showHero();
        this.el.play.focus({ preventScroll: true });
      });
    }
  }

  /** Show the hero (the editor's views are hidden while it is: css `html.hero-on`) or the code view. */
  setShown(on) {
    this.shown = !!on;
    document.documentElement.classList.toggle('hero-on', this.shown);
    this.root.hidden = !this.shown;
    if (this.hideBtn) this.hideBtn.hidden = this.shown;
    this.el.code.setAttribute('aria-expanded', String(!this.shown));
    if (this.skip) {
      this.skip.textContent = this.shown ? 'Skip to the player' : 'Skip to the editor';
      this.skip.setAttribute('href', this.shown ? '#hero-play' : '#ed');
    }
    if (this.shown) {
      this._text = {};
      this.syncName();
      this.sync();
    }
  }

  /**
   * The focus on the code view's active view: the editor for Code; for Blocks and the Timeline their pressed tab in the
   * Code | Blocks | Timeline switch, so the focus is never left on the hidden player.
   */
  focusView() {
    const b = this.app.blocks;
    const view = b ? b.view : 'code';
    const el = view === 'code' ? this.app.editor.ta : document.getElementById(`view-${view}`);
    if (el) el.focus({ preventScroll: true });
  }

  /** Write `s` into `el` when it changed (sync runs with the transport, often). */
  set(key, el, s) {
    if (this._text[key] === s) return;
    this._text[key] = s;
    el.textContent = s;
  }

  /** The title the editor's program has as an example: the curated track's (in the page), else the picked example's. */
  exampleTitle() {
    const app = this.app;
    if (app.editor.text === LANDING_TRACK.text) return LANDING_TRACK.title;
    const name = app.el.examples && app.el.examples.value;
    const ex = name ? (app.examples || []).find((e) => e.name === name) : null;
    return ex ? ex.title || ex.name : '';
  }

  /** The name, the genre line and the picker, from the program in the editor (app.js updateName and every check call this). */
  syncName() {
    if (!this.shown) return;
    const app = this.app;
    const text = app.editor.text;
    const lab = heroLabel({ text, title: this.exampleTitle(), name: app.name && app.name !== 'starter' ? app.name : '', tempo: tempoOf(text, app.report), fallback: app.progName });
    this.set('title', this.el.title, lab.title);
    this.set('line', this.el.line, lab.line);
    // the picker follows the program's genre (a pick made here is the program's genre too), never while it is being used
    const g = pickerGenre(lab.genre, this.lastGenre, SEEDED_GENRES);
    if (lab.genre === g) this.lastGenre = g;
    if (this.el.genre.value !== g && document.activeElement !== this.el.genre) this.el.genre.value = g;
  }

  /** Play or Stop, and busy while the sound is on its way: the transport's state (app.js updateTransport calls this). */
  sync() {
    if (!this.shown) return;
    const app = this.app;
    const playing = app.isPlaying();
    // Stop from the press: a play on its way (the stream's first byte, a store) counts, not only one that sounds
    const starting = app.isStarting();
    const going = playing || starting || this.waiting || this.busy;
    const p = app.player;
    const grid = app.driver && app.driver.last && app.driver.last.grid;
    const sounding = p ? p.state === 'playing' || p.state === 'paused' || p.state === 'ended' : !!(grid && grid.playing && (grid.playing.A || grid.playing.B));
    const busy = this.waiting || this.busy || starting || (playing && !sounding);
    const b = this.el.play;
    b.classList.toggle('on', going);
    b.classList.toggle('busy', busy);
    const label = going ? 'Stop' : 'Play';
    if (b.getAttribute('aria-label') !== label) { b.setAttribute('aria-label', label); b.title = label; }
    // while a track of theirs is on its way, Another one and the picker take no press (another): aria-disabled, never
    // `disabled`, which would drop a keyboard user's focus to the page. A Play on its way does not hold them: the newest wins.
    const off = String(this.busy);
    for (const c of [this.el.another, this.el.genre]) if (c.getAttribute('aria-disabled') !== off) c.setAttribute('aria-disabled', off);
  }

  /** Where the song is (app.js renderHeader passes its model every frame; null when nothing plays). */
  onHeader(hm) {
    if (!this.shown) return;
    const w = whereNow(hm);
    this.set('where', this.el.where, w.text);
    const width = `${(w.fraction * 100).toFixed(1)}%`;
    if (this.el.fill.style.width !== width) this.el.fill.style.width = width;
  }

  say(s) {
    this.set('msg', this.el.msg, s || '');
  }

  /** The big button: the transport's play and stop. Pressed before the language module is here, it plays when it is. */
  async onPlay() {
    const app = this.app;
    if (this.waiting) { this.waiting = false; this.say(''); this.sync(); return; } // a second press while waiting: never mind
    // Stop while Another one's track is on its way: it does not play (the stop reaches generateAndPlay and play)
    if (this.busy) { app.stop(); this.sync(); return; }
    if (!app.beatscript && app.wasmOk !== false && app.wasmReady) {
      this.waiting = true;
      this.say('Loading the sound…');
      this.sync();
      await app.wasmReady;
      if (!this.waiting) return;
      this.waiting = false;
      this.say('');
    }
    try { await app.togglePlay('load'); } catch (e) { app.showError(e); }
    this.sync();
  }

  /** A pick by keys is made (they stopped, Enter, or the focus left the picker): a track in the picked genre. */
  commitPick() {
    clearTimeout(this._pickTimer);
    this._pickTimer = null;
    this.another(this.el.genre.value);
  }

  /**
   * Another one: a track from the seeded generator in `genre`, a random seed, the standard length, playing from its first bar.
   * The generate panel's own path (generate.js generateAndPlay), so the two stay in step: its genre follows this track's.
   */
  async another(genre) {
    if (this.busy) return; // one is on its way (aria-disabled): this press is not taken
    clearTimeout(this._pickTimer); // a pick by keys waiting to settle is this one
    this._pickTimer = null;
    const app = this.app;
    app.ensureAudio();
    this.busy = true;
    this.pickGenre = genre;
    this.say('');
    this.sync();
    try {
      // busy until it plays (or does not): a second press meanwhile would stop this one's stream as it starts
      const r = await generateAndPlay(app, anotherRequest(genre), { onProgram: () => { this.lastGenre = genre; } });
      if (!r.ok) this.say('That track does not check, so it does not play. Try another one.');
    } catch (e) {
      this.say(describeError(e).title);
    } finally {
      this.busy = false;
      this.sync();
    }
  }
}
