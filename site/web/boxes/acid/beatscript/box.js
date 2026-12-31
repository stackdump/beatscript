// The acid box: a face for one BeatScript program (acid.beatscript, beside this file). Everything heard is that program, and
// everything the hand does is an edit of a number in it: the two dials are `knob cutoff` and `knob res`, a tap of the tongue is
// `knob song`, a hold is `knob keep`, and the laps count `knob lap` by themselves (`next lap=+1`). There is no other state, so "Open
// this in BeatScript" is the text as it is now, in a link that carries it.
//
// The engine is the editor's own (js/engine.js: an AudioWorklet around the wasm module); this page owns the runtime and the clock loop.

import * as glue from '/wasm/beatscript.js';
import { createEngine } from '/js/engine.js';

const EDITOR = document.documentElement.dataset.editor || 'https://beatscript.app/';
const TURN_MS = 40; // a hand on a dial asks for this many turns a second at the most; the newest one wins
const $ = (id) => document.getElementById(id);
const NS = 'http://www.w3.org/2000/svg';

// ---- the program
let text = '';
const knob = (name) => Number((new RegExp(`^knob ${name} = (-?[0-9.]+)`, 'm').exec(text) || [])[1]);
const written = (to) => { for (const [k, v] of Object.entries(to)) text = text.replace(new RegExp(`^(knob ${k} = )-?[0-9.]+`, 'm'), `$1${v}`); };

// The dials are 0..1. Cutoff is the program's own dial (exp); resonance follows a filter's Q, 1 to 22, as the ladder's `res=` has it.
const RES = (d) => { const r = 10 ** ((1 + 21 * d) / 20); return Math.round((100 * ((4 * r - 1) / (1 + r))) / 3.9); };
const HZ = (d) => Math.round(90 * 38 ** d);
const dials = {
  cut: { x: 142, knob: 'cutoff', to: HZ, from: (v) => Math.log(v / 90) / Math.log(38) },
  res: { x: 348, knob: 'res', to: RES, from: (v) => { let lo = 0, hi = 1; for (let i = 0; i < 30; i++) { const m = (lo + hi) / 2; if (RES(m) < v) lo = m; else hi = m; } return (lo + hi) / 2; } },
};

// ---- the machine
let ctx = null, engine = null, run = null, module = null;
let live = false, busy = false, timer = 0, raf = 0, status = null;
let nets = { A: [], B: [] }; // what each deck was given, and the bar it lands on: for the lights
let pending = {}, turnTimer = 0, lastTurn = 0;
const loaded = (async () => {
  text = await (await fetch('/boxes/acid/beatscript/acid.beatscript')).text();
  const h = /^#(\d{1,5})$/.exec(location.hash);
  written({ song: h ? Number(h[1]) : fresh() });
  for (const d of Object.values(dials)) d.paint(d.from(knob(d.knob)));
  module = await WebAssembly.compileStreaming(fetch('/wasm/beatscript_bg.wasm'));
  await glue.default({ module_or_path: module });
  say();
})();
loaded.catch((e) => { $('msg').textContent = `It did not load: ${e.message || e}`; });

function fresh() { return crypto.getRandomValues(new Uint32Array(1))[0] % 100000; }

function apply(commands) {
  for (const c of commands) {
    if (c.op !== 'load_net') continue;
    const bar = run && status && status.clock ? status.bar + 1 : 0;
    nets[c.deck] = nets[c.deck].filter((n) => n.at < bar).slice(-1);
    nets[c.deck].push({ at: bar, steps: stepsOf(c.envelope, c.deck === 'A' ? 'kick' : 'bass') });
  }
  engine.apply(commands);
}
/** A net's steps, for the lights: 0 silent, 1 a note, 2 an accent. */
function stepsOf(envelope, role) {
  const net = Object.entries((envelope && envelope.nets) || {}).find(([k, n]) => k === role || (n.role === role));
  return net ? Object.values(net[1].transitions).map((t) => (t.midi ? (t.midi.velocity > 110 ? 2 : 1) : 0)) : [];
}

function tick() {
  if (!live || !run) return;
  apply(JSON.parse(run.service(JSON.stringify(engine.grid()))));
  const was = status && status.cid;
  status = JSON.parse(run.status());
  if (status.text && status.cid !== was && !Object.keys(pending).length) { text = status.text; say(); }
}

