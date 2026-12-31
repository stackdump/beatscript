// The listener's EQ in headless Chrome, under the site's own CSP, with the real module.
//
//   BEATSCRIPT_WASM=<dir> node site/test/listener-eq-browser.mjs [--part sound|editor|write|radio] [--shots <dir>]
//
// sound    the stage by itself in an OfflineAudioContext: flat and back-at-flat are the source's own samples; +9 on all three
//          stays under -1 dBTP; a turn makes no click
// editor   the live engine and a render: what reaches the output changes, the text, the CID and the rendered WAV do not; the
//          first turn on a playing render keeps its place; a reload keeps the setting; the keys; desktop and phone layouts
// write    "Write to code": what the press, its undo and its redo do to the text, the sliders and the sound (level and bands at the
//          output, before and after), on the live engine and on a render; off while flat or in error; keys; desktop and phone
// radio    the same controls on /radio, on a track and over a jump to the next one
// (no --part: all four; they do not depend on each other)

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k) => { const i = process.argv.indexOf(`--${k}`); return i > 0 ? process.argv[i + 1] : null; };
const part = arg('part');
const shots = arg('shots');
const wasm = process.env.BEATSCRIPT_WASM || path.join(here, '..', 'web', 'wasm');
if (!fs.existsSync(path.join(wasm, 'beatscript_bg.wasm'))) {
  console.log(`# skip: no ${wasm}/beatscript_bg.wasm (scripts/build-web-wasm.sh ${wasm})`);
  process.exit(0);
}
if (shots) fs.mkdirSync(shots, { recursive: true });
const failures = [];
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'FAIL'} - ${what}`); if (!ok) failures.push(what); };

const web = fs.mkdtempSync(path.join(os.tmpdir(), 'beatscript-listener-eq-'));
fs.cpSync(path.join(here, '..', 'web'), web, { recursive: true });
fs.mkdirSync(path.join(web, 'wasm'), { recursive: true });
for (const f of fs.readdirSync(wasm)) if (/^beatscript(_bg)?\.(js|wasm)$|^hashes\.json$/.test(f)) fs.copyFileSync(path.join(wasm, f), path.join(web, 'wasm', f));
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn(process.execPath, [path.join(here, 'mock-server.mjs'), '--port', String(port), '--web', web, '--csp', 'strict'], { stdio: ['ignore', 'ignore', 'inherit'] });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 100; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
process.on('exit', () => { try { server.kill(); } catch { /* gone */ } try { fs.rmSync(web, { recursive: true, force: true }); } catch { /* busy */ } });

// a pad and a kick, the same every bar (2 s): any bar is as loud as the last, and it is never silent
const SONG = '#! name: listener eq\ntempo 120\nkey am\nlet four = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\nsection verse 8 bars {\n  deck A: kick four\n  deck B: melody a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4 a4\n}\narrange verse verse\n';

// in the page: what a node puts out, block by block
const TAP = `window.__tap = (ctx, node) => { const sp = ctx.createScriptProcessor(1024, 2, 1); const t = { blocks: [] };
  sp.onaudioprocess = (e) => { const l = e.inputBuffer.getChannelData(0); let s = 0, p = 0; for (const v of l) { s += v * v; p = Math.max(p, Math.abs(v)); } t.blocks.push([s / l.length, p]); };
  node.connect(sp); sp.connect(ctx.destination); t.sp = sp; return t; };
  window.__level = async (t, s) => { const from = t.blocks.length; await new Promise((r) => setTimeout(r, s * 1000)); const b = t.blocks.slice(from); return { n: b.length, db: 10 * Math.log10(b.reduce((a, x) => a + x[0], 0) / b.length + 1e-12), quiet: b.filter((x) => x[0] < 1e-9).length, peak: Math.max(...b.map((x) => x[1])) }; };`;

async function page(width, height, opts = {}) {
  const b = await launch({ width, height, ...opts });
  await b.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.__violations = []; document.addEventListener('securitypolicyviolation', (e) => window.__violations.push(e.violatedDirective + ' ' + e.blockedURI)); ${TAP}` });
  if (width < 600) { await b.resize(width, height); await b.cdp('Emulation.setTouchEmulationEnabled', { enabled: true }); }
  return b;
}
const turn = (b, v) => b.eval(`(() => { for (const [k, v] of Object.entries(${JSON.stringify(v)})) { const i = document.querySelector('#listener-eq input[data-band="' + k + '"]'); i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); } })()`);
const controls = (b) => b.eval(`(() => { const h = document.getElementById('listener-eq'); return { role: h.getAttribute('role'), label: h.getAttribute('aria-label'), bands: [...h.querySelectorAll('input')].map((i) => ({ label: i.getAttribute('aria-label'), text: i.getAttribute('aria-valuetext'), v: i.value })), reset: h.querySelector('button').getAttribute('aria-disabled') }; })()`);
async function layout(b, what, touch, keys = 1) {
  const r = await b.eval(`(() => { const h = document.getElementById('listener-eq'); const box = h.getBoundingClientRect(); return { w: innerWidth, h: innerHeight, page: document.documentElement.scrollWidth, box: [box.left, box.top, box.right, box.bottom], items: [...h.querySelectorAll('input,button')].map((e) => { const q = e.getBoundingClientRect(); const at = document.elementFromPoint(q.x + q.width / 2, q.y + q.height / 2); return [q.width, q.height, at === e]; }) }; })()`);
  check(r.page <= r.w && r.box[0] >= 0 && r.box[2] <= r.w && r.box[1] >= 0 && r.box[3] <= r.h, `${what}: on the screen, nothing overflows (${JSON.stringify(r.box.map(Math.round))} in ${r.w}x${r.h})`);
  check(r.items.length === 3 + keys && r.items.every(([w, h, top]) => top && w >= 44 && h >= (touch ? 44 : 16)), `${what}: three sliders and ${keys === 2 ? 'two keys' : 'Reset'}, ${touch ? '44 px, ' : ''}none covered (${r.items.map(([w, h]) => `${Math.round(w)}x${Math.round(h)}`).join(' ')})`);
}
const clean = async (b, what) => {
  const errs = b.errors().filter((l) => !/favicon|404/.test(l.text));
  const v = await b.eval('window.__violations');
  check(!errs.length && !v.length, `${what}: no error, no CSP violation (${JSON.stringify([...errs.map((e) => e.text), ...v]).slice(0, 300)})`);
};

