#!/usr/bin/env node
// local-audio-browser.mjs: "Your audio" in a real headless Chrome, against the mock server under the strict CSP.
//
//   node site/test/local-audio-browser.mjs [--shots <dir>] [--only main|sizes]
//
// It makes its own click track (no recording in the repository), adds it through the page's own picker and by a drop, plays a program
// that names it, and checks that
//   - it sounds, and its clicks fall where the program's beats say, measured on the page's output against the net's kick;
//   - it stops and starts again on its sections' bar lines, at another tempo than its own;
//   - it is found again after a reload, asked for when it is gone, and the rest of the program plays meanwhile;
//   - NO REQUEST CARRIES IT: every byte the browser sends goes through a proxy that keeps it, and none of it is the audio, its samples,
//     the file's name or its hash, while the tab reports to an assistant's session, a draft is kept, and the panels are used.
// Skips (exit 0) when the wasm is not built or Chrome is not installed.
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.resolve(here, '..', 'web');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const shots = arg('shots', null);
const only = arg('only', null);
if (!fs.existsSync(path.join(web, 'wasm', 'beatscript_bg.wasm'))) { console.log('SKIP local-audio-browser: no built module in site/web/wasm'); process.exit(0); }
if (!fs.existsSync(CHROME)) { console.log(`SKIP local-audio-browser: no Chrome at ${CHROME}`); process.exit(0); }
if (shots) fs.mkdirSync(shots, { recursive: true });

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail !== '' ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

// ---- the click track: 100 BPM, bar 0 at 0.25 s, a 1 ms burst at 6 kHz on every half beat (so that the kick's beat is clear of it) ----
const SRC_BPM = 100, OFFSET = 0.25, SR = 44100, SECONDS = 40;
const NAME = 'Quarry Lane demo (unreleased).wav';
function clickTrack(seed = 0) {
  const n = SR * SECONDS;
  const buf = Buffer.alloc(44 + n * 4);
  buf.write('RIFF', 0); buf.writeUInt32LE(36 + n * 4, 4); buf.write('WAVEfmt ', 8); buf.writeUInt32LE(16, 16); buf.writeUInt16LE(1, 20); buf.writeUInt16LE(2, 22);
  buf.writeUInt32LE(SR, 24); buf.writeUInt32LE(SR * 4, 28); buf.writeUInt16LE(4, 32); buf.writeUInt16LE(16, 34); buf.write('data', 36); buf.writeUInt32LE(n * 4, 40);
  // (a floor of noise 60 dB down, so that a stretch of the file is like no other bytes a request could have)
  let r = 12345 + seed;
  for (let i = 0; i < n; i++) { r = (r * 1103515245 + 12345) & 0x7fffffff; const v = (r % 33) - 16; buf.writeInt16LE(v, 44 + i * 4); buf.writeInt16LE(-v, 46 + i * 4); }
  for (let k = 0; ; k++) {
    const at = Math.round((OFFSET + ((k + 0.5) * 60) / SRC_BPM) * SR);
    if (at + 50 >= n) break;
    for (let i = 0; i < 44; i++) { const v = Math.round(28000 * Math.sin((2 * Math.PI * 6000 * (i + 0.5)) / SR)); buf.writeInt16LE(v, 44 + (at + i) * 4); buf.writeInt16LE(v, 46 + (at + i) * 4); }
  }
  return buf;
}
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'local-audio-'));
const wav = clickTrack();
const wavPath = path.join(dir, NAME);
fs.writeFileSync(wavPath, wav);
const otherPath = path.join(dir, 'Another file.wav');
fs.writeFileSync(otherPath, clickTrack(7).subarray(0, 44 + SR * 4 * 3));
const HASH = createHash('sha256').update(wav).digest('hex');

// 120 BPM: the recording turns 1.2 times as fast. Bars 0-1 with it, 2-3 without, 4-5 from a named place (its bar 4)
const BPM = 120;
const program = (hash) => `#! beatscript 2
#! name: Tape
use restricted
tempo ${BPM}
let tape = audio "sha256:${hash}" bpm ${SRC_BPM} offset ${OFFSET}s
cue tape.later at bar 4
section one 2 bars {
  deck A: tape
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
section two 2 bars {
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
section three 4 bars {
  deck A: tape @later
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
arrange one two three
`;
// the recording alone (bars 0-1), with a net (2-3), alone (4) and resting with nothing else on (5), then the net alone (6-7)
const turns = (hash) => program(hash).replace(/section one[\s\S]*/, `section one 2 bars {
  deck A: tape
}
section two 2 bars {
  deck A: tape @later
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
section three 2 bars {
  for 1 bars: deck A: tape @later
}
section four 2 bars {
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
arrange one two three four
`);
const PLAIN = '#! beatscript 2\n#! name: Nothing to hide\ntempo 124\ndeck B: kick x ~ ~ ~ x ~ ~ ~\n';

