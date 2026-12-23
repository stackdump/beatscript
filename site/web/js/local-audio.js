// Your audio: a person's own files, in this browser only. Read, hashed, decoded and kept here; played by the engine in the page
// (audio-deck.js). The rules and the words are in local-audio-model.js; the panel is at the end of this file.
//
// NOTHING HERE SENDS ANYTHING. There is no upload path, on purpose: no api.js, no fetch (see local-audio-model.js).
//
// Kept in IndexedDB (`beatscript-audio`): the file's own bytes under its SHA-256, and beside them its name, length and size for the
// list. (IndexedDB and not OPFS: Safari's main thread cannot write a file there on every version still in use.) The bytes are hashed
// again when they are read, so what plays is what the program names.

import { h } from './util.js';
import * as M from './local-audio-model.js';

const DB = 'beatscript-audio';

const req = (r) => new Promise((resolve, reject) => { r.onsuccess = () => resolve(r.result); r.onerror = () => reject(r.error); });

/** The files in IndexedDB. Every call may reject (no storage, no room): the caller says so. */
export class Store {
  constructor(idb) {
    try { this.idb = idb === undefined ? globalThis.indexedDB : idb; } catch { this.idb = null; }
  }

  open() {
    if (!this.idb) return Promise.reject(Object.assign(new Error('no storage'), { name: 'no-storage' }));
    if (!this._db) {
      this._db = new Promise((resolve, reject) => {
        const r = this.idb.open(DB, 1);
        r.onupgradeneeded = () => { r.result.createObjectStore('files', { keyPath: 'hash' }); r.result.createObjectStore('bytes'); };
        r.onsuccess = () => { const db = r.result; db.onversionchange = () => { db.close(); this._db = null; }; db.onclose = () => { this._db = null; }; resolve(db); };
        r.onerror = () => reject(r.error);
      });
      this._db.catch(() => { this._db = null; });
    }
    return this._db;
  }

  async tx(mode, fn) {
    const t = (await this.open()).transaction(['files', 'bytes'], mode);
    const done = new Promise((resolve, reject) => { t.oncomplete = resolve; t.onabort = () => reject(t.error || new Error('the browser stopped the write')); t.onerror = () => reject(t.error); });
    done.catch(() => {}); // (a refused request rejects both)
    const out = await fn(t.objectStore('files'), t.objectStore('bytes'));
    await done;
    return out;
  }

  put(info, bytes) { return this.tx('readwrite', (f, b) => { f.put(info); return req(b.put(bytes, info.hash)); }); }
  list() { return this.tx('readonly', (f) => req(f.getAll())); }
  bytes(hash) { return this.tx('readonly', (_, b) => req(b.get(hash))); }
  remove(hash) { return this.tx('readwrite', (f, b) => { f.delete(hash); return req(b.delete(hash)); }); }
}

/** What this device is, for the limits. */
function device() {
  const mm = (q) => typeof matchMedia === 'function' && matchMedia(q).matches;
  const n = typeof navigator === 'object' ? navigator : {};
  return { mobile: n.userAgentData ? n.userAgentData.mobile : undefined, coarse: mm('(pointer: coarse)'), hover: mm('(any-hover: hover)'), memory: n.deviceMemory };
}

export class LocalAudio {
  /** app: {ctx, ensureAudio(), beatscript, engine, emit(type)}. */
  constructor(app, { store = new Store(), limits = M.limitsFor(device()) } = {}) {
    this.app = app;
    this.store = store;
    this.limits = limits;
    this.files = new Map(); // hash -> {hash, name, size, seconds, channels, added, tab?}
    this.tab = new Map(); // hash -> bytes the browser would not keep: this tab's
    this.missing = []; // what the program on now needs and this browser does not have
    this.ready = this.load();
  }

  async load() {
    try { for (const f of await this.store.list()) this.files.set(f.hash, f); } catch (e) { this.trouble = e; }
  }

  list() { return [...this.files.values()].sort((a, b) => b.added - a.added); }

  /** The length of a file before it is unpacked, from its own header (null: the browser does not say). It is read from this device. */
  duration(file) {
    return new Promise((resolve) => {
      const url = URL.createObjectURL(file);
      const a = document.createElement('audio');
      const end = (v) => { clearTimeout(t); a.removeAttribute('src'); URL.revokeObjectURL(url); resolve(v); };
      const t = setTimeout(() => end(null), 4000);
      a.preload = 'metadata';
      a.onloadedmetadata = () => end(Number.isFinite(a.duration) && a.duration > 0 ? a.duration : null);
      a.onerror = () => end(null);
      a.src = url;
    });
  }

  rate() {
    const c = this.app.ctx || this.app.ensureAudio();
    return c ? c.sampleRate : 48000;
  }

