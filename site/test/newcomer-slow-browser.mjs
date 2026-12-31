#!/usr/bin/env node
// newcomer-slow-browser.mjs: the landing's presses while the server is still starting a render. mock-server.mjs streams at
// once, which hides what a press does before the stream's first byte; here it holds every GET /api/render/<cid> for
// --delay ms (1500 by default, standing in for the real server's time to the first byte; mock-server.mjs --render-delay).
// A new visitor's profile (cdp.mjs launch({ newcomer: true })) at 1440 x 900, against the mock (the real wasm when
// site/web/wasm is built):
//   1. the hero's Play: within 200 ms of the press the hero shows Stop and the status says loading (before any sound);
//   2. pressed again while it waits: stopped at once, no error toast, and no sound after;
//   3. Play again: it plays;
//   4. Play, then Another one 300 ms later: the generated track ends up playing (the newest press wins), no error toast;
//   5. the genre picker by keyboard: focused, three Down presses in quick succession make one generation, and the focus stays
//      on the picker (also while that track is on its way). A closed <select> fires change on every arrow key on Windows and
//      Linux; where this Chrome's Down does not change it (macOS opens the list), the same events are sent from the page;
//   6. the skip link says and goes to the player while the hero is on (the editor otherwise), and See the code with Blocks as
//      the saved view puts the focus on the Blocks tab;
//   7. a shared link, Play pressed before the module or the link's program is here: the link's program plays, not the starter;
//      pressed twice, nothing plays.
//
//   node site/test/newcomer-slow-browser.mjs [--delay 1500] [--shots DIR]
//
// Exit code 1 if a check fails or the page logs a console error.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const DELAY = Number(arg('delay', 1500));
const SHOTS = arg('shots', '');
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn(process.execPath, [path.join(here, 'mock-server.mjs'), '--port', String(port), '--render-delay', String(DELAY)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 80; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
const base = `http://127.0.0.1:${port}`;

let failed = 0;
const check = (what, ok, detail = '') => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`); if (!ok) failed++; };

// in the page: every toast that appears (its kind and text), and the analyser's loudness (is anything sounding)
const WATCH = `(() => {
  window.__toasts = [];
  new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList) window.__toasts.push({ kind: [...n.classList].filter((c) => c !== 'toast').join(' '), text: n.textContent }); })
    .observe(document.getElementById('toasts'), { childList: true });
  const buf = new Float32Array(512);
  window.__rms = () => { const a = window.__app.analyser; if (!a) return 0; a.getFloatTimeDomainData(buf); let s = 0; for (const v of buf) s += v * v; return Math.sqrt(s / buf.length); };
  // the loudest the analyser read since __loud.reset()
  window.__loud = { max: 0, reset() { this.max = 0; } };
  setInterval(() => { const r = window.__rms(); if (r > window.__loud.max) window.__loud.max = r; }, 20);
  return true;
})()`;

// from the next click on #id: how long until the hero shows Stop and the status says loading, and whether a sound came first
const ACK = (id) => `(() => {
  window.__ack = null;
  document.getElementById(${JSON.stringify(id)}).addEventListener('click', () => {
    const t0 = performance.now();
    const tick = () => {
      const hero = document.getElementById('hero-play');
      const words = [...document.querySelectorAll('#t-status .st-long, #t-status .st-short')].map((e) => e.textContent.trim());
      if (hero.getAttribute('aria-label') === 'Stop' && hero.classList.contains('on') && words.includes('loading') && document.getElementById('btn-play').classList.contains('on')) {
        window.__ack = { ms: performance.now() - t0, words: words.join('|'), loud: window.__rms() };
        return;
      }
      if (performance.now() - t0 < 5000) setTimeout(tick, 5);
    };
    tick();
  }, { once: true, capture: true });
  return true;
})()`;

const errorToasts = () => '(window.__toasts || []).filter((t) => /error|warn/.test(t.kind))';

const page = await launch({ width: 1440, height: 900, args: ['--disable-audio-output'], newcomer: true });
const until = async (expr, ms = 15000) => {
  const t0 = Date.now();
  let last = '';
  for (;;) {
    try { const v = await page.eval(expr); if (v) return v; last = JSON.stringify(v); } catch (e) { last = e.message; }
    if (Date.now() - t0 > ms) throw new Error(`timeout (${ms} ms) waiting for: ${expr}; last: ${String(last).slice(0, 200)}`);
    await sleep(50);
  }
};
const soft = (expr, ms) => until(expr, ms).then(() => true, () => false);
const state = () => page.eval(`JSON.stringify({ playing: window.__app.isPlaying(), starting: window.__app.isStarting(), pending: !!window.__app.pendingPlayer, hero: document.getElementById('hero-play').getAttribute('aria-label'), status: [...document.querySelectorAll('#t-status .st-long, #t-status .st-short')].map((e) => e.textContent.trim()).join('|'), title: document.getElementById('t-status').title, line: document.getElementById('hero-line').textContent, msg: document.getElementById('hero-msg').textContent, toasts: ${errorToasts()}.map((t) => t.text), focus: document.activeElement && (document.activeElement.id || document.activeElement.tagName) })`);
const shot = async (n) => { if (SHOTS) await page.shot(path.join(SHOTS, `slow-${n}.png`)); };
const stopped = 'window.__app && !window.__app.isPlaying() && !window.__app.isStarting()';
const playingNow = 'window.__app.isPlaying() && !!window.__app.player && window.__app.player.state === "playing"';

try {
  await page.goto(`${base}/`);
  await until('!!(window.__app && window.__app.hero) && document.documentElement.classList.contains("hero-on")', 30000);
  await until('window.__app.wasmOk === true && !!window.__app.report && window.__app.report.ok', 30000);
  check('a new visitor on / sees the hero over the curated track', (await page.eval('document.getElementById("hero-title").textContent')) === 'Trance 138, radio edit');
  await page.eval(WATCH);

  // ---- 1. the press is answered at once ------------------------------------------------------------------------------------
  await page.eval(ACK('hero-play'));
  await page.click('#hero-play');
  await soft('!!window.__ack', 3000);
  const ack = await page.eval('window.__ack && JSON.stringify(window.__ack)').then((s) => (s ? JSON.parse(s) : null));
  console.log(`the hero's Play to Stop and loading: ${ack ? `${ack.ms.toFixed(0)} ms (status ${ack.words}, rms ${ack.loud.toFixed(4)})` : 'not within 5 s'}`);
  check('1. within 200 ms of the press the hero shows Stop and the status says loading', !!ack && ack.ms <= 200, ack ? `${ack.ms.toFixed(0)} ms` : await state());
  check('1. before any sound (the render is still starting)', !!ack && ack.loud < 0.003, ack ? `rms ${ack.loud.toFixed(4)}` : '');
  await sleep(250);
  check('1. still loading a moment later (the server has not sent a byte)', await page.eval('window.__app.isStarting() && !window.__app.isPlaying()'), await state());
  await shot('1-loading');

  // ---- 2. pressed again while it waits: stopped, quietly -------------------------------------------------------------------
  await page.eval('window.__loud.reset(), true');
  await page.click('#hero-play');
  await soft(stopped, 300);
  const st2 = JSON.parse(await state());
  check('2. a second press while it loads stops it at once', !st2.playing && !st2.starting && st2.hero === 'Play' && st2.status.split('|').includes('stopped'), JSON.stringify(st2));
  await sleep(DELAY + 1500);
  const after2 = JSON.parse(await state());
  const loud2 = await page.eval('window.__loud.max');
  check('2. nothing plays after (no sound when the server would have answered)', !after2.playing && !after2.starting && loud2 < 0.003, `rms max ${loud2.toFixed(4)} ${JSON.stringify(after2)}`);
  check('2. and no error toast', !(await page.eval(`${errorToasts()}.length`)), JSON.stringify(after2.toasts));
  await shot('2-stopped');

  // ---- 3. Play: it plays ---------------------------------------------------------------------------------------------------
  await page.click('#hero-play');
  const played = await soft(playingNow, DELAY + 8000);
  check('3. Play again: it plays', played, await state());
  check('3. the hero shows Stop and the status says playing', await page.eval('document.getElementById("hero-play").getAttribute("aria-label") === "Stop" && [...document.querySelectorAll("#t-status .st-long, #t-status .st-short")].some((e) => e.textContent.trim() === "playing")'), await state());
  await page.click('#hero-play'); // stop
  await soft(stopped, 3000);

  // ---- 4. Play, then Another one 300 ms later: the newest press wins -------------------------------------------------------
  await page.eval('window.__toasts.length = 0, true');
  const curated = await page.eval('window.__app.report.cid');
  // what the status says on every frame from here (what a person sees: a word set and replaced in one task is never drawn)
  await page.eval(`(() => {
    window.__frames = [];
    const el = document.getElementById('st-long');
    const tick = () => { const w = el.textContent; if (window.__frames[window.__frames.length - 1] !== w) window.__frames.push(w); if (!window.__framesDone) requestAnimationFrame(tick); };
    window.__framesDone = false;
    requestAnimationFrame(tick);
    return true;
  })()`);
  await page.click('#hero-play');
  await sleep(300);
  check('4. (Play is still loading when Another one is pressed)', await page.eval('window.__app.isStarting() && !window.__app.isPlaying()'), await state());
  await page.click('#hero-another');
  const won = await soft(`${playingNow} && /^#! generator: seeded@/m.test(window.__app.editor.text) && window.__app.driver.evalCid === window.__app.report.cid`, 2 * DELAY + 10000);
  const st4 = JSON.parse(await state());
  const evalCid = await page.eval('window.__app.driver && window.__app.driver.evalCid');
  check('4. the generated track ends up playing', won && evalCid !== curated && /^Trance · seed \d+ · \d+ BPM$/.test(st4.line), JSON.stringify(st4));
  check('4. no error toast', !st4.toasts.length, JSON.stringify(st4.toasts));
  const frames = await page.eval('window.__framesDone = true, JSON.stringify(window.__frames)').then(JSON.parse);
  check('4. the status went from loading to playing, never stopped in between', frames.join('>') === 'stopped>loading>playing' || frames.join('>') === 'loading>playing', frames.join(' > '));
  check('4. the hero is not left busy', await page.eval('document.getElementById("hero-another").getAttribute("aria-disabled") !== "true" && !document.getElementById("hero-play").classList.contains("busy")'), await state());
  await shot('4-another');
  await page.click('#hero-play'); // stop
  await soft(stopped, 3000);

  // ---- 5. the genre picker by keyboard: one generation for a run of keys, and the focus stays -------------------------------
  await page.eval(`(() => {
    window.__gens = [];
    const app = window.__app;
    const set = app.setProgram.bind(app);
    app.setProgram = (text, o) => { window.__gens.push((/^#! genre:\\s*(\\S+)/m.exec(text) || [])[1] || ''); return set(text, o); };
    return true;
  })()`);
  await page.eval('document.getElementById("hero-genre").focus(), true');
  const g0 = await page.eval('document.getElementById("hero-genre").value');
  const down = async () => {
    await page.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'ArrowDown', code: 'ArrowDown', windowsVirtualKeyCode: 40 });
    await page.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowDown', code: 'ArrowDown', windowsVirtualKeyCode: 40 });
  };
  for (let i = 0; i < 3; i++) { await down(); await sleep(60); }
  let g1 = await page.eval('document.getElementById("hero-genre").value');
  let how = 'Chrome\'s own arrow keys';
  if (g1 === g0) {
    // this Chrome's Down opened the list instead (macOS): close it, and send what Windows and Linux do from the page
    await page.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.eval('document.getElementById("hero-genre").focus(), true');
    how = 'keydown and change events sent from the page (this Chrome\'s Down opens the list)';
    for (let i = 0; i < 3; i++) {
      await page.eval(`(() => {
        const s = document.getElementById('hero-genre');
        s.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', code: 'ArrowDown', bubbles: true }));
        s.selectedIndex = Math.min(s.options.length - 1, s.selectedIndex + 1);
        s.dispatchEvent(new Event('input', { bubbles: true }));
        s.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await sleep(60);
    }
    g1 = await page.eval('document.getElementById("hero-genre").value');
  }
  console.log(`the picker went ${g0} -> ${g1} by ${how}`);
  check('5. three Down presses moved the picker three genres', (await page.eval(`(() => { const s = document.getElementById('hero-genre'); return [...s.options].map((o) => o.value).indexOf(${JSON.stringify(g1)}) - [...s.options].map((o) => o.value).indexOf(${JSON.stringify(g0)}); })()`)) === 3, `${g0} -> ${g1}`);
  check('5. no generation while the keys run', (await page.eval('window.__gens.length')) === 0, await page.eval('JSON.stringify(window.__gens)'));
  await soft('window.__gens.length > 0', 3000);
  await sleep(150);
  check('5. once the keys stop, the focus is still on the picker while its track is on its way', (await page.eval('document.activeElement && document.activeElement.id')) === 'hero-genre', await state());
  await soft(playingNow, DELAY + 8000);
  await sleep(800);
  const gens = await page.eval('JSON.stringify(window.__gens)').then(JSON.parse);
  const st5 = JSON.parse(await state());
  check('5. one generation, in the genre picked last', gens.length === 1 && gens[0].toLowerCase() === g1, `${JSON.stringify(gens)} for ${g1}`);
  check('5. and it plays', await page.eval(playingNow), JSON.stringify(st5));
  check('5. the focus stays on the picker', st5.focus === 'hero-genre', JSON.stringify(st5));
  check('5. no error toast', !st5.toasts.length, JSON.stringify(st5.toasts));
  await shot('5-picker');
  await page.click('#hero-play'); // stop
  await soft(stopped, 3000);

  // ---- 6. the skip link and See the code put the focus on what shows ------------------------------------------------------
  const skip = () => page.eval(`JSON.stringify({ text: document.querySelector('a.skip').textContent, href: document.querySelector('a.skip').getAttribute('href') })`).then(JSON.parse);
  const sk1 = await skip();
  check('6. while the hero is on, the skip link goes to the player', sk1.text === 'Skip to the player' && sk1.href === '#hero-play', JSON.stringify(sk1));
  await page.eval('document.activeElement && document.activeElement.blur && document.activeElement.blur(), document.querySelector("a.skip").focus(), true');
  await page.key('Enter');
  await sleep(150);
  check('6. following it focuses the hero\'s Play, and the page stays on the player (no #fragment read as a link)', await page.eval('document.activeElement && document.activeElement.id === "hero-play" && location.hash === "" && document.documentElement.classList.contains("hero-on")'), await state());
  // Blocks as the saved view: See the code puts the focus on its tab, not nowhere
  await page.eval('localStorage.setItem("beatscript.editorView", "blocks"), true');
  await page.eval('window.__stale = true');
  await page.goto(`${base}/`);
  await until('!window.__stale && !!(window.__app && window.__app.hero && window.__app.blocks) && document.documentElement.classList.contains("hero-on")', 30000);
  await until('window.__app.wasmOk === true', 30000);
  await page.click('#hero-code');
  await soft('!document.documentElement.classList.contains("hero-on")', 3000);
  await sleep(300);
  check('6. See the code with Blocks as the saved view focuses the Blocks tab', (await page.eval('document.activeElement && document.activeElement.id')) === 'view-blocks', await state());
  const sk2 = await skip();
  check('6. in the code view the skip link goes to the editor', sk2.text === 'Skip to the editor' && sk2.href === '#ed', JSON.stringify(sk2));
  await page.eval('localStorage.removeItem("beatscript.editorView"), localStorage.removeItem("beatscript.codeSeen"), true');

  // ---- 7. a shared link, Play pressed before its program is here: it plays the link's program, never the starter ------------
  const linked = await page.eval("window.__app.examples.find((e) => e.name === 'arrange-in-eight-lines').cid");
  // the program's fetch is held for a second, so the presses land where a phone's do: before the module, and between it and the program
  const { identifier } = await page.cdp('Page.addScriptToEvaluateOnNewDocument', { source: "(() => { const f = window.fetch; window.fetch = async (...a) => { if (/api\\/programs\\//.test(String(a[0] && a[0].url || a[0]))) await new Promise((r) => setTimeout(r, 1000)); return f(...a); }; })()" });
  for (const [when, ready] of [['before the module is here', 'true'], ['with the module here and the program on its way', '!!window.__app.beatscript']]) {
    await page.eval('window.__stale = true');
    await page.goto('about:blank');
    page.goto(`${base}/#${linked}`);
    await until(`!window.__stale && !!window.__app && !!document.getElementById('btn-play') && document.getElementById('btn-play').getClientRects().length > 0 && ${ready}`, 30000);
    const early = await page.eval("window.__app.editor.text.includes('a first program')");
    await page.click('#btn-play');
    await sleep(100);
    const shows = await page.eval("document.getElementById('btn-play').getAttribute('aria-label')");
    const plays = await soft(`window.__app.isPlaying() && !!window.__app.driver && !!window.__app.driver.evalCid`, DELAY + 30000);
    const cid7 = await page.eval('window.__app.driver && window.__app.driver.evalCid');
    check(`7. Play on a shared link ${when} shows Stop at once and plays the link's program`, early && shows === 'Stop' && plays && cid7 === linked, `starter still there ${early}, button ${shows}, played ${cid7}, link ${linked}`);
    await page.eval('window.__app.stop(), true');
  }
  // pressed again while it is still on its way: the second press lets go, and the link's program does not start when it comes
  await page.eval('window.__stale = true');
  await page.goto('about:blank');
  page.goto(`${base}/#${linked}`);
  await until("!window.__stale && !!window.__app && !!document.getElementById('btn-play') && document.getElementById('btn-play').getClientRects().length > 0", 30000);
  await page.click('#btn-play');
  await sleep(100);
  const early2 = await page.eval("window.__app.editor.text.includes('a first program')");
  await page.click('#btn-play');
  const opened = await soft(`window.__app.report && window.__app.report.cid === '${linked}'`, DELAY + 30000);
  await sleep(1500);
  const after = JSON.parse(await state());
  check('7. a second press before it is here lets go: the link opens and stays silent', early2 && opened && !after.playing && !after.starting && after.hero !== 'Stop', `starter still there ${early2}, opened ${opened}, ${JSON.stringify(after)}`);

  await page.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier });

  const bad = page.errors().filter((e) => !/favicon/i.test(e.text));
  check('no console errors', !bad.length, bad.map((e) => e.text).join(' | ').slice(0, 400));
} catch (e) {
  check('ran to the end', false, `${e.message} ${page.errors().map((x) => x.text).join(' | ').slice(0, 600)}`);
} finally {
  await page.close();
}
try { server.kill('SIGKILL'); } catch { /* gone */ }
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