// ---- the servers: the page's own, and in front of it a proxy that keeps every request whole -------------------------------------
const freePort = () => new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const back = await freePort(), front = await freePort();
const server = spawn(process.execPath, [path.join(here, 'mock-server.mjs'), '--port', String(back), '--csp', 'strict'], { stdio: 'ignore' });
const sent = []; // {method, url, headers, body}
const proxy = http.createServer((req, res) => {
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', () => {
    const body = Buffer.concat(chunks);
    sent.push({ method: req.method, url: req.url, headers: JSON.stringify(req.rawHeaders), body });
    const up = http.request({ host: '127.0.0.1', port: back, method: req.method, path: req.url, headers: { ...req.headers, host: `127.0.0.1:${back}` } }, (r) => {
      res.writeHead(r.statusCode, r.headers);
      r.pipe(res);
    });
    up.on('error', () => { res.writeHead(502); res.end(); });
    res.on('close', () => up.destroy());
    up.end(body);
  });
});
await new Promise((r) => proxy.listen(front, '127.0.0.1', r));
const stop = () => { try { server.kill('SIGKILL'); } catch { /* gone */ } proxy.closeAllConnections(); proxy.close(); fs.rmSync(dir, { recursive: true, force: true }); };
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 80; i++) { try { await fetch(`http://127.0.0.1:${back}/`); break; } catch { await sleep(100); } }
const base = `http://127.0.0.1:${front}`;

/** What a request would hold if any of it had got out. Each as bytes, base64 and percent-encoded text. */
function needles() {
  const out = [];
  const add = (what, b) => {
    const buf = Buffer.from(b);
    out.push([what, buf], [`${what}, base64`, Buffer.from(buf.toString('base64').slice(2, 30))], [`${what}, hex`, Buffer.from(buf.toString('hex').slice(0, 40))]);
  };
  out.push(['the hash', Buffer.from(HASH)], ['the hash, in capitals', Buffer.from(HASH.toUpperCase())], ['the start of the hash', Buffer.from(HASH.slice(0, 12))], ['the end of the hash', Buffer.from(HASH.slice(-12))]);
  out.push(['the hash, base64', Buffer.from(Buffer.from(HASH, 'hex').toString('base64').slice(0, 20))], ['the hash, bytes', Buffer.from(HASH, 'hex').subarray(0, 12)]);
  for (const n of [NAME, 'Quarry Lane', 'Quarry%20Lane', 'Quarry+Lane', 'unreleased']) out.push([`the file's name (${n})`, Buffer.from(n)]);
  for (const at of [5000, 444444, 3000000, 6000000]) add(`the file's bytes at ${at}`, wav.subarray(at, at + 24));
  // the samples as the page has them: 32-bit floats
  const f = new Float32Array(8);
  for (let i = 0; i < 8; i++) f[i] = wav.readInt16LE(44 + (300000 + i) * 4) / 32768;
  add('decoded samples', f.buffer);
  return out;
}
function leaks(from = 0) {
  const ns = needles();
  const found = [];
  for (const r of sent.slice(from)) for (const [what, n] of ns) for (const [where, b] of [['url', Buffer.from(r.url)], ['headers', Buffer.from(r.headers)], ['body', r.body]]) if (b.includes(n)) found.push(`${what} in the ${where} of ${r.method} ${r.url.slice(0, 80)}`);
  return found;
}