async function sound() {
  const b = await page(800, 600);
  await b.goto(`${base}/`);
  const r = await b.eval(`(async () => {
    const { ListenerEqStage } = await import('/js/listener-eq.js');
    const module = await WebAssembly.compile(await (await fetch('/wasm/beatscript_bg.wasm')).arrayBuffer());
    const SR = 48000;
    const run = async (seconds, make, turns) => {
      const ctx = new OfflineAudioContext(2, seconds * SR, SR);
      const buf = ctx.createBuffer(2, seconds * SR, SR);
      for (const ch of [0, 1]) make(buf.getChannelData(ch), ch);
      const src = ctx.createBufferSource(); src.buffer = buf;
      const g = ctx.createGain(); src.connect(g); g.connect(ctx.destination); src.start();
      const stage = new ListenerEqStage({ context: ctx, source: g, destination: ctx.destination, module: async () => module });
      const states = []; stage.onState = (s) => states.push(s);
      for (const [t, v] of turns) ctx.suspend(t).then(async () => { stage.set(v); await stage.loading; await new Promise((r) => setTimeout(r, 60)); ctx.resume(); });
      const out = await ctx.startRendering();
      return { inp: [0, 1].map((c) => buf.getChannelData(c)), out: [0, 1].map((c) => out.getChannelData(c)), states };
    };
    const noise = (d, ch) => { let s = 1234567 + ch; for (let i = 0; i < d.length; i++) { s = (s * 1103515245 + 12345) & 0x7fffffff; d[i] = 0.55 * Math.sin(i * 60 * 2 * Math.PI / SR) + 0.3 * (s / 0x3fffffff - 1) + (i % 6000 < 40 ? 0.15 : 0); } };
    const sine = (d) => { for (let i = 0; i < d.length; i++) d[i] = 0.1 * Math.sin(i * 440 * 2 * Math.PI / SR); };
    const same = (r, a, z) => { for (const c of [0, 1]) for (let i = a * SR; i < z * SR; i++) if (r.inp[c][i] !== r.out[c][i]) return false; return true; };
    // 4x true peak: a 48-tap windowed sinc between the samples
    const T = []; for (let p = 0; p < 4; p++) { const h = []; for (let k = -24; k < 24; k++) { const x = k + 1 - p / 4 - 0 ; const y = x === 0 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x); const w = 0.5 + 0.5 * Math.cos(Math.PI * x / 25); h.push(y * w); } T.push(h); }
    const tp = (x) => { let m = 0; for (let i = 24; i < x.length - 25; i++) { if (Math.abs(x[i]) < 0.5 && Math.abs(x[i + 1]) < 0.5) continue; for (const h of T) { let s = 0; for (let k = 0; k < 48; k++) s += h[k] * x[i + k - 23]; m = Math.max(m, Math.abs(s)); } } return 20 * Math.log10(m); };
    // the standard's meter (ITU-R BS.1770-4 annex 2: 4x, 12 taps a phase), which the limiter and listen hold to; the sinc above is
    // stricter, and reads a few tenths more on noise this loud
    const P0 = [0.001708984375, 0.010986328125, -0.0196533203125, 0.033203125, -0.0594482421875, 0.1373291015625, 0.97216796875, -0.102294921875, 0.047607421875, -0.026611328125, 0.014892578125, -0.00830078125];
    const P1 = [-0.0291748046875, 0.029296875, -0.0517578125, 0.089111328125, -0.16650390625, 0.465087890625, 0.77978515625, -0.2003173828125, 0.1015625, -0.0582275390625, 0.0330810546875, -0.0189208984375];
    const ITU = [P0, P1, [...P1].reverse(), [...P0].reverse()];
    const itu = (x) => { let m = 0; for (let i = 11; i < x.length; i++) for (const h of ITU) { let s = 0; for (let k = 0; k < 12; k++) s += h[k] * x[i - k]; m = Math.max(m, Math.abs(s)); } return 20 * Math.log10(m); };
    const flat = await run(1, noise, [[0.25, [0, 0, 0]]]);
    const loud = await run(2, noise, [[0, [9, 9, 9]]]);
    const back = await run(3, noise, [[0.5, [9, -9, 4]], [1, [0, 0, 0]], [2.5, [0, 0, 0]]]);
    const tone = await run(2, sine, [[0.5, [9, 9, 9]], [1, [-9, -9, -9]], [1.5, [0, 0, 0]]]);
    let step = 0; for (let i = 1; i < tone.out[0].length; i++) step = Math.max(step, Math.abs(tone.out[0][i] - tone.out[0][i - 1]));
    let hole = 1; for (let i = 0; i + 480 <= tone.out[0].length; i += 480) { let m = 0; for (let k = 0; k < 480; k++) m = Math.max(m, Math.abs(tone.out[0][i + k])); hole = Math.min(hole, m); }
    return { flat: same(flat, 0, 1), inTp: itu(loud.inp[0]), outTp: Math.max(...loud.out.map((x) => itu(x))), strict: Math.max(...loud.out.map((x) => tp(x))), states: loud.states, changed: !same(back, 0.6, 0.9), before: same(back, 0, 0.49), after: same(back, 1.6, 3), step, hole };
  })()`, true);
  check(r.flat, 'flat: every sample is the source\'s own');
  check(r.states.join() === 'on' && r.outTp <= -1 && r.outTp > -4 && r.strict < 0, `+9 dB on all three: ${r.outTp.toFixed(2)} dBTP, under the -1 ceiling (the source ${r.inTp.toFixed(2)}; a stricter meter reads ${r.strict.toFixed(2)}, under full scale)`);
  check(r.changed && r.before && r.after, `turned it changes the sound; before the turn and back at flat it is the source's own samples (${[r.changed, r.before, r.after]})`);
  // 440 Hz at 0.1 x at most +13 dB steps 0.026 a sample
  check(r.step < 0.03, `no click on a turn: the largest step is ${r.step.toFixed(4)}`);
  check(r.hole > 0.02, `no gap on a turn: every 10 ms has sound (the quietest peaks at ${r.hole.toFixed(4)})`);
  await b.close();
}

