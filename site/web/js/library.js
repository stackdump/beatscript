// The drafts and marks in this browser (library-model.js has the rules), their sync with the account (docs/MARKS.md),
// the shadow run that finds where a mark opens, and the "Drafts and marks" panel. The local copy is the source of
// truth: everything works signed out and offline, and a sync only adds what the account knows.

import { h } from './util.js';
import * as L from './library-model.js';
import { mayPublish } from './account.js';
import { ManualClock, VirtualSource } from './driver.js';
import { deriveModel } from './markers-model.js';

const KEY = 'beatscript.library';
const TEXTS = 'beatscript.library.texts';
/** A change waits this long for others before it is sent (a run of Cmd+Enter is one sync). */
export const SYNC_DEBOUNCE_MS = 4000;
/** The furthest a shadow run steps to find a mark's line. */
const MAX_BARS = 4096;

const local = () => { try { return globalThis.localStorage || null; } catch { return null; } };

export class Library {
  /** app: {api, user, emit(type)}; storage: a localStorage (tests pass a stand-in). */
  constructor(app, { storage = local(), now = () => Date.now() } = {}) {
    this.app = app;
    this.storage = storage;
    this.now = now;
    this.lib = L.emptyLibrary();
    this.texts = {};
    this.status = { state: 'local', at: 0, message: '' };
    this._timer = 0;
    this._inflight = null;
    this._again = false;
    this._triedStore = new Set();
    this.load();
  }

  load() {
    const s = this.storage;
    if (!s) return;
    try { this.lib = L.readLibrary(s.getItem(KEY) || 'null'); } catch { this.lib = L.emptyLibrary(); }
    try {
      const t = JSON.parse(s.getItem(TEXTS) || '{}');
      this.texts = t && typeof t === 'object' ? t : {};
    } catch { this.texts = {}; }
  }

  save() {
    const s = this.storage;
    if (!s) return;
    try { s.setItem(KEY, JSON.stringify(this.lib)); } catch { /* full or private: this page still has it */ }
    const need = L.neededCids(this.lib);
    for (const c of Object.keys(this.texts)) if (!need.has(c)) delete this.texts[c];
    try {
      s.setItem(TEXTS, JSON.stringify(this.texts));
    } catch {
      // over the quota: keep the drafts' texts (a mark's public program can be fetched by its CID)
      const drafts = new Set(this.lib.drafts.map((d) => d.cid));
      for (const c of Object.keys(this.texts)) if (!drafts.has(c)) delete this.texts[c];
      try { s.setItem(TEXTS, JSON.stringify(this.texts)); } catch { /* the texts live in this page only */ }
    }
  }

  changed(sync = true) {
    this.save();
    this.app.emit('library');
    if (sync) this.scheduleSync();
  }

  get drafts() { return this.lib.drafts; }
  get marks() { return this.lib.marks; }

  text(cid) {
    return typeof this.texts[cid] === 'string' ? this.texts[cid] : null;
  }

  /** A build in the editor: `text` (CID `cid`) was evaluated or played. `priv`: it must stay in this browser. */
  recordDraft(text, cid, priv) {
    if (!cid) return null;
    const d = L.makeDraft(text, cid, this.now());
    if (priv) d.private = true;
    this.texts[cid] = text;
    this.lib = { ...this.lib, drafts: L.addDraft(this.lib.drafts, d) };
    this.changed();
    return d;
  }

  addMark(m, text) {
    if (typeof text === 'string') this.texts[m.cid] = text;
    this.lib = { ...this.lib, marks: L.addMark(this.lib.marks, m) };
    this.changed();
    return m;
  }

  removeMark(m) {
    this.lib = L.removeMark(this.lib, m);
    this.changed();
  }

  removeDraft(d) {
    this.lib = L.removeDraft(this.lib, d);
    this.changed();
  }

  scheduleSync(ms = SYNC_DEBOUNCE_MS) {
    clearTimeout(this._timer);
    this._timer = setTimeout(() => { this.sync().catch(() => {}); }, ms);
  }