// ---- the page's output, recorded in the page (a ScriptProcessor: a worklet of the test's own would need another CSP) -----------------
const RECORD = `(() => {
  const c = __app.ctx, n = c.createScriptProcessor(16384, 2, 1);
  window.__rec = { sr: c.sampleRate, parts: [] };
  n.onaudioprocess = (e) => { __rec.parts.push(e.inputBuffer.getChannelData(0).slice()); };
  __app.master.connect(n); n.connect(c.destination);
  return true;
})()`;
/** Onsets in what was recorded, in seconds: the 6 kHz clicks (a band filter), and the kick (what is low, from quiet). */
const ONSETS = `(() => {
  const { sr, parts } = __rec;
  const n = parts.reduce((a, p) => a + p.length, 0), x = new Float32Array(n);
  let at = 0; for (const p of parts) { x.set(p, at); at += p.length; }
  const clicks = [], kicks = [];
  // a second difference: what is at 7 kHz (6 kHz played at 1.2) stands, a kick is 40 dB down
  // (a click is a burst of 1 ms; one or two samples of it alone are the edge of a block the busy machine lost: a pop, counted apart)
  let quiet = 0, pops = 0; const jump = (i) => i < n && Math.abs(x[i] - 2 * x[i - 1] + x[i - 2]) > 0.12;
  for (let i = 2; i < n; i++) {
    if (!jump(i)) { quiet++; continue; }
    let many = 0; for (let k = 0; k < 40; k++) if (jump(i + k)) many++;
    if (many < 8) { if (quiet > 100) pops++; quiet++; continue; } // (nor is the last of a click a pop)
    if (quiet > sr * 0.05) clicks.push(i / sr);
    quiet = 0;
  }
  // the kick: 5 ms peaks of a 200 Hz low pass
  const w = Math.round(sr / 1000); let lp = 0, lp2 = 0, still = 0; const k = 1 - Math.exp(-2 * Math.PI * 300 / sr);
  let peak = 0; const env = [];
  for (let i = 0; i < n; i++) { lp += k * (x[i] - lp); lp2 += k * (lp - lp2); peak = Math.max(peak, Math.abs(lp2)); if (i % w === w - 1) { env.push(peak); peak = 0; } }
  const top = Math.max(...env);
  for (let i = 0; i < env.length; i++) { if (env[i] > top * 0.15) { if (still > 60) kicks.push((i * w) / sr); still = 0; } else still++; }
  return { sr, seconds: n / sr, pops, clicks, kicks, top };
})()`;

async function choose(page, sel, file) {
  await page.cdp('Page.setInterceptFileChooserDialog', { enabled: true });
  const opened = new Promise((res, rej) => { const t = setTimeout(() => rej(new Error('no file picker opened')), 8000); const off = page.listen((d) => { if (d.method === 'Page.fileChooserOpened') { clearTimeout(t); off(); res(d.params.backendNodeId); } }); });
  await page.click(sel);
  await page.cdp('DOM.setFileInputFiles', { files: [file], backendNodeId: await opened });
}
const setText = (page, text) => page.eval(`(__app.setProgram(${JSON.stringify(text)}, {}), __app.runCheckNow().ok)`);
const up = (page) => page.waitFor('window.__app && __app.wasmOk === true', 60000);
const bar = (page) => page.eval('(__app.driver.last && __app.driver.last.status && __app.driver.last.status.bar) ?? -1');
const banner = (page) => page.eval("document.getElementById('banner').hidden ? '' : document.getElementById('banner').textContent");
const shot = async (page, name) => { if (shots) await page.shot(path.join(shots, `${name}.png`)); };
const median = (a) => [...a].sort((x, y) => x - y)[a.length >> 1];