/** An edit of numbers of the program: heard at once where the engine can, and the program from the next bar line. */
function turn(to) {
  written(to);
  link();
  if (!live || !run) return;
  Object.assign(pending, to);
  if (turnTimer) return;
  turnTimer = setTimeout(() => {
    turnTimer = 0;
    const now = pending, t0 = performance.now(); pending = {};
    const r = JSON.parse(run.turn(JSON.stringify(now)));
    apply(r.commands || []);
    if (r.ok) { text = r.canonical; link(); } else console.warn(r.error);
    lastTurn = 2 * performance.now() - t0; // (a slow phone keeps half its time for the clock)
  }, Math.max(0, lastTurn + TURN_MS - performance.now()));
}

function link() {
  if (!module) return;
  const s = JSON.parse(glue.beatscript_share(text, undefined, false, undefined));
  if (s.ok) { $('open').href = EDITOR + s.url.slice(s.url.indexOf('#')); $('open').dataset.cid = s.cid || ''; }
  try { history.replaceState(null, '', `#${knob('song')}`); } catch { /* a sandboxed page */ }
}

function say() {
  document.body.classList.toggle('held', knob('keep') > 0);
  link();
  const m = $('msg');
  if (!live) { m.textContent = 'Press the tongue.'; return; }
  m.textContent = '';
  m.append(knob('keep') > 0 ? 'Keeping this one. Hold again to let it wander.' : 'Press for a new one. Hold to keep this one.', document.createElement('br'));
  const c = document.createElement('code');
  c.textContent = knob('song');
  m.append('Song ', c, `, ${126 + (knob('song') % 15)} BPM`);
}

async function power(on) {
  if (busy || on === live) return;
  busy = true;
  try {
    if (on) {
      try { if (navigator.audioSession) navigator.audioSession.type = 'playback'; } catch { /* not there */ }
      if (!ctx) ctx = new AudioContext({ latencyHint: 'interactive' }); // inside the press: the browser's autoplay rule
      const up = ctx.resume();
      $('msg').textContent = 'Warming up.';
      await loaded;
      await up;
      if (!engine) {
        engine = await createEngine({ context: ctx, module });
        await engine.ready;
        engine.on('grid', tick); // the audio thread's own report: it keeps coming when the page is hidden
        engine.on('error', (e) => console.warn(e.message));
      }
      run = new glue.BeatscriptRun();
      status = null; nets = { A: [], B: [] };
      written({ lap: 0, keep: 0 });
      const r = JSON.parse(run.eval(text));
      if (!r.ok) throw new Error('the program does not read');
      live = true;
      flick();
      timer = setInterval(tick, 25);
      tick();
      idle(true);
      if (!raf) raf = requestAnimationFrame(draw);
    } else {
      live = false;
      clearInterval(timer);
      engine.apply(JSON.parse(run.stop()));
      engine.apply([{ op: 'play', deck: 'A', on: false }, { op: 'play', deck: 'B', on: false }]);
      engine.resetLive();
      run.free(); run = null;
      idle(false);
      setTimeout(() => { if (!live) ctx.suspend(); }, 900);
      for (const l of leds) l.setAttribute('class', 'led');
      glow = 0; $('glow').style.opacity = '';
    }
    document.body.classList.toggle('live', live);
    $('sw').setAttribute('aria-checked', live);
    say();
  } catch (e) {
    $('msg').textContent = `It did not start: ${e.message || e}`;
  } finally { busy = false; }
}

/** The song that comes after this one: the same lap of the form, on the next bar line, with no gap. */
const another = () => { flick(); turn({ song: fresh(), keep: 0 }); say(); };
/** Keep the four bars that play, or let the line go on. */
function keep() {
  const bar = status && status.song_bar ? status.song_bar - 1 : 0;
  turn({ keep: knob('keep') > 0 ? 0 : knob('lap') * 16 + Math.floor(bar / 4) + 1 });
  say();
}

