// clock-client.js: the program's clock for the page (the engine's: djweb BeatscriptClock, its tempo map), worked out off the
// page's thread (clock-worker.js), so pressing Play on a long program never waits on a check: what plays starts at once, and its
// song position (the grid the runtime runs on, the header, the playhead, the time line) comes when the clock is here, never a
// tempo of the page's own meanwhile. Pure of the DOM, so Node tests it with a stand-in Worker.
//
//   const clocks = new ClockSource({ module: () => app.compiledModule(), fromData: bs.clockFromData, known: () => [...] });
//   clocks.have(text)      the clock of `text` if the page has it (null: none yet); never checks anything
//   clocks.get(text)       a Promise of it (null: the text does not check, or no Worker and no way to build one)
//   clocks.prefetch(text)  ask for it ahead (after a check): one waits at a time, the newest
//   clocks.keep(text, c)   one the page made itself (a render's, a Timeline it drew)
//
// The Worker checks the text as the Timeline does and posts the clock's data (BeatscriptClock.data()); `fromData` rebuilds the
// clock from it here (BeatscriptClock.from_data, cheap: no check), every answer the engine's. Without a Worker (a page off its
// own origin) `build` makes it on this thread, once the page is idle, as before.

/** Clocks kept, the newest first (the editor's text, the one playing, one or two before). */
const KEEP = 4;

function defaultSpawn() {
  if (typeof Worker !== 'function' || typeof location === 'undefined') return null;
  const url = new URL('./clock-worker.js', import.meta.url);
  // a Worker's script must be on the page's origin (from a CDN the constructor throws, or the CSP refuses it)
  if (url.origin !== location.origin) return null;
  return new Worker(url, { type: 'module' });
}

const idle = (fn) => (typeof requestIdleCallback === 'function' ? requestIdleCallback(fn, { timeout: 1500 }) : setTimeout(fn, 0));

export class ClockSource {
  /**
   * module: () => Promise<WebAssembly.Module> (the page's compiled beatscript_bg.wasm); fromData: (data) => clock (the facade's
   * clockFromData; null: the module predates it); known: () => [[cid, text], ...] (the programs the page was told, so an
   * `import` checks there as here); build: (text) => clock, this thread's way (no Worker: only for a get, never a prefetch);
   * onKeep: (text) => {}, a clock is here; spawn: () => Worker | null (tests).
   */
  constructor({ module, fromData, known = () => [], build = null, onKeep = null, spawn = defaultSpawn, keep = KEEP, readyMs = 10000 } = {}) {
    this.moduleFn = module;
    this.fromData = typeof fromData === 'function' ? fromData : null;
    this.knownFn = known;
    this.build = build;
    this.onKeep = onKeep;
    this.spawn = spawn;
    this.keepN = keep;
    this.readyMs = readyMs;
    this.kept = []; // [{text, clock}], newest first
    this.asked = new Map(); // text -> Promise, while it is on its way
    this.failed = new Map(); // text -> the engine's words (asked again once the page knows more programs)
    this.worker = null; // null: not started | Promise | {w, jobs, next} | false: none here
    this.waiting = null; // the newest prefetch not sent yet (one is in flight)
    this.inFlight = 0;
  }

  /** The clock of `text` the page has now, else null. Checks nothing. */
  have(text) {
    const i = this.kept.findIndex((e) => e.text === text);
    if (i < 0) return null;
    const [e] = this.kept.splice(i, 1);
    this.kept.unshift(e);
    return e.clock;
  }

  /** Keep a clock the page made itself (a render's, a Timeline's) for `text`; `notify` false: onKeep is not told. */
  keep(text, clock, notify = true) {
    if (typeof text !== 'string' || !clock) return;
    const i = this.kept.findIndex((e) => e.text === text);
    if (i >= 0) this.kept.splice(i, 1);
    this.kept.unshift({ text, clock });
    while (this.kept.length > this.keepN) this.kept.pop();
    this.failed.delete(text);
    if (notify && this.onKeep) { try { this.onKeep(text); } catch { /* the page's */ } }
  }

  /** The words the engine gave for `text` the last time it was asked and did not check, else null. */
  error(text) {
    const f = this.failed.get(text);
    return f ? f.error : null;
  }