async function main() {
  const page = await launch({ width: 1280, height: 800 });
  try {
    await page.goto(`${base}/`);
    await up(page);
    await setText(page, PLAIN);
    await sleep(2500); // the tab reports a program that is not private: the channel the rest is watched on is open
    const before = sent.length;
    check('the watch works: the tab\'s report of a public program is seen on the wire', sent.some((r) => r.method === 'POST' && r.body.includes('Nothing to hide')), sent.filter((r) => r.method === 'POST').map((r) => r.url).join(' '));

    // ---- add a file ----
    await page.click('#btn-audio');
    await page.waitFor("!!document.getElementById('la-choose')");
    await shot(page, 'desktop-1-panel');
    await choose(page, '#la-choose', wavPath);
    await page.waitFor("!!document.querySelector('.la-file')", 20000);
    const card = await page.eval("document.querySelector('.la-file').textContent");
    check('the file is listed with its name and its length', card.includes(NAME) && card.includes('0:40'), card);
    check('and the line to insert has its hash (as sha256sum says)', card.includes(`audio "sha256:${HASH}"`), card);
    await shot(page, 'desktop-2-added');
    // the row's own button puts the line in, and the program checks
    await page.eval("(() => { const i = document.querySelector('.la-bpm'); i.value = '100'; i.dispatchEvent(new Event('input')); })()");
    await page.click('.la-insert');
    const text = await page.eval('__app.editor.text');
    check('Insert writes the let line with the tempo, and use restricted', text.includes(`let mytape = audio "sha256:${HASH}" bpm 100`) && text.includes('use restricted'), text);
    check('and the program checks', await page.eval('__app.runCheckNow().ok'), await page.eval('JSON.stringify(__app.report.diagnostics)'));
    check('the file\'s name is not in the program', !text.includes('Quarry'));

    // ---- play it ----
    await setText(page, program(HASH));
    check('a program that names it checks with nothing the browser does not play', await page.eval("__app.report.diagnostics.every((d) => !/does not play/.test(d.message))"), await page.eval('JSON.stringify(__app.report.diagnostics)'));
    await page.eval('__app.ensureAudio() && true');
    await page.waitFor('__app.ctx && __app.ctx.state === "running"');
    await page.eval(RECORD);
    await page.click('#btn-play');
    await page.waitFor('__app.driver.src', 60000);
    check('no strip asks for a file', (await banner(page)) === '', await banner(page));
    await page.waitFor("__app.driver.last && __app.driver.last.status && __app.driver.last.status.section === 'three'", 25000);
    await shot(page, 'desktop-3-playing');
    const mem = await page.eval('({ ...__app.engine.audioHeld(), heap: performance.memory ? performance.memory.usedJSHeapSize : 0 })');
    await page.waitFor('!(__app.driver.last.marks.running) || __app.driver.last.marks.ended', 20000).catch(() => {});
    await sleep(1200);
    const o = await page.eval(ONSETS);
    console.log(`  recorded ${o.seconds.toFixed(1)} s at ${o.sr} Hz; ${o.kicks.length} kicks, ${o.clicks.length} clicks; ${o.pops} pops`);
    // (a net goes round until the page has heard that the program ended: a kick or two more is what every program does)
    check('the kick plays all 8 bars', o.kicks.length >= 32 && o.kicks.length <= 35, `${o.kicks.length}: ${o.kicks.map((x) => x.toFixed(2)).join(' ')}`);
    // each click against the kick half a beat before it (a busy machine drops a block of the recording now and then: it takes the
    // same from both, and what comes after is measured afresh)
    const beat = 60 / BPM;
    const rows = o.clicks.map((c) => {
      const i = o.kicks.findLastIndex((k) => k <= c);
      return { bar: Math.floor(i / 4), ms: i < 0 ? NaN : (c - o.kicks[i] - beat / 2) * 1000 };
    });
    const per = (n) => rows.filter((r) => r.bar === n);
    console.log(`  clicks by bar (offset from half a beat after the kick, ms): ${[0, 1, 2, 3, 4, 5, 6, 7].map((n) => `${n}: ${per(n).map((r) => r.ms.toFixed(1)).join(' ') || '-'}`).join(' | ')}`);
    for (const n of [0, 1, 4, 5, 6, 7]) check(`bar ${n + 1}: the recording's four clicks, each on its half beat within 8 ms`, per(n).length === 4 && per(n).every((r) => Math.abs(r.ms) < 8), JSON.stringify(per(n)));
    for (const n of [2, 3]) check(`bar ${n + 1}: the recording rests`, per(n).length === 0, JSON.stringify(per(n)));
    check('it stops with the program', rows.every((r) => r.bar < 8), JSON.stringify(rows.filter((r) => r.bar >= 8)));
    // (one click may have a lost block of 2.9 ms before it on a busy machine; the middle one may not)
    const all = rows.map((r) => r.ms);
    check('and the middle one of them all within 4 ms', Math.abs(median(all)) < 4, `${median(all)}`);
    console.log(`  MEASURED OFFSET: median ${median(all).toFixed(2)} ms, spread ${(Math.max(...all) - Math.min(...all)).toFixed(2)} ms (the kick's own attack is in it)`);
    console.log(`  MEMORY: ${(mem.samples / 1048576).toFixed(1)} MB of samples for ${SECONDS} s; the engine's module ${(mem.engine / 1048576).toFixed(0)} MB; the page's heap ${(mem.heap / 1048576).toFixed(0)} MB`);

    // ---- where a net and the recording take turns: the net joins it on its line, leaves it alone on one, and comes in where nothing plays
    await page.eval('__app.stop()');
    await sleep(800);
    await setText(page, turns(HASH));
    await page.eval('__rec.parts = []; true');
    await page.click('#btn-play');
    await page.waitFor("__app.driver.last && __app.driver.last.status && __app.driver.last.status.section === 'four'", 25000);
    await page.waitFor('!(__app.driver.last.marks.running) || __app.driver.last.marks.ended', 20000).catch(() => {});
    await sleep(1200);
    const t = await page.eval(ONSETS);
    // (counted from the first click, half a beat in)
    const from = t.clicks[0] - beat / 2;
    const near = (want, got) => want.map((w) => got.reduce((b, x) => (Math.abs(x - from - w * beat) < Math.abs(b) ? x - from - w * beat : b), Infinity) * 1000);
    const range = (a, b, step = 1) => Array.from({ length: (b - a) / step }, (_, i) => a + i * step);
    const wantKicks = [...range(8, 16), ...range(24, 32)], wantClicks = range(0, 20).map((k) => k + 0.5);
    const kickMs = near(wantKicks, t.kicks), clickMs = near(wantClicks, t.clicks);
    const extra = t.kicks.map((x) => (x - from) / beat).filter((b) => b < 31.5 && !wantKicks.some((w) => Math.abs(w - b) < 0.1));
    const worst = (a) => a.reduce((b, x) => (Math.abs(x) > Math.abs(b) ? x : b), 0);
    console.log(`  taking turns: the kicks within ${worst(kickMs).toFixed(1)} ms, the clicks within ${worst(clickMs).toFixed(1)} ms; ${t.pops} pops`);
    check('a net that joins the recording, and one that comes in where nothing plays, are on the line (8 ms)', kickMs.every((x) => Math.abs(x) < 8), kickMs.map((x) => x.toFixed(1)).join(' '));
    check('and none is heard where it is not written', extra.length === 0, extra.map((x) => x.toFixed(2)).join(' '));
    check('the recording keeps its beat through all of it', clickMs.every((x) => Math.abs(x) < 8) && t.clicks.length === wantClicks.length, `${t.clicks.length} clicks: ${clickMs.map((x) => x.toFixed(1)).join(' ')}`);
    await setText(page, program(HASH));

    // ---- what else a person does with it on: a mark, the panels, feedback, a half-typed line ----
    await page.eval('__app.stop()');
    await page.click('#btn-share');
    await sleep(300);
    check('share still refuses it', await page.eval("/private/.test(document.getElementById('toasts').textContent)"), await page.eval("document.getElementById('toasts').textContent"));
    for (const b of ['btn-marks', 'btn-feedback', 'btn-export']) { await page.click(`#${b}`); await sleep(400); }
    await page.eval('__app.closePanel()');
    await page.click('#btn-play');
    await page.waitFor('__app.driver.src && __app.driver.last && __app.driver.last.marks', 20000);
    await sleep(1000);
    await page.eval('__app.markNow()');
    await setText(page, `${program(HASH)}deck A: kcik x x\n`);
    await sleep(1500);
    await page.eval('__app.stop()');

    // ---- the next visit ----
    await setText(page, PLAIN);
    await page.goto(`${base}/?again=1`);
    await up(page);
    await setText(page, program(HASH));
    await page.click('#btn-play');
    await page.waitFor('__app.driver.src', 60000);
    check('after a reload the file is found by its hash: nothing is asked', (await banner(page)) === '', await banner(page));
    await page.waitFor("__app.engine.decks() && __app.engine.decks().A && __app.engine.decks().A.playing", 15000).catch(() => {});
    check('and it plays', await page.eval('!!(__app.engine.decks().A.playing && __app.engine.decks().B.playing)'), await page.eval('JSON.stringify(__app.engine.decks())'));
    await page.eval('__app.stop()');

    // ---- stopped and played again at once: the last report of the run before is not taken for the new one's ----
    let quiet = 0;
    for (let k = 0; k < 8; k++) {
      await page.click('#btn-play');
      await page.waitFor('__app.engine.decks().A.playing && __app.engine.decks().B.playing', 3000).catch(() => { quiet++; });
      await page.eval('__app.stop()');
    }
    check('stopped and played again at once, eight times: both decks play every time', quiet === 0, `${quiet} of 8 did not`);

    // ---- a start without the file, for whatever reason: the page looks again by itself ----
    await page.eval("(() => { const la = __app.localAudio, f = la.prepare; __app.engine.audioDrop(la.list()[0].hash); la.prepare = async () => { la.prepare = f; return { missing: [], errors: [], files: [] }; }; })()");
    await page.click('#btn-play');
    await page.waitFor('__app.engine.decks().A.playing && __app.engine.decks().B.playing', 8000).catch(() => {});
    check('a deck that started without its file gets it, and comes in', await page.eval('!!(__app.engine.decks().A.playing && __app.engine.audioHeld().ids.length === 1)'), await page.eval('JSON.stringify([__app.engine.decks(), __app.engine.audioHeld()])'));
    check('and nobody is asked for a file that is here', (await banner(page)) === '', await banner(page));
    await page.eval('__app.stop()');

    // ---- the browser cleared it ----
    await page.goto('about:blank'); // (an open page holds its database)
    await page.cdp('Storage.clearDataForOrigin', { origin: base, storageTypes: 'indexeddb' });
    await page.goto(`${base}/?cleared=1`);
    await up(page);
    await setText(page, program(HASH));
    await page.click('#btn-play');
    await page.waitFor('__app.driver.src', 60000);
    await page.waitFor("!document.getElementById('banner').hidden", 5000).catch(() => {});
    const asks = await banner(page);
    check('a missing file is named plainly', asks.includes('needs an audio file that is not in this browser: tape (sha256 ') && asks.includes('plays without it'), asks);
    await page.waitFor('__app.engine.decks() && __app.engine.decks().B.playing', 15000);
    check('and the rest plays, bar after bar', (await page.waitFor('__app.driver.last.status.bar >= 1', 15000)) === true && !(await page.eval('__app.engine.decks().A.playing')));
    await shot(page, 'desktop-4-missing');
    await choose(page, '#banner button', otherPath);
    await page.waitFor("/another file/.test(document.getElementById('toasts').textContent)", 15000);
    check('another file in its place is said to be another file', true);
    await choose(page, '#banner button', wavPath);
    await page.waitFor("document.getElementById('banner').hidden", 15000);
    check('the right one is taken, and the strip goes', true);
    await page.waitFor('__app.engine.decks().A.playing', 15000).catch(() => {});
    check('and it comes in while the program plays', (await bar(page)) >= 1 && await page.eval('__app.engine.decks().A.playing'));
    await page.eval('__app.stop()');

    // ---- a drop, a limit, a remove ----
    await page.eval("__app.localAudio.remove(__app.localAudio.list().find((f) => f.name.startsWith('Another')).hash)", true);
    const data = { items: [], files: [otherPath], dragOperationsMask: 1 };
    for (const type of ['dragEnter', 'dragOver', 'drop']) await page.cdp('Input.dispatchDragEvent', { type, x: 400, y: 400, data });
    await page.waitFor("__app.localAudio.list().some((f) => f.name.startsWith('Another'))", 15000).catch(() => {});
    check('a file dropped on the page is added, and the panel opens', await page.eval("__app.localAudio.list().some((f) => f.name.startsWith('Another')) && __app.panels.current === 'audio'"));
    await page.eval('__app.localAudio.limits = { decoded: 1024 * 1024, file: 1e9 }');
    await choose(page, '#la-choose', wavPath);
    await page.waitFor("!!document.querySelector('.la-status .err')", 15000);
    const refused = await page.eval("document.querySelector('.la-status .err').textContent");
    check('a file too long for the limit is refused in words', /0:40 long and needs \d+ MB.*Cut it/.test(refused), refused);
    await shot(page, 'desktop-5-too-long');
    const n = await page.eval('__app.localAudio.list().length');
    await page.click('.la-remove');
    await page.waitFor(`__app.localAudio.list().length === ${n - 1}`);
    check('Remove takes it out of the browser\'s storage', (await page.eval('__app.localAudio.store.list().then((l) => l.length)', true)) === n - 1);

    // ---- nothing left the browser ----
    await sleep(1500);
    const mine = sent.slice(before);
    const posts = mine.filter((r) => r.method !== 'GET');
    const l = leaks();
    check(`no request carries the audio, its samples, its name or its hash (${sent.length} requests read)`, l.length === 0, l.slice(0, 6).join('\n         '));
    const biggest = Math.max(0, ...posts.map((r) => r.body.length));
    const total = posts.reduce((a, r) => a + r.body.length, 0);
    check(`and none is large enough to: the biggest body is ${biggest} bytes, all of them ${total} (the file is ${wav.length})`, biggest < 65536);
    const reports = mine.filter((r) => r.method === 'POST' && /"withheld":true/.test(r.body.toString('latin1')));
    check(`the tab went on reporting, with the program withheld (${reports.length} reports)`, reports.length > 0, posts.map((r) => `${r.method} ${r.url}`).join(' '));
    check('and none of those holds a line of it', reports.every((r) => !r.body.includes('let tape') && !r.body.includes('kcik')));
    console.log(`  requests after the file was added, by kind: ${[...mine.reduce((m, r) => { const k = `${r.method} ${r.url.replace(/\?.*/, '').replace(/\/api\/session\/[^/]+/, '/api/session/*')}`; return m.set(k, (m.get(k) || 0) + 1); }, new Map())].filter(([k]) => k.includes('/api/') || !k.startsWith('GET')).map(([k, c]) => `${k} x${c}`).join(', ')}`);
    const bad = page.errors().filter((e) => !/favicon|404|401|501/i.test(e.text));
    check('no console error, and the CSP refused nothing', bad.length === 0, bad.map((e) => e.text).join(' | ').slice(0, 600));
  } finally { await page.close(); }
}