// ---- the face
const calm = matchMedia('(prefers-reduced-motion:reduce)');
// until the first press ever the tongue wiggles now and then
let invite = setInterval(() => { if (!calm.matches && !document.hidden) $('lick').animate([0, 5, -5, 3, -2, 0].map((d) => ({ transform: `rotate(${d}deg)`, easing: 'ease-in-out' })), 1000); }, 3000);
function used() { if (!invite) return; clearInterval(invite); invite = 0; try { localStorage.setItem('acid-used', 1); } catch { /* a private window */ } }
try { if (localStorage.getItem('acid-used')) used(); } catch { /* a private window */ }
function flick() { used(); if (!calm.matches) $('lick').animate([{ transform: 'none' }, { transform: 'translateY(26px) scaleX(.93)', offset: 0.35, easing: 'ease-in-out' }, { transform: 'none' }], { duration: 380, easing: 'ease-out' }); }
const el = (n, a, p) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); p.append(e); return e; };
const leds = [];
for (let i = 0; i < 16; i++) {
  const t = 0.02 + (i / 15) * 0.96, u = 1 - t;
  leds.push(el('circle', { class: 'led', r: 8.2, cx: u * u * 72 + 2 * u * t * 245 + t * t * 418, cy: u * u * 318 + 2 * u * t * 470 + t * t * 318 }, $('leds')));
}
for (const [id, d] of Object.entries(dials)) {
  const g = $(id), x = d.x;
  el('circle', { cx: x, cy: 180, r: 88, fill: 'transparent' }, g);
  for (let i = 0; i <= 10; i++) {
    const a = ((-135 + 27 * i) * Math.PI) / 180;
    el('line', { x1: x + Math.sin(a) * 78, y1: 180 - Math.cos(a) * 78, x2: x + Math.sin(a) * 86, y2: 180 - Math.cos(a) * 86, stroke: '#1b1a17', 'stroke-width': 3.5, 'stroke-linecap': 'round' }, g);
  }
  el('circle', { class: 'f', cx: x, cy: 180, r: 66, fill: '#1b1a17' }, g);
  const p = el('g', {}, g);
  el('circle', { cx: x, cy: 180, r: 52, fill: '#2e2c27' }, p);
  el('circle', { cx: x, cy: 146, r: 13, fill: '#fff' }, p);
  let val = 0.5;
  d.paint = (v) => { val = v; p.setAttribute('transform', `rotate(${-135 + 270 * v} ${x} 180)`); g.setAttribute('aria-valuenow', Math.round(v * 100)); };
  const set = (v) => { d.paint(Math.min(1, Math.max(0, v))); if (text && knob(d.knob) !== d.to(val)) turn({ [d.knob]: d.to(val) }); };
  let y0, v0, x0, pid = null; // pid: the one finger that holds this dial; another can hold the other
  g.onpointerdown = (e) => { if (pid !== null || e.button) return; pid = e.pointerId; try { g.setPointerCapture(pid); } catch { /* gone */ } y0 = e.clientY; x0 = e.clientX; v0 = val; };
  g.onpointermove = (e) => { if (e.pointerId === pid) set(v0 + (y0 - e.clientY + e.clientX - x0) / 220); };
  g.onpointerup = g.onpointercancel = g.onlostpointercapture = (e) => { if (e.pointerId === pid) pid = null; };
  // Safari ignores touch-action on SVG shapes: refuse the scroll and the pinch by hand as well
  for (const t of ['touchstart', 'touchmove']) g.addEventListener(t, (e) => { if (e.cancelable) e.preventDefault(); }, { passive: false });
  g.addEventListener('wheel', (e) => { e.preventDefault(); set(val - Math.sign(e.deltaY) * 0.03); }, { passive: false });
  g.onkeydown = (e) => {
    const by = { ArrowUp: 0.03, ArrowRight: 0.03, ArrowDown: -0.03, ArrowLeft: -0.03, PageUp: 0.15, PageDown: -0.15 }[e.key];
    if (by) { e.preventDefault(); set(val + by); } else if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); set(e.key === 'End' ? 1 : 0); }
  };
}
let bump = 0, glow = 0, lastStep = -1;
function draw() {
  raf = 0;
  if (!live) return;
  const g = engine.grid();
  if (g && status && status.clock) {
    const bar = Math.floor(g.beat / 4 + 1e-6), i = Math.floor((g.beat % 4) * 4 + 1e-6) % 16;
    const row = (deck) => {
      const n = nets[deck].findLast((x) => x.at <= status.bar) || nets[deck][0];
      if (!n || !n.steps.length) return [];
      const from = (((status.bar - n.at) * 16) % n.steps.length + n.steps.length) % n.steps.length;
      return n.steps.slice(from, from + 16);
    };
    const line = row('B');
    leds.forEach((l, k) => l.setAttribute('class', `led${k === i ? (line[k] === 2 ? ' ac' : ' on') : line[k] ? ' n' : ''}`));
    if (bar * 16 + i !== lastStep) { lastStep = bar * 16 + i; if (g.playing.A && row('A')[i]) bump = 1; }
  }
  bump *= 0.84;
  $('box').style.transform = calm.matches ? '' : `translateY(${(bump * 5).toFixed(2)}px)`;
  glow += (bump - glow) * 0.3;
  $('glow').style.opacity = calm.matches ? '' : (0.7 + glow * 0.45).toFixed(3);
  raf = requestAnimationFrame(draw);
}
// the tongue: a tap is another song, a hold keeps the phrase
const B = $('btn');
let holdTimer = 0, did = false, bp = null;
const down = () => { B.classList.add('down'); did = false; clearTimeout(holdTimer); if (live) holdTimer = setTimeout(() => { did = true; keep(); }, 450); };
const up = () => { if (!B.classList.contains('down')) return; B.classList.remove('down'); clearTimeout(holdTimer); if (did) return; if (!live) power(true); else another(); };
const cancel = () => { B.classList.remove('down'); clearTimeout(holdTimer); };
B.onpointerdown = (e) => { if (bp !== null || e.button) return; bp = e.pointerId; try { B.setPointerCapture(bp); } catch { /* gone */ } down(); };
B.onpointerup = (e) => { if (e.pointerId === bp) { bp = null; up(); } };
B.onpointercancel = B.onlostpointercapture = (e) => { if (e.pointerId === bp) { bp = null; cancel(); } };
for (const t of ['touchmove', 'touchend']) B.addEventListener(t, (e) => { if (e.cancelable) e.preventDefault(); }, { passive: false });
$('box').oncontextmenu = (e) => e.preventDefault();
B.onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) down(); } };
B.onkeyup = (e) => { if (e.key === ' ' || e.key === 'Enter') up(); };
B.onblur = cancel;
$('sw').onclick = () => power(!live);
$('sw').onkeydown = (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); power(!live); } };