  /**
   * One sync with the account, when signed in: push what is new here and the removals, pull what changed. A failure
   * is quiet (the status line says it); the next change or the next open tries again.
   */
  async sync() {
    if (!this.app.user) {
      this.setStatus('local');
      return false;
    }
    if (this._inflight) {
      this._again = true;
      return this._inflight;
    }
    this._inflight = (async () => {
      // the library belongs to the account it syncs with: another account starts over (library-model forAccount)
      const uid = this.app.user && (this.app.user.id || this.app.user.uid);
      if (uid) this.lib = L.forAccount(this.lib, String(uid));
      const sent = L.syncBody(this.lib);
      this.setStatus('syncing');
      let ans;
      try {
        ans = await this.app.api.marksSync(sent);
      } catch (e) {
        this.setStatus(e && e.code === 'network' ? 'offline' : 'error', e && e.message);
        return false;
      }
      this.lib = L.applySync(this.lib, sent, ans);
      this.setStatus('synced');
      // a mark is deliberate: a public program the account could not find yet is stored (as streaming stores it), then sent again
      if (await this.storeRefused()) this._again = true;
      this.changed(false);
      return true;
    })();
    try {
      return await this._inflight;
    } finally {
      this._inflight = null;
      if (this._again) {
        this._again = false;
        this.scheduleSync(50);
      }
    }
  }

  /** The marks the account refused as not stored, of a public program whose text is here: store it once, and send again. */
  async storeRefused() {
    let any = false;
    if (!mayPublish(this.app.mail)) return any; // this runs in the background: it stores nothing it cannot, and asks for nothing
    for (const m of this.lib.marks) {
      if (m.skipped !== 'not_stored' || m.private || this._triedStore.has(m.cid)) continue;
      const text = this.text(m.cid);
      this._triedStore.add(m.cid);
      if (!text) continue;
      try {
        await this.app.api.putProgram(m.cid, text);
      } catch { continue; }
      // the program is stored now: its marks and drafts go again
      const retry = (x) => (x.cid === m.cid && x.skipped === 'not_stored' ? Object.fromEntries(Object.entries(x).filter(([k]) => k !== 'skipped')) : x);
      this.lib = { ...this.lib, marks: this.lib.marks.map(retry), drafts: this.lib.drafts.map(retry) };
      any = true;
    }
    return any;
  }

  setStatus(state, message = '') {
    this.status = { state, at: this.now(), message: message || '' };
    this.app.emit('library-status');
  }

  /** The status line under the panel's title. */
  statusLine() {
    if (!this.app.user) return 'Kept in this browser. Sign in to keep your drafts and marks on your account, with the BeatScript app on your phone.';
    const s = this.status.state;
    if (s === 'syncing') return 'Syncing with your account…';
    if (s === 'synced') return `Synced with your account ${L.whenLabel(this.status.at, this.now())}.`;
    if (s === 'offline') return 'Not synced: no network. Your drafts and marks are safe here; the next change tries again.';
    if (s === 'error') return `Not synced: ${this.status.message || 'the server said no'}. Your drafts and marks are safe here.`;
    return 'Kept in this browser and on your account.';
  }
}

/**
 * Where a mark opens: the 0-based line of the first line that sounds at `beat` (beats from the top), found by running
 * the program on a clock of its own (no sound) to that point, as the phone's shadow runtime does. Null when the
 * program does not run, or nothing sounds there.
 */
export function lineAtBeat(beatscript, text, beat, bpm = 120) {
  if (!beatscript || !beatscript.newRun) return null;
  const run = beatscript.newRun();
  try {
    const res = run.eval(text);
    if (!res || !res.ok) return null;
    const tempo = bpm > 0 ? bpm : 120;
    const clock = new ManualClock(tempo);
    const src = new VirtualSource(clock, 'manual');
    const at = (b) => {
      clock.setTime((b * 60) / tempo);
      src.handle(run.service(src.grid()));
    };
    // the runtime starts its decks on the first services (a null grid until a deck plays)
    for (let i = 0; i < 4 && !clock.playing.A && !clock.playing.B; i++) at(0);
    const target = Math.max(0, Math.min(beat, MAX_BARS * 4));
    for (let b = 4; b < target; b += 4) at(b); // bar by bar: sections, loads and ramps happen in their turn
    at(target);
    const model = deriveModel(run.marks(), text, { now: 0 });
    const lines = [...model.gutter.keys()];
    return lines.length ? Math.min(...lines) : null;
  } catch {
    return null;
  } finally {
    try { run.free(); } catch { /* gone already */ }
  }
}