  /** The bytes as sound at the engine's rate: one or two channels. The bytes are given away (decodeAudioData detaches them). */
  async decode(bytes) {
    const Ctx = globalThis.OfflineAudioContext || globalThis.webkitOfflineAudioContext;
    const buf = await new Ctx(1, 1, this.rate()).decodeAudioData(bytes);
    if (!buf.length) throw new Error('empty');
    return buf;
  }

  /**
   * Add a file from this device: {ok, file, note} or {ok: false, error}. Its hash, a trial decode (so that a file this browser cannot play is
   * refused now, not on Play), then the store.
   */
  async add(file) {
    await this.ready;
    const no = (error) => ({ ok: false, error });
    if (!file || !file.size) return no('This file is empty.');
    const big = M.tooLarge({ size: file.size }, this.limits);
    if (big) return no(big);
    const sampleRate = this.rate();
    const said = await this.duration(file);
    const long = said ? M.tooLarge({ seconds: said, sampleRate }, this.limits) : null;
    if (long) return no(long);
    let bytes;
    try { bytes = await file.arrayBuffer(); } catch { return no('The browser could not read this file.'); }
    const hash = M.hex(await crypto.subtle.digest('SHA-256', bytes));
    let buf;
    try { buf = await this.decode(bytes.slice(0)); } catch { return no('This browser cannot play this file. Use a WAV, MP3, M4A, FLAC or OGG file.'); }
    const seconds = buf.duration;
    const channels = Math.min(2, buf.numberOfChannels);
    buf = null;
    const over = M.tooLarge({ seconds, channels, sampleRate }, this.limits);
    if (over) return no(over);
    const info = { hash, name: file.name || 'audio', size: file.size, seconds, channels, added: Date.now() };
    let note = null;
    try {
      await this.store.put(info, bytes);
      this.tab.delete(hash);
      // ask the browser not to clear it when it wants room (it may say no: the page then asks for the file again)
      if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
    } catch (e) {
      this.tab.set(hash, bytes);
      info.tab = true;
      note = M.storageWords(e);
    }
    this.files.set(hash, info);
    this.app.emit('local-audio');
    return { ok: true, file: info, note };
  }

  /** Take a file away: out of the store, off the decks. */
  async remove(hash) {
    this.files.delete(hash);
    this.tab.delete(hash);
    if (this.app.engine && this.app.engine.audioDrop) this.app.engine.audioDrop(hash);
    let error = null;
    try { await this.store.remove(hash); } catch (e) { error = 'The browser could not remove the file from its storage. Clearing this site\'s data removes it.'; }
    this.app.emit('local-audio');
    return { ok: !error, error };
  }

  /** The bytes of a file by its hash, checked; null when they are not here (never added, or cleared by the browser). */
  async bytes(hash) {
    if (this.tab.has(hash)) return this.tab.get(hash).slice(0);
    let b = null;
    try { b = await this.store.bytes(hash); } catch { return null; }
    if (!(b instanceof ArrayBuffer) || M.hex(await crypto.subtle.digest('SHA-256', b)) !== hash) {
      if (this.files.delete(hash)) this.app.emit('local-audio');
      return null;
    }
    return b;
  }

  /**
   * Before a program plays: give the engine each recording it names. {missing: [{name, sha256}], errors: [words]}; the program plays
   * whatever this answers. `playing`: another program sounds, so what it uses is left where it is.
   */
  async prepare(text, engine, { playing = false, live = () => true } = {}) {
    await this.ready;
    const info = this.app.beatscript.audio(text);
    const files = ((info && info.files) || []).filter((f) => f.kind === 'audio');
    const out = { missing: [], errors: [], files };
    this.missing = out.missing;
    if (!engine || !engine.audioFile) return out;
    const want = new Set(files.map((f) => f.sha256));
    const have = new Set(engine.audioHeld().ids);
    const cost = (id) => { const f = this.files.get(id); return f ? M.decodedBytes(f.seconds, f.channels, this.rate()) : 0; };
    if (!playing) for (const id of have) if (!want.has(id)) { engine.audioDrop(id); have.delete(id); }
    for (const f of files) {
      if (!live()) return out;
      const id = f.sha256;
      if (have.has(id) || out.missing.some((m) => m.sha256 === id)) continue;
      const bytes = await this.bytes(id);
      if (!bytes) { out.missing.push({ name: f.name, sha256: id }); continue; }
      // what an earlier program left goes before a new file is refused for room
      const need = cost(id);
      for (const old of have) if (!want.has(old) && [...have].reduce((n, x) => n + cost(x), need) > this.limits.decoded) { engine.audioDrop(old); have.delete(old); }
      const meta = this.files.get(id) || {};
      const over = M.tooLarge({ seconds: meta.seconds || 0, channels: meta.channels || 2, sampleRate: this.rate(), held: [...have].reduce((n, x) => n + cost(x), 0) }, this.limits);
      if (over) { out.errors.push(`${f.name}: ${over}`); continue; }
      try {
        const buf = await this.decode(bytes);
        const ch = [buf.getChannelData(0)];
        if (buf.numberOfChannels > 1) ch.push(buf.getChannelData(1));
        await engine.audioFile(id, ch);
        have.add(id);
      } catch (e) {
        out.errors.push(`${f.name} could not be loaded (${(e && e.message) || e}). The rest of the program plays without it.`);
      }
    }
    return out;
  }
}

