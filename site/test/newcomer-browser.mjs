#!/usr/bin/env node
// newcomer-browser.mjs: a brand-new visitor's first minute on `/`, on a desktop (1440 x 900) and a phone (412 x 915, touch),
// against mock-server.mjs (the real wasm when site/web/wasm is built). Each viewport is a fresh profile with no `codeSeen`
// (cdp.mjs launch({ newcomer: true })), so the page has never seen the visitor. In order:
//   - the hero shows "Trance 138, radio edit" and "Trance · 138 BPM", the editor is not shown, and the top bar has the examples
//     picker, generate, share and the menu, with no compose, mcp or export button in it (on a phone generate and share may be
//     the menu's first group: fit.js moves what does not fit);
//   - the time from navigation start to the hero's Play on screen, and to it playing at once when pressed (the language module
//     loaded: a press before that waits for it), printed;
//   - a press on the hero's Play sounds within 3 s: the time from the press (its pointerdown) to the first block of samples the
//     page's AnalyserNode reads above an RMS of 0.003 (the audio graph producing, as landing-shots.mjs measures it; the
//     AudioContext runs with --disable-audio-output), printed with the source that played;
//   - the hero's Play shows Stop and the transport's status says playing;
//   - Another one (stopped and silent first) plays a generated track within 3 s, timed the same way, and the hero's line changes
//     to the generated track's (`Trance · seed N · B BPM`);
//   - See the code shows the editor with Code | Blocks | Timeline; a reload opens on the code (codeSeen is remembered); hide code
//     brings the hero back;
//   - no console errors.
// One summary line at the end carries the measured times.
//
//   node site/test/newcomer-browser.mjs [--only desktop|phone] [--shots DIR]
//
// --shots DIR also saves the path's screens as <desktop|phone>-NN-<what>.png (01-landing, 02-playing, 03-menu-open,
// 04-generate, 05-code-view, 06-share, 07-transport-settings, 08-generated-playing), opening the menu, the generate and share
// drawers and the sound settings on the way. Exit code 1 if a check fails.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const ONLY = arg('only', '');
const SHOTS = arg('shots', null);
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
if (!fs.existsSync(CHROME)) { console.log(`SKIP newcomer-browser: no Chrome at ${CHROME}`); process.exit(0); }

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn(process.execPath, [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 80; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

let failed = 0;
const check = (what, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${what}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };
const times = {}; // kind -> { sound, shown, interactive, another, src, anotherSrc }

// From navigation start (performance.now() 0): when the hero's Play is on screen, and when a press on it plays at once (the
// module is loaded; before that the press waits for it, hero.onPlay). Installed before any page script, for every load.
const TTI = `(() => {
  if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
  const t = window.__tti = { shown: null, interactive: null };
  const poll = () => {
    const b = document.getElementById('hero-play');
    const hero = document.getElementById('hero');
    const shown = !!(b && hero && !hero.hidden && !b.disabled && b.getClientRects().length);
    if (shown && t.shown == null) t.shown = performance.now();
    const app = window.__app;
    if (shown && t.interactive == null && app && app.wasmOk === true && app.beatscript) t.interactive = performance.now();
    if (t.interactive == null && performance.now() < 60000) setTimeout(poll, 5);
  };
  poll();
})()`;

// Times a press on #id (from its pointerdown, in the capture phase: before the page's own handlers) to the first block of
// samples the page's analyser reads above an RMS of 0.003. Installed before the press; the page is silent then.
const LISTEN = (id) => `(() => {
  window.__ttfs = null;
  document.getElementById(${JSON.stringify(id)}).addEventListener('pointerdown', () => {
    const t0 = performance.now();
    const buf = new Float32Array(512);
    const tick = () => {
      const app = window.__app;
      const a = app.analyser;
      if (a) {
        a.getFloatTimeDomainData(buf);
        let s = 0;
        for (const v of buf) s += v * v;
        const rms = Math.sqrt(s / buf.length);
        if (rms > 0.003) {
          window.__ttfs = { ms: performance.now() - t0, rms, source: app.driver && app.driver.kind, generated: /^#! generator: seeded@/m.test(app.editor.text), ctx: app.ctx && app.ctx.state };
          return;
        }
      }
      if (performance.now() - t0 < 20000) setTimeout(tick, 5);
    };
    tick();
  }, { once: true, capture: true });
  return true;
})()`;

// Resolves true once the analyser has read nothing above an RMS of 0.0005 for `ms` (false after 8 s): a timed press starts silent.
const SILENT = (ms) => `new Promise((res) => {
  const a = window.__app.analyser;
  if (!a) return res(true);
  const buf = new Float32Array(512);
  const t0 = performance.now();
  let quiet = t0;
  const tick = () => {
    a.getFloatTimeDomainData(buf);
    let s = 0;
    for (const v of buf) s += v * v;
    if (Math.sqrt(s / buf.length) > 0.0005) quiet = performance.now();
    if (performance.now() - quiet >= ${ms}) return res(true);
    if (performance.now() - t0 > 8000) return res(false);
    setTimeout(tick, 10);
  };
  tick();
})`;

const text = (sel) => `((document.querySelector(${JSON.stringify(sel)}) || {}).textContent || '').trim()`;
// shown: takes up room on screen (an element in the closed menu, or under display:none, has no client rects)
const SHOWN = `(e) => !!e && !e.hidden && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden'`;

async function run(kind) {
  const phone = kind === 'phone';
  const W = phone ? 412 : 1440;
  const H = phone ? 915 : 900;
  const t = (times[kind] = {});
  const ignore = []; // console errors a --shots step is known to cause on the mock
  const page = await launch({ width: W, height: H, args: ['--disable-audio-output'], newcomer: true });
  if (phone) {
    await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: true });
    await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  }
  await page.cdp('Page.addScriptToEvaluateOnNewDocument', { source: TTI });
  // a press as the viewport's person makes it: a tap on the phone, a click on the desktop; a tool in the closed menu is
  // reached by opening the menu first
  const press = async (sel) => {
    if (await page.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); const m = document.getElementById('btn-menu'); return !!(e && m && e.closest('#tools-more') && m.getAttribute('aria-expanded') !== 'true' && !e.getClientRects().length); })()`)) {
      await press('#btn-menu');
      await sleep(120);
    }
    if (!phone) return page.click(sel);
    const r = await page.rect(sel);
    if (!r) throw new Error(`no element ${sel}`);
    const x = r.x + r.w / 2, y = r.y + r.h / 2;
    await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  };
  // waits for `expr`, saying on a timeout what it last saw (the value must be a primitive: returnByValue carries no objects)
  const until = async (expr, ms = 15000) => {
    const t0 = Date.now();
    let last = '';
    for (;;) {
      try { const v = await page.eval(expr); if (v) return v; last = JSON.stringify(v); } catch (e) { last = e.message; }
      if (Date.now() - t0 > ms) throw new Error(`timeout (${ms} ms) waiting for: ${expr.slice(0, 160)}; last: ${String(last).slice(0, 200)}`);
      await sleep(50);
    }
  };
  const soft = (expr, ms) => until(expr, ms).then(() => true, () => false);
  const open = async (url) => {
    try { await page.eval('window.__stale = true'); } catch { /* no page yet */ }
    await page.goto(url);
    await until('!window.__stale && !!(window.__app && window.__app.hero)', 30000);
  };
  const shot = async (n) => { if (SHOTS) await page.shot(path.join(SHOTS, `${kind}-${n}.png`)); };
  const status = () => page.eval(`(() => { const shown = ${SHOWN}; return [...document.querySelectorAll('#t-status .st-long, #t-status .st-short')].filter(shown).map((e) => e.textContent.trim()).join('|'); })()`);
  const where = () => page.eval(`JSON.stringify({ playing: window.__app.isPlaying(), pending: !!window.__app.pendingPlayer, source: window.__app.driver && window.__app.driver.kind, hero: document.getElementById('hero-play').className, label: document.getElementById('hero-play').getAttribute('aria-label'), status: document.getElementById('t-status').title, line: document.getElementById('hero-line').textContent, msg: document.getElementById('hero-msg').textContent })`);
  // a timed press on #id: from its pointerdown to the first sound the analyser reads, or null within 20 s
  const timed = async (id) => {
    await page.eval(LISTEN(id));
    await press(`#${id}`);
    await soft('!!window.__ttfs', 20000);
    return page.eval('window.__ttfs && JSON.stringify(window.__ttfs)').then((s) => (s ? JSON.parse(s) : null));
  };

  try {
    // ---- land ------------------------------------------------------------------------------------------------------------------
    await open(`${base}/`);
    check(`${kind}: a new visitor on / sees the hero, and the editor is not shown`, await page.eval(`(() => { const shown = ${SHOWN}; return document.documentElement.classList.contains('hero-on') && shown(document.getElementById('hero')) && !shown(document.getElementById('ed')); })()`));
    await soft(`${text('#hero-line')} === 'Trance · 138 BPM'`, 15000);
    check(`${kind}: the hero names the curated track`, (await page.eval(text('#hero-title'))) === 'Trance 138, radio edit', await page.eval(text('#hero-title')));
    check(`${kind}: and its genre line`, (await page.eval(text('#hero-line'))) === 'Trance · 138 BPM', await page.eval(text('#hero-line')));
    await until('window.__tti && window.__tti.interactive != null', 30000);
    const tti = JSON.parse(await page.eval('JSON.stringify(window.__tti)'));
    t.shown = Math.round(tti.shown);
    t.interactive = Math.round(tti.interactive);
    console.log(`${kind}: navigation start to the hero's Play on screen ${t.shown} ms; to a press playing at once (the module loaded) ${t.interactive} ms`);
    await sleep(500); // the bar is fitted on a frame (fit.js)
    const bar = JSON.parse(await page.eval(`(() => {
      const shown = ${SHOWN};
      const inBar = (id) => { const e = document.getElementById(id); return shown(e) && !e.closest('#tools-more'); };
      const moved = (id) => { const e = document.getElementById(id); return !!e && !!e.closest('#tools-moved'); };
      return JSON.stringify({ examples: inBar('examples'), generate: inBar('btn-generate'), share: inBar('btn-share'), menu: inBar('btn-menu'),
        generateMoved: moved('btn-generate'), shareMoved: moved('btn-share'),
        compose: !!document.getElementById('btn-compose'), mcp: inBar('btn-mcp'), export: inBar('btn-export'),
        mcpInMenu: !!document.querySelector('#tools-more #btn-mcp'), exportInMenu: !!document.querySelector('#tools-more #btn-export') });
    })()`));
    console.log(`${kind} top bar`, JSON.stringify(bar));
    if (phone) check(`${kind}: the top bar has the examples picker and the menu, with generate and share in the bar or the menu's first group`, bar.examples && bar.menu && (bar.generate || bar.generateMoved) && (bar.share || bar.shareMoved), JSON.stringify(bar));
    else check(`${kind}: the top bar shows the examples picker, generate, share and the menu`, bar.examples && bar.generate && bar.share && bar.menu, JSON.stringify(bar));
    check(`${kind}: no compose button anywhere, and mcp and export are in the menu, not the bar`, !bar.compose && !bar.mcp && !bar.export && bar.mcpInMenu && bar.exportInMenu, JSON.stringify(bar));
    await shot('01-landing');

    // ---- Play: the first sound -------------------------------------------------------------------------------------------------
    const s1 = await timed('hero-play');
    t.sound = s1 ? Math.round(s1.ms) : null;
    t.src = s1 ? s1.source : null;
    console.log(`${kind}: the hero's Play to the first sound ${s1 ? `${t.sound} ms (source ${s1.source}, rms ${s1.rms.toFixed(4)}, AudioContext ${s1.ctx})` : 'not heard within 20 s'}`);
    check(`${kind}: the hero's Play sounds within 3 s`, !!s1 && s1.ms < 3000, s1 ? `${t.sound} ms on ${s1.source}` : await where());
    await soft(`document.getElementById('hero-play').classList.contains('on') && document.getElementById('hero-play').getAttribute('aria-label') === 'Stop'`, 5000);
    check(`${kind}: the hero's Play shows Stop`, await page.eval(`document.getElementById('hero-play').classList.contains('on') && document.getElementById('hero-play').getAttribute('aria-label') === 'Stop' && document.getElementById('btn-play').classList.contains('on')`), await where());
    await soft(`(() => { const shown = ${SHOWN}; const s = [...document.querySelectorAll('#t-status .st-long, #t-status .st-short')].filter(shown); return s.length > 0 && s.every((e) => e.textContent.trim() === 'playing'); })()`, 5000);
    const st = await status();
    check(`${kind}: the transport says playing`, st.length > 0 && st.split('|').every((w) => w === 'playing'), `${JSON.stringify(st)} ${await where()}`);
    await sleep(2000);
    await shot('02-playing');
    if (SHOTS) {
      await press('#btn-menu');
      await sleep(250);
      check(`${kind}: (shots) the menu opens`, (await page.eval(`document.getElementById('btn-menu').getAttribute('aria-expanded')`)) === 'true');
      await shot('03-menu-open');
      await press('#btn-menu');
      await sleep(200);
      await press('#btn-sound');
      await sleep(300);
      check(`${kind}: (shots) the gear opens the sound settings`, await page.eval(`!document.getElementById('t-set').hidden`));
      await shot('07-transport-settings');
      await press('#btn-sound');
      await sleep(200);
    }

    // ---- Another one: a generated track, from silence --------------------------------------------------------------------------
    await press('#hero-play'); // stop
    await soft('!window.__app.isPlaying() && !window.__app.pendingPlayer', 5000);
    const quiet = await page.eval(SILENT(300), true);
    if (!quiet) console.log(`${kind}: note: the analyser was not silent within 8 s of the stop`);
    const before = await page.eval(text('#hero-line'));
    const s2 = await timed('hero-another');
    t.another = s2 ? Math.round(s2.ms) : null;
    t.anotherSrc = s2 ? s2.source : null;
    console.log(`${kind}: Another one to the first sound ${s2 ? `${t.another} ms (source ${s2.source}, the generated program in the editor: ${s2.generated})` : 'not heard within 20 s'}`);
    check(`${kind}: Another one plays a generated track within 3 s`, !!s2 && s2.ms < 3000 && s2.generated, s2 ? `${t.another} ms on ${s2.source}, generated ${s2.generated}` : await where());
    await soft(`/^Trance · seed \\d+ · \\d+ BPM$/.test(${text('#hero-line')})`, 5000);
    const after = await page.eval(text('#hero-line'));
    check(`${kind}: the hero's line changes to the generated track's`, after !== before && /^Trance · seed \d+ · \d+ BPM$/.test(after), `${JSON.stringify(before)} -> ${JSON.stringify(after)}`);
    await sleep(1500);
    await shot('08-generated-playing');
    if (SHOTS) {
      await press('#btn-generate');
      await soft(`!document.getElementById('drawer').hidden && !!document.getElementById('gen-go')`, 5000);
      check(`${kind}: (shots) generate opens its drawer`, await page.eval(`!document.getElementById('drawer').hidden && !!document.getElementById('gen-go')`));
      await sleep(300);
      await shot('04-generate');
      await press('#drawer-close');
      await sleep(200);
    }
    await press('#hero-play'); // stop
    await soft('!window.__app.isPlaying() && !window.__app.pendingPlayer', 5000);

    // ---- See the code ----------------------------------------------------------------------------------------------------------
    await press('#hero-code');
    await soft(`!document.documentElement.classList.contains('hero-on')`, 5000);
    await sleep(400);
    const code = JSON.parse(await page.eval(`(() => { const shown = ${SHOWN}; const b = (id) => shown(document.getElementById(id)); return JSON.stringify({ ed: b('ed'), hero: b('hero'), code: b('view-code'), blocks: b('view-blocks'), timeline: b('view-timeline'), tabs: [...document.querySelectorAll('#view-seg button')].filter(shown).map((e) => e.textContent.trim()).join(' | '), hide: b('btn-hide-code'), seen: localStorage.getItem('beatscript.codeSeen') }); })()`));
    console.log(`${kind} code view`, JSON.stringify(code));
    check(`${kind}: See the code shows the editor with Code | Blocks | Timeline`, code.ed && !code.hero && code.tabs === 'Code | Blocks | Timeline', JSON.stringify(code));
    await shot('05-code-view');
    {
      // share, on every run: the curated track is too long for a QR code, so the drawer says so (and nothing else: a null child
      // once printed "null" under that note)
      await press('#btn-share');
      await soft(`!!document.querySelector('.pop[aria-label="Share this track"] .qrbox img, .pop[aria-label="Share this track"] .qrbox .note:not(:empty)')`, 8000);
      check(`${kind}: share opens with Copy link and the QR code or its note`, await page.eval(`(() => { const p = document.querySelector('.pop[aria-label="Share this track"]'); return !!p && [...p.querySelectorAll('button')].some((b) => b.textContent.trim() === 'Copy link'); })()`));
      const qrText = await page.eval(`(() => { const q = document.querySelector('.pop[aria-label="Share this track"] .qrbox'); return q ? q.textContent : ''; })()`);
      check(`${kind}: the share drawer's QR box has no stray text`, !/\bnull\b|\bundefined\b/.test(qrText), qrText);
      await sleep(500);
      await shot('06-share');
      await page.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); true`);
      await sleep(200);
      ignore.push(/\/api\/lineage\//); // the share panel's family tree asks the server for it: the mock has no such route
    }

    // ---- a reload opens on the code; hide code brings the hero back ------------------------------------------------------------
    check(`${kind}: the choice is stored (codeSeen)`, code.seen === '1', String(code.seen));
    await open(`${base}/`);
    await sleep(300);
    check(`${kind}: after a reload the editor shows directly (codeSeen remembered)`, await page.eval(`(() => { const shown = ${SHOWN}; return !document.documentElement.classList.contains('hero-on') && shown(document.getElementById('ed')) && !shown(document.getElementById('hero')); })()`));
    await until(`(${SHOWN})(document.getElementById('btn-hide-code'))`, 5000).catch(() => {});
    await press('#btn-hide-code');
    await soft(`document.documentElement.classList.contains('hero-on')`, 5000);
    check(`${kind}: hide code brings the hero back`, await page.eval(`(() => { const shown = ${SHOWN}; return shown(document.getElementById('hero')) && shown(document.getElementById('hero-play')) && !shown(document.getElementById('ed')) && localStorage.getItem('beatscript.codeSeen') === null; })()`));

    const bad = page.errors().filter((e) => !/favicon/i.test(e.text) && !ignore.some((re) => re.test(e.text)));
    check(`${kind}: no console errors`, !bad.length, bad.map((e) => e.text).join(' | ').slice(0, 400));
  } catch (e) {
    let at = '';
    try { at = await page.eval('JSON.stringify({ href: location.href, app: typeof window.__app, hero: !!(window.__app && window.__app.hero) })'); } catch { /* gone */ }
    check(`${kind}: ran to the end`, false, `${e.message} ${at} ${page.errors().map((x) => x.text).join(' | ').slice(0, 600)}`);
  } finally {
    await page.close();
  }
}

for (const k of ['desktop', 'phone']) if (!ONLY || ONLY === k) await run(k);
try { server.kill('SIGKILL'); } catch { /* gone */ }
const ms = (v) => (v == null ? 'n/a' : `${v} ms`);
const line = Object.entries(times).map(([k, v]) => `${k}: click->sound ${ms(v.sound)}${v.src ? ` (${v.src})` : ''}, nav->interactive ${ms(v.interactive)} (Play on screen ${ms(v.shown)}), another->sound ${ms(v.another)}${v.anotherSrc ? ` (${v.anotherSrc})` : ''}`).join('; ');
console.log(`newcomer-browser: ${failed ? `${failed} FAILED` : 'all ok'}; ${line}${SHOTS ? `; shots in ${SHOTS}` : ''}`);
process.exit(failed ? 1 : 0);