/** The panel at a phone's, a tablet's and a desktop's width: everything in reach, nothing cut. */
async function sizes() {
  for (const [name, width, height] of [['phone', 390, 844], ['small-phone', 360, 740], ['tablet', 820, 1180], ['wide', 1440, 900]]) {
    const page = await launch({ width, height });
    try {
      const touch = width < 1000;
      if (touch) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      await page.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: touch });
      await page.goto(`${base}/`);
      await up(page);
      if (touch) check(`${name}: the limit is a phone's`, await page.eval('__app.localAudio.limits.decoded === 96 * 1024 * 1024'), await page.eval('JSON.stringify(__app.localAudio.limits)'));
      await setText(page, program(HASH));
      await page.click('#btn-audio');
      await page.waitFor("!!document.getElementById('la-choose')");
      await choose(page, '#la-choose', wavPath);
      await page.waitFor("!!document.querySelector('.la-file')", 20000);
      const cut = await page.eval(`(() => {
        const d = document.getElementById('drawer-body'), r = d.getBoundingClientRect(), out = [];
        if (document.documentElement.scrollWidth > innerWidth) out.push('the page scrolls sideways');
        if (d.scrollWidth > d.clientWidth + 1) out.push('the panel scrolls sideways');
        for (const e of d.querySelectorAll('button, input, code, p')) { const b = e.getBoundingClientRect(); if (b.width && (b.left < r.left - 1 || b.right > r.right + 1)) out.push(e.className || e.textContent.slice(0, 20)); }
        return out;
      })()`);
      check(`${name} (${width}): nothing is cut or wider than the panel`, cut.length === 0, cut.join(', '));
      if (touch) {
        const small = await page.eval("[...document.querySelectorAll('#drawer-body button')].filter((b) => b.getBoundingClientRect().height < 32).map((b) => b.textContent + ' ' + Math.round(b.getBoundingClientRect().height))");
        check(`${name}: the buttons are tall enough for a finger`, small.length === 0, small.join(', '));
      }
      await shot(page, `${name}-panel`);
      await page.eval('__app.closePanel()');
      await page.click('#btn-play');
      await page.waitFor('__app.engine && __app.engine.decks() && __app.engine.decks().A && __app.engine.decks().A.playing', 60000);
      check(`${name}: it plays`, true);
      await page.eval("__app.stop(); __app.localAudio.remove(__app.localAudio.list()[0].hash)", true);
      await page.click('#btn-play');
      await page.waitFor("!document.getElementById('banner').hidden", 15000);
      await sleep(400);
      await shot(page, `${name}-missing`);
      const over = await page.eval("(() => { const b = document.getElementById('banner'); return b.scrollWidth > b.clientWidth + 1 || document.documentElement.scrollWidth > innerWidth; })()");
      check(`${name}: the strip that asks for the file fits`, !over);
    } catch (e) { check(`${name}: ${e.message}`, false); } finally { await page.close(); }
  }
}

try {
  if (only !== 'sizes') await main();
  if (only !== 'main') await sizes();
} catch (e) { check(`the run: ${e.message}`, false, e.stack); }
stop();
console.log(failed ? `local-audio-browser: ${failed} FAILED` : 'local-audio-browser: all ok');
process.exit(failed ? 1 : 0);