// ---------------------------------------------------------------------------------------------------------------
// the panel: Menu › your audio
// ---------------------------------------------------------------------------------------------------------------

/** Open the browser's file picker: the chosen File, or null. */
export function pickFile() {
  return new Promise((resolve) => {
    const i = h('input', { type: 'file', accept: 'audio/*,.wav,.mp3,.m4a,.flac,.ogg,.opus,.aif,.aiff', hidden: true, id: 'la-pick' });
    const end = (f) => { i.remove(); resolve(f); };
    i.addEventListener('change', () => end(i.files[0] || null));
    i.addEventListener('cancel', () => end(null));
    document.body.append(i);
    i.click();
  });
}

/** The drawer's body. `p` is the Panels. */
export function localAudioBody(p) {
  const app = p.app;
  const la = app.localAudio;
  const text = app.editor.text;
  const say = la.said;
  const status = h('div', { role: 'status', class: 'la-status' }, ...(say ? [h('p', { class: say.bad ? 'err' : 'note' }, say.text)] : []));
  const pick = h('button', { type: 'button', class: 'tb primary', id: 'la-choose', disabled: !!la.busy, onclick: async () => { const f = await pickFile(); if (f) app.addAudio(f); } }, la.busy ? 'Reading…' : 'Choose a file');
  const drop = h('div', { class: 'la-drop', id: 'la-drop' }, pick, h('p', { class: 'note' }, 'or drop an audio file on this page'));
  const out = [
    h('p', { class: 'note' }, 'Play your own audio in a program. It stays in this browser: it is never uploaded, and nothing about it is sent.'),
    drop, status,
  ];
  const files = la.list();
  if (files.length) {
    out.push(h('h3', { class: 'lib-h' }, 'In this browser'));
    out.push(h('ul', { class: 'lib-list' }, ...files.map((f) => {
      const used = M.nameIn(text, f.hash);
      const bpm = h('input', { type: 'number', min: '20', max: '400', step: 'any', inputmode: 'decimal', placeholder: 'tempo', 'aria-label': `The tempo of ${f.name}, in BPM (optional)`, class: 'la-bpm', value: la.bpm && la.bpm.get(f.hash) || '' });
      const line = h('code', { class: 'la-line' });
      const paint = () => { line.textContent = M.letLine({ name: used || M.freeName(text), hash: f.hash, bpm: Number(bpm.value) || null }); };
      bpm.addEventListener('input', () => { (la.bpm ||= new Map()).set(f.hash, bpm.value); paint(); });
      paint();
      const deck = M.freeDeck(text);
      return h('li', { class: 'la-file' },
        h('div', { class: 'la-head' }, h('span', { class: 'lib-t' }, f.name), h('span', { class: 'lib-m' }, [M.clockTime(f.seconds), f.channels > 1 ? 'stereo' : 'mono', f.tab ? 'until this tab closes' : ''].filter(Boolean).join(' · '))),
        line,
        used
          ? h('p', { class: 'note' }, 'In this program as ', h('code', {}, used), '. Play it with a line such as ', h('code', {}, `deck ${deck || 'B'}: ${used}`), '.')
          : h('div', { class: 'la-row' }, bpm, h('button', { type: 'button', class: 'tb tb-sm la-insert', onclick: () => app.insertAudio(f, Number(bpm.value) || null) }, 'Insert this line')),
        h('div', { class: 'la-row' }, h('button', { type: 'button', class: 'tb tb-sm la-remove', 'aria-label': `Remove ${f.name} from this browser`, onclick: () => app.removeAudio(f) }, 'Remove from this browser')));
    })));
    out.push(h('p', { class: 'note' }, 'With the audio\'s own tempo, it is sped up or slowed down to the program\'s, and its pitch moves with it. A deck that plays audio plays no notes: use the other deck for those.'));
  }
  out.push(h('p', { class: 'note' }, 'A program with your audio is private: it cannot be shared, stored or rendered on the server, and on another device it asks for the file. ', h('a', { href: '/docs/beatscript/audio', class: 'link', target: '_blank', rel: 'noopener' }, 'How it works')));
  return out;
}