/** A section's own line (`name` at the start of a line), the fallback when a shadow run finds nothing. 0-based, or null. */
export function sectionLine(text, name) {
  if (!name) return null;
  const esc = String(name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const re = new RegExp(`^\\s*(?:section\\s+)?${esc}\\b`);
  const lines = String(text || '').split('\n');
  const i = lines.findIndex((l) => re.test(l));
  return i >= 0 ? i : null;
}

// ---------------------------------------------------------------------------------------------------------------
// the panel: Menu › marks (Drafts and marks)
// ---------------------------------------------------------------------------------------------------------------

/** The drawer's body: the status line, Drafts, Marks, and the view's JSON-LD. `p` is the Panels. */
export function libraryBody(p) {
  const app = p.app;
  const lib = app.library;
  const now = Date.now();
  const out = [];
  out.push(h('p', { class: 'note lib-status', role: 'status' }, lib.statusLine()));
  out.push(h('p', { class: 'note' }, 'Build a few drafts, then listen for a while. When you hear something to change, press the heart (Mark this) by the play button, here or in the BeatScript app on your phone. A mark keeps the program and the bar; open it here to land in the editor at that spot.'));

  out.push(h('h3', { class: 'lib-h' }, 'Drafts'));
  if (!lib.drafts.length) out.push(h('p', { class: 'note' }, 'No drafts yet: what you play from the editor shows here, newest first.'));
  else {
    out.push(h('ul', { class: 'lib-list' }, ...lib.drafts.map((d) => h('li', { class: 'lib-row' },
      h('button', { type: 'button', class: 'lib-open', title: `Open ${d.title} in the editor`, onclick: () => app.openDraft(d).catch((e) => app.showError(e)) },
        h('span', { class: 'lib-t' }, d.title),
        h('span', { class: 'lib-m' }, [d.genre, d.bpm != null ? `${d.bpm} bpm` : '', d.key, L.whenLabel(d.at, now), d.private ? 'private: stays here' : ''].filter(Boolean).join(' · '))),
      h('button', { type: 'button', class: 'tb tb-sm', 'aria-label': `Remove the draft ${d.title}`, onclick: () => lib.removeDraft(d) }, 'Remove')))));
  }

  out.push(h('h3', { class: 'lib-h' }, 'Marks'));
  if (!lib.marks.length) out.push(h('p', { class: 'note' }, 'No marks yet.'));
  else {
    out.push(h('ul', { class: 'lib-list' }, ...lib.marks.map((m) => h('li', { class: 'lib-row' },
      h('a', { class: 'lib-open', href: L.markHref(m), title: `Open ${m.title || L.shortCid(m.cid)} at bar ${m.bar}`, onclick: (e) => { e.preventDefault(); app.openMark(m).catch((err) => app.showError(err)); } },
        h('span', { class: 'lib-t' }, m.title || L.shortCid(m.cid)),
        h('span', { class: 'lib-m' }, [L.markLabel(m), L.whenLabel(m.at, now), m.via, m.private ? 'private: stays here' : ''].filter(Boolean).join(' · '))),
      h('button', { type: 'button', class: 'tb tb-sm', 'aria-label': `Remove the mark at bar ${m.bar} of ${m.title || 'this program'}`, onclick: () => lib.removeMark(m) }, 'Remove')))));
  }

  // the view's data, legible to crawlers and agents: bs:Draft and bs:Mark (beatscript.app/ontology/)
  const ld = h('script', { type: 'application/ld+json', class: 'lib-ld' });
  ld.textContent = JSON.stringify(L.libraryLd(lib.lib, location.origin)).replace(/</g, '\\u003c');
  out.push(ld);
  return out;
}