async function editor() {
  const b = await page(1280, 800);
  const ready = () => b.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready; return true })()', true);
  const open = async () => { if (await b.eval(`document.getElementById('t-set').hidden`)) await b.click('#btn-sound'); await sleep(80); };
  await b.goto(`${base}/`);
  await ready();
  await b.eval(`__app.setProgram(${JSON.stringify(SONG)}, { name: 'eq', quiet: true, keepHash: true }), true`);
  await open();
  const c = await controls(b);
  check(c.role === 'group' && c.label === 'EQ for listening' && c.bands.map((x) => x.label).join() === 'EQ Low,EQ Mid,EQ High' && c.bands.every((x) => x.text === '0 dB') && c.reset === 'true', `three named sliders at 0 dB in a named group (${JSON.stringify(c)})`);
  await layout(b, 'desktop', false, 2);
  if (shots) await b.shot(path.join(shots, 'editor-desktop-flat.png'));

  // ---- the live engine
  await b.click('#src-engine');
  await b.click('#btn-play');
  await b.waitFor(`__app.driver && __app.driver.last && __app.driver.last.status && __app.driver.last.status.bar >= 1`, 30000);
  await b.eval(`window.__t = __tap(__app.ctx, __app.analyser), true`);
  await sleep(300);
  const text0 = await b.eval('__app.editor.text ?? __app.editor.ta.value');
  const dry = await b.eval('__level(__t, 4)', true);
  await open();
  await turn(b, { low: -9, mid: -9, high: -9 });
  const turning = await b.eval('__level(__t, 1.5)', true);
  const cut = await b.eval('__level(__t, 4)', true);
  check(dry.db - cut.db > 4 && dry.db - cut.db < 14, `the live engine: all three down is quieter at the output (${dry.db.toFixed(1)} to ${cut.db.toFixed(1)} dB)`);
  check(turning.quiet === 0, `and there is no gap while it is turned (${turning.quiet} silent blocks of ${turning.n})`);
  await turn(b, { low: 9, mid: 9, high: 9 });
  await sleep(300);
  const up = await b.eval('__level(__t, 4)', true);
  check(up.db > dry.db + 1 && up.peak <= 0.892, `all three up is louder, and its peak is held (${up.db.toFixed(1)} dB, peak ${up.peak.toFixed(3)})`);
  if (shots) { await open(); await b.shot(path.join(shots, 'editor-desktop-turned.png')); }
  check((await b.eval('__app.editor.text ?? __app.editor.ta.value')) === text0, 'the program\'s text is untouched');

  // ---- keys and Reset
  await turn(b, { low: 0, mid: 0, high: 0 });
  await open();
  await b.eval(`document.querySelector('#listener-eq input[data-band="low"]').focus()`);
  for (let i = 0; i < 4; i++) await b.key('ArrowRight', { code: 'ArrowRight', vk: 39 });
  check((await b.eval(`localStorage.getItem('beatscript.listenerEq')`)) === '2,0,0' && (await controls(b)).bands[0].text === '+2 dB', `the arrow keys turn a knob half a dB a press, and it is kept (${await b.eval(`localStorage.getItem('beatscript.listenerEq')`)})`);
  await b.eval(`document.querySelector('#listener-eq button').focus()`);
  await b.key('Enter');
  check((await b.eval(`localStorage.getItem('beatscript.listenerEq')`)) === '0,0,0' && (await b.eval(`document.activeElement.className`)) === 'leq-reset', 'Reset by key: flat, and the focus stays');
  await b.waitFor('!__app.eqStage.connected', 5000);
  check(true, 'flat again, the stage leaves the sound');
  await b.eval(`document.getElementById('btn-play').click()`);

  // ---- a render: the same file with the EQ on, its place kept over the first turn
  await open();
  await b.click('#src-render');
  await b.eval(`document.getElementById('btn-play').click()`);
  await b.waitFor(`__app.player && __app.player.kind === 'render' && __app.player.state === 'playing'`, 60000);
  check((await b.eval('__app.player.transport.routed')) === false, 'flat, a render plays as it always did: on its own <audio>');
  await sleep(1500);
  const sync = await b.eval(`(async () => {
    const at = () => ({ m: __app.player.mediaTime(), w: performance.now() / 1000 });
    const a = at(); const old = __app.player.transport.el; const pauses = []; old.addEventListener('pause', () => pauses.push(performance.now()));
    const i = document.querySelector('#listener-eq input[data-band="low"]'); i.value = '9'; i.dispatchEvent(new Event('input', { bubbles: true }));
    for (let k = 0; k < 300 && !__app.player.transport.routed; k++) await new Promise((r) => setTimeout(r, 10));
    const el = __app.player.transport.el; const on = { routed: __app.player.transport.routed, both: !old.paused && !el.paused, apart: el.currentTime - old.currentTime };
    await new Promise((r) => setTimeout(r, 700));
    const z = at();
    return { ...on, drift: (z.m - a.m) - (z.w - a.w), oldGone: old.paused, playing: !el.paused, lat: __app.ctx.outputLatency || __app.ctx.baseLatency };
  })()`, true);
  check(sync.routed && sync.both && sync.oldGone && sync.playing, `the first turn while it plays: a second element takes over while the first still sounds (${JSON.stringify(sync)})`);
  check(Math.abs(sync.drift) < 0.08, `and it keeps its place (${(sync.drift * 1000).toFixed(0)} ms off after 0.7 s)`);
  const rendered = await b.eval('__level(__t, 2)', true);
  check(rendered.db > -60 && rendered.quiet === 0, `a render goes through the EQ (${rendered.db.toFixed(1)} dB at the output)`);
  const same = await b.eval(`(async () => {
    const { renderOnce } = await import('/js/render-client.js');
    const text = ${JSON.stringify(SONG)}; const module = await __app.compiledModule();
    const hash = async () => { const r = (await renderOnce(module, text, {})).result; const d = new Float32Array(r.left.length * 2); d.set(r.left); d.set(r.right, r.left.length); return [...new Uint8Array(await crypto.subtle.digest('SHA-256', d))].map((x) => x.toString(16).padStart(2, '0')).join(''); };
    const cid = () => __app.beatscript.check(text).cid;
    const on = [await hash(), cid(), localStorage.getItem('beatscript.listenerEq')];
    document.querySelector('#listener-eq button').click();
    return { on, off: [await hash(), cid(), localStorage.getItem('beatscript.listenerEq')] };
  })()`, true);
  check(same.on[2] === '9,0,0' && same.off[2] === '0,0,0' && same.on[0] === same.off[0] && !!same.on[1] && same.on[1] === same.off[1], `the render's samples and the CID are the same with the EQ on and flat (${same.on[0].slice(0, 12)}, ${same.on[1]})`);
  await b.eval(`document.getElementById('btn-play').click()`);

  // ---- a reload, then a phone
  await turn(b, { low: 3, mid: -2, high: 4.5 });
  await b.goto(`${base}/`);
  await ready();
  const kept = await controls(b);
  check(kept.bands.map((x) => x.text).join() === '+3 dB,−2 dB,+4.5 dB', `a reload keeps it (${kept.bands.map((x) => x.text).join(' ')})`);
  await b.eval(`__app.setProgram(${JSON.stringify(SONG)}, { name: 'eq', quiet: true, keepHash: true }), true`);
  await b.eval(`document.getElementById('btn-play').click()`);
  await b.waitFor(`__app.eqStage && __app.eqStage.connected && __app.isPlaying()`, 60000);
  check(true, 'and Play after it plays with the EQ on');
  await b.eval(`document.getElementById('btn-play').click()`);
  await b.resize(390, 844);
  await b.cdp('Emulation.setTouchEmulationEnabled', { enabled: true });
  await sleep(300);
  await open();
  await layout(b, 'phone', true, 2);
  if (shots) await b.shot(path.join(shots, 'editor-phone.png'));
  await clean(b, 'the editor');
  await b.close();

  // a new visitor's player (the landing) is over the same transport
  const n = await page(390, 844, { newcomer: true });
  await n.goto(`${base}/`);
  await n.waitFor(`!!document.getElementById('hero-play') && !!window.__app`, 20000);
  await n.eval(`document.getElementById('btn-sound').click()`);
  await sleep(200);
  await layout(n, 'the landing player on a phone', true, 2);
  if (shots) await n.shot(path.join(shots, 'player-phone.png'));
  await n.close();
}