// ---- a phone lets a page play on behind the lock screen while a media element plays; Web Audio alone does not count, so this one
// loops ten seconds of silence, and the music goes straight to the speaker
let quiet = null;
function idle(on) {
  const MS = navigator.mediaSession;
  if (MS) MS.playbackState = on ? 'playing' : 'paused';
  if (!on) { if (quiet) quiet.pause(); return; }
  if (!quiet) {
    const n = 80000, b = new DataView(new ArrayBuffer(44 + n * 2)), w = (o, t) => { for (let i = 0; i < 4; i++) b.setUint8(o + i, t.charCodeAt(i)); };
    w(0, 'RIFF'); b.setUint32(4, 36 + n * 2, true); w(8, 'WAVE'); w(12, 'fmt '); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true);
    b.setUint32(24, 8000, true); b.setUint32(28, 16000, true); b.setUint16(32, 2, true); b.setUint16(34, 16, true); w(36, 'data'); b.setUint32(40, n * 2, true);
    quiet = new Audio(); quiet.loop = true; quiet.src = URL.createObjectURL(new Blob([b], { type: 'audio/wav' }));
    if (MS) {
      try { MS.metadata = new MediaMetadata({ title: 'Acid forever', artist: 'BeatScript' }); } catch { /* not there */ }
      const act = (a, f) => { try { MS.setActionHandler(a, f); } catch { /* not there */ } };
      act('play', () => power(true)); act('pause', () => power(false)); act('nexttrack', () => { if (live) another(); });
    }
  }
  quiet.play().catch(() => {});
}
document.addEventListener('visibilitychange', () => { if (live && !document.hidden && ctx.state !== 'running') ctx.resume().catch(() => {}); });

// for the browser tests: what plays, and the parts
globalThis.__box = { get text() { return text; }, get status() { return status; }, get engine() { return engine; }, get ctx() { return ctx; }, get live() { return live; }, power, turn, another, keep };

// only the folder build.mjs writes has a worker of its own: on the site this page needs the network
if (document.documentElement.dataset.offline && 'serviceWorker' in navigator && isSecureContext) navigator.serviceWorker.register('./sw.js', { updateViaCache: 'none' }).catch(() => {});
