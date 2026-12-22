// clock-worker.js: a program's clock (the engine's: djweb BeatscriptClock, djlive::view::Clock, its tempo map) worked out in a
// dedicated Worker, so the page never checks a program on its own thread to play it (a 60-minute program's check is seconds).
// It checks the text as the page's Timeline does (BeatscriptTimeline: a `gen@` call, an `import` of a program the page was told)
// and hands back the clock's own data (BeatscriptClock.data(), `beatscript.clock/1`), which the page rebuilds with
// BeatscriptClock.from_data, every answer the same, without a check (clock-client.js). Nothing here works a tempo out.
//
//   page -> worker  {type:'clock', id, module, text, known: [[cid, text], ...]}   (module: the compiled beatscript_bg.wasm)
//   worker -> page  {type:'ready'}  {type:'done', id, clock}  {type:'failed', id, error}   (error: the engine's line:col: message)

import * as glue from '../wasm/beatscript.js';

let started = null; // the module the glue runs
const told = new Set(); // the CIDs the module was told (beatscript_know)

self.onmessage = (e) => {
  const m = e.data;
  if (!m || m.type !== 'clock') return;
  try {
    if (started !== m.module) {
      glue.initSync({ module: m.module });
      started = m.module;
      told.clear();
    }
    // the programs this one may draw on, as the page has them (a CID names one text: telling it twice changes nothing)
    for (const [cid, text] of Array.isArray(m.known) ? m.known : []) {
      if (told.has(cid) || typeof glue.beatscript_know !== 'function') continue;
      try { if (JSON.parse(glue.beatscript_know(cid, text)).ok) told.add(cid); } catch { /* not taken: the check says what is missing */ }
    }
    const tl = new glue.BeatscriptTimeline(m.text);
    let data;
    try {
      const clock = tl.clock();
      try { data = clock.data(); } finally { clock.free(); }
    } finally {
      tl.free();
    }
    self.postMessage({ type: 'done', id: m.id, clock: data });
  } catch (err) {
    self.postMessage({ type: 'failed', id: m.id, error: String((err && err.message) || err) });
  }
};
self.postMessage({ type: 'ready' });