// low, mid, high and all of what the analyser hears, dB, over whole bars of a song that repeats every 2 s (every sample of them, so
// that where in the bar it starts does not matter)
const BANDS = `window.__bands = async (s) => {
  const ctx = __app.ctx; const want = Math.round(s * ctx.sampleRate);
  const cut = (type, f) => { const b = ctx.createBiquadFilter(); b.type = type; b.frequency.value = f; return b; };
  const chains = [[cut('lowpass', 250)], [cut('highpass', 250), cut('lowpass', 4000)], [cut('highpass', 4000)], [ctx.createGain()]];
  const out = await Promise.all(chains.map((c) => new Promise((res) => {
    c.forEach((n, i) => (i ? c[i - 1] : __app.analyser).connect(n));
    const sp = ctx.createScriptProcessor(1024, 1, 1); let sum = 0, n = -4096;
    sp.onaudioprocess = (e) => { for (const v of e.inputBuffer.getChannelData(0)) { if (n >= 0 && n < want) sum += v * v; n++; } if (n >= want) { sp.onaudioprocess = null; __app.analyser.disconnect(c[0]); sp.disconnect(); res(10 * Math.log10(sum / want)); } };
    c.at(-1).connect(sp); sp.connect(ctx.destination);
  })));
  return out;
}`;
const apart = (a, b) => a.map((v, i) => Number((b[i] - v).toFixed(2)));
const near = (a, b, by) => apart(a, b).every((d) => Math.abs(d) <= by);