  /** The clock of `text`, once it is here: a Promise (null when the text does not check, or it cannot be made here). */
  get(text) {
    return this._get(text, false);
  }

  _get(text, ahead) {
    if (typeof text !== 'string') return Promise.resolve(null);
    const had = this.have(text);
    if (had) return Promise.resolve(had);
    const on = this.asked.get(text);
    // one asked ahead that cannot be made here (no Worker) is no answer for what waits for it: that one asks again
    if (on) return ahead || !on.ahead ? on : on.then((c) => c || this._get(text, false));
    const f = this.failed.get(text);
    const nKnown = this._known().length;
    if (f && f.known === nKnown) return Promise.resolve(null); // the same programs known: the same answer
    const p = this._make(text, ahead).then(
      (clock) => {
        if (clock) this.keep(text, clock);
        else if (!ahead) this.failed.set(text, { error: 'no clock can be made in this page', known: nKnown });
        return clock;
      },
      (e) => {
        this.failed.set(text, { error: (e && e.message) || String(e), known: nKnown });
        return null;
      },
    ).finally(() => {
      this.asked.delete(text);
    });
    p.ahead = ahead;
    this.asked.set(text, p);
    return p;
  }

  /** Ask for the clock of `text` ahead of a Play (after its check): at most one waits behind the one on its way, the newest. */
  prefetch(text) {
    if (typeof text !== 'string' || this.have(text) || this.asked.has(text)) return;
    if (this.inFlight > 0) { this.waiting = text; return; }
    this._get(text, true);
  }

  _known() {
    try { return this.knownFn() || []; } catch { return []; }
  }

  async _make(text, ahead = false) {
    this.inFlight++;
    try {
      const ws = await this._worker();
      if (!ws) {
        // this thread's way checks the program here: only for what waits for it, never ahead
        if (!this.build || ahead) return null;
        return await new Promise((resolve, reject) => idle(() => { try { resolve(this.build(text)); } catch (e) { reject(e); } }));
      }
      const module = await this.moduleFn();
      const id = ws.next++;
      const data = await new Promise((resolve, reject) => {
        ws.jobs.set(id, { resolve, reject });
        ws.w.postMessage({ type: 'clock', id, module, text, known: this._known() });
      });
      return this.fromData(data);
    } finally {
      this.inFlight--;
      const next = this.waiting;
      this.waiting = null;
      if (next != null && next !== text) this.prefetch(next);
    }
  }

  /** The Worker, started once: {w, jobs, next}, or false when this page cannot have one (or the module cannot rebuild a clock). */
  _worker() {
    if (this.worker === null) {
      this.worker = (async () => {
        if (!this.fromData || typeof this.moduleFn !== 'function') return false;
        let w;
        try { w = this.spawn(); } catch { w = null; }
        if (!w) return false;
        try {
          await new Promise((resolve, reject) => {
            const t = setTimeout(() => reject(new Error('the clock worker did not start')), this.readyMs);
            w.onmessage = (e) => { if (e.data && e.data.type === 'ready') { clearTimeout(t); resolve(); } };
            w.onerror = (e) => { clearTimeout(t); reject(new Error((e && e.message) || 'the clock worker failed')); };
          });
        } catch {
          try { w.terminate(); } catch { /* gone */ }
          return false;
        }
        const s = { w, jobs: new Map(), next: 1 };
        w.onmessage = (e) => {
          const m = e.data;
          const job = m && s.jobs.get(m.id);
          if (!job) return;
          s.jobs.delete(m.id);
          if (m.type === 'done') job.resolve(m.clock);
          else job.reject(new Error(m.error || 'the clock worker failed'));
        };
        // a Worker that dies takes its jobs with it: they fail (the page asks again), and the next ask starts another
        w.onerror = () => {
          for (const j of s.jobs.values()) j.reject(new Error('the clock worker failed'));
          s.jobs.clear();
          if (this.worker === s) this.worker = null;
        };
        return s;
      })().then((s) => (this.worker = s));
    }
    return Promise.resolve(this.worker);
  }

  /** Let the Worker go (the page is closing, or a test is done). */
  dispose() {
    const s = this.worker;
    this.worker = false;
    if (s && s.w) { try { s.w.terminate(); } catch { /* gone */ } }
  }
}