async function write() {
  const b = await page(1280, 800);
  const text = () => b.eval('__app.editor.text');
  const kept = () => b.eval(`localStorage.getItem('beatscript.listenerEq')`);
  const open = async () => { if (await b.eval(`document.getElementById('t-set').hidden`)) await b.click('#btn-sound'); await sleep(80); };
  const load = (t) => b.eval(`__app.setProgram(${JSON.stringify(t)}, { name: 'eq', quiet: true, keepHash: true }), __app.runCheckNow(), true`);
  const off = () => b.eval(`document.querySelector('.leq-write').getAttribute('aria-disabled')`);
  const toast = () => b.eval(`[...document.querySelectorAll('.toast')].at(-1)?.textContent || ''`);
  const undo = async (redo = false) => { await b.eval('__app.editor.ta.focus()'); await b.eval(`document.execCommand('${redo ? 'redo' : 'undo'}')`); await sleep(50); };
  await b.goto(`${base}/`);
  await b.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready; return true })()', true);
  await b.eval(BANDS);
  const HEAD = '#! beatscript 2\n# a comment \u2014 kept\n';
  const song = HEAD + SONG;
  const line = (t) => t.replace('key am\n', 'key am\nmaster: low 5db\nmaster: mid -3db\nmaster: high 4db\n');
  await load(song);
  await open();

  // ---- off, and why
  const key = await b.eval(`(() => { const k = document.querySelector('.leq-write'); return [k.tagName, k.type, k.textContent, k.tabIndex, document.getElementById(k.getAttribute('aria-describedby')).textContent]; })()`);
  check(key[0] === 'BUTTON' && key[1] === 'button' && key[2] === 'Write to code' && key[3] === 0 && /your ears/.test(key[4]), `a named button in the tab order, described by the note (${key.join(' | ')})`);
  check(await off() === 'true', 'flat: it is off');
  await b.click('.leq-write');
  check(await text() === song, 'and pressed all the same, nothing is written');
  await turn(b, { low: 5, mid: -3, high: 4 });
  check(await off() === 'false', 'turned: it is on');
  await load('deck A: kick (');
  check(await off() === 'true' && /errors/.test(await b.eval(`document.querySelector('.leq-note').textContent`)), 'a program with errors: it is off, and the note says why');
  await load(song);
  check(await off() === 'false', 'a program that checks: on again');
  if (shots) { await open(); await b.shot(path.join(shots, 'write-desktop-before.png')); }

  // ---- the live engine
  await b.click('#src-engine');
  await b.click('#btn-play');
  await b.waitFor(`__app.driver && __app.driver.last && __app.driver.last.status && __app.driver.last.status.bar >= 1`, 30000);
  await b.eval(`window.__t = __tap(__app.ctx, __app.analyser), true`);
  await sleep(6000); // the auto master settles
  const before = await b.eval('__bands(4)', true);
  await open();
  await b.click('.leq-write');
  const sent = await b.eval('({ now: __app.eqNow(), off: __app.eqWrites.offset() })');
  check(await text() === line(song), 'pressed: three lines under the settings, and every other byte is kept');
  check(await kept() === '0,0,0' && (await controls(b)).bands.every((x) => x.text === '0 dB') && await off() === 'true', 'the sliders are flat, and the button is off');
  check(sent.now.join() === '5,-3,4', `until the bar the program lands on, the page goes on adding it (${sent.now})`);
  check(/written/i.test(await toast()) && !/btw/i.test(await toast()), `it says so: ${await toast()}`);
  if (shots) { await open(); await b.shot(path.join(shots, 'write-desktop-after.png')); }
  const turning = b.eval('__level(__t, 3)', true);
  await b.waitFor('__app.eqWrites.offset().every((v) => v === 0)', 8000, 20);
  check((await turning).quiet === 0, 'no gap while it changes hands');
  await b.waitFor('!__app.eqStage.connected', 5000);
  const after = await b.eval('__bands(4)', true);
  check(near(before, after, 1), `the live engine, auto master on, sounds as it did: low, mid, high, all ${JSON.stringify(apart(before, after))} dB apart`);

  // ---- undo and redo
  await undo();
  check(await text() === song && await kept() === '5,-3,4', `one undo: the text is back, and the sliders have the setting again (${await kept()})`);
  const undone = await b.eval('__bands(4)', true);
  check(near(after, undone, 0.5), `and nothing is heard of it (${JSON.stringify(apart(after, undone))} dB)`);
  await undo(true);
  check(await text() === line(song) && await kept() === '0,0,0', 'redo: written, and flat, again');
  await undo();
  await turn(b, { low: 0, mid: 0, high: 0 });
  await b.eval(`document.getElementById('btn-play').click()`);

  // ---- by key, over what is there, past the range
  const own = song.replace('key am\n', 'key am\nmaster: auto off   # mine\nmaster: low +7db   # warm\n');
  await load(own);
  await turn(b, { low: 5, mid: 0, high: -2 });
  await open();
  await b.eval(`document.querySelector('.leq-write').focus()`);
  await b.key('Enter');
  check(await text() === own.replace('low +7db', 'low 9db').replace('# warm\n', '# warm\nmaster: high -2db\n'), 'Enter: the line that was there is edited, a new one goes under it, the comments and auto off stay');
  check((await b.eval('document.activeElement.className')) === 'leq-write', 'the focus stays on the key (a phone\'s keyboard stays down)');
  check(/limited to \+9 dB/.test(await toast()), `and what was limited is said: ${await toast()}`);

  // ---- a render: the press is not heard, the next Play has it
  await load(own.replace('low +7db', 'low 1db'));
  await turn(b, { low: 5, mid: -3, high: 4 });
  await open();
  await b.click('#src-render');
  await b.eval(`document.getElementById('btn-play').click()`);
  await b.waitFor(`__app.player && __app.player.kind === 'render' && __app.player.state === 'playing' && __app.player.transport.routed`, 60000);
  await sleep(600);
  const level = (v) => b.eval(`(() => { const l = document.getElementById('level'); l.value = '${v}'; l.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const d0 = await b.eval('__bands(4)', true); // at the page's own volume, 0.8
  await level(1);
  await sleep(300);
  const r0 = await b.eval('__bands(4)', true);
  await open();
  await b.click('.leq-write');
  check(await kept() === '0,0,0' && (await b.eval('__app.eqNow().join()')) === '5,-3,4' && /Press Play/.test(await toast()), `a render plays on as it was, and it says to press Play (${await toast()})`);
  await b.eval(`__app.play('key'), true`);
  await b.waitFor(`__app.player && __app.player.kind === 'render' && __app.player.state === 'playing' && __app.eqNow().every((v) => v === 0)`, 60000);
  await sleep(600);
  const r1 = await b.eval('__bands(4)', true);
  await level(0.8);
  await sleep(300);
  const d1 = await b.eval('__bands(4)', true);
  check(near(r0, r1, 0.5), `the new render, auto master off, sounds as it did: ${JSON.stringify(apart(r0, r1))} dB apart at full volume`);
  // the page's volume comes before the sliders' limiter and after the program's: turned down, the sliders had room that a loud program has not
  check(near(d0, d1, 1.5), `and at the page's own volume, where the sliders' limiter has room the program's has not: ${JSON.stringify(apart(d0, d1))} dB apart`);
  await b.eval(`document.getElementById('btn-play').click()`);

  // ---- a phone
  await load(song);
  await turn(b, { low: 5, mid: -3, high: 4 });
  await b.resize(390, 844);
  await b.cdp('Emulation.setTouchEmulationEnabled', { enabled: true });
  await sleep(300);
  await open();
  await layout(b, 'phone', true, 2);
  if (shots) await b.shot(path.join(shots, 'write-phone-before.png'));
  const at = await b.rect('.leq-write');
  await b.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: at.x + at.w / 2, y: at.y + at.h / 2 }] });
  await b.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await sleep(300);
  check(await text() === line(song) && await kept() === '0,0,0', 'a tap writes it');
  if (shots) await b.shot(path.join(shots, 'write-phone-after.png'));
  await clean(b, 'write');
  await b.close();
}

async function radio() {
  const b = await page(1280, 900);
  await b.goto(`${base}/radio`);
  await b.waitFor(`!!window.__radio || !!document.querySelector('#listener-eq input')`, 20000);
  check(await b.eval(`document.getElementById('listener-eq').hidden`), 'the EQ is behind its key');
  check(await b.eval(`!document.querySelector('.leq-write')`), 'the radio has no "Write to code": there is no text to write into');
  await b.click('#p-eq');
  await sleep(100);
  check((await b.eval(`document.getElementById('p-eq').getAttribute('aria-expanded')`)) === 'true', 'the key opens it, and says so');
  await layout(b, 'radio, desktop', false);
  await turn(b, { low: 6, mid: 0, high: -3 });
  check((await b.eval(`document.getElementById('p-eq').getAttribute('aria-label')`)) === 'EQ, on', 'the key says the EQ is on');
  if (shots) await b.shot(path.join(shots, 'radio-desktop.png'));
  await b.click('#p-play');
  await b.waitFor(`!!(window.__radio && __radio.isPlaying() && __radio.eqStage && __radio.eqStage.connected)`, 60000);
  await b.eval(`window.__t = __tap(__radio.ctx, __radio.analyser), true`);
  await sleep(3000);
  const one = await b.eval('__level(__t, 2)', true);
  check(one.db > -70, `a track sounds through the EQ (${one.db.toFixed(1)} dB)`);
  await b.eval(`document.getElementById('p-next').click()`);
  await sleep(4000);
  const two = await b.eval('__level(__t, 3)', true);
  check(two.db > -70 && (await b.eval('__radio.eqStage.connected && !__radio.eqStage.failed')), `the next one too (${two.db.toFixed(1)} dB)`);
  await b.eval(`document.getElementById('p-play').click()`);
  await b.resize(390, 844);
  await b.cdp('Emulation.setTouchEmulationEnabled', { enabled: true });
  await sleep(300);
  await b.eval(`document.getElementById('p-eq').scrollIntoView({ block: 'center' })`);
  await sleep(100);
  await layout(b, 'radio, phone', true);
  if (shots) await b.shot(path.join(shots, 'radio-phone.png'));
  await clean(b, 'the radio');
  await b.close();
}

const parts = { sound, editor, write, radio };
for (const [name, run] of Object.entries(parts)) {
  if (part && part !== name) continue;
  console.log(`# ${name}`);
  try { await run(); } catch (e) { check(false, `${name}: ${e.stack || e}`); }
}
console.log(failures.length ? `# ${failures.length} failed` : '# all passed');
process.exit(failures.length ? 1 : 0);
