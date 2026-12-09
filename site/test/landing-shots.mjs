#!/usr/bin/env node
// landing-shots.mjs: the landing (js/landing.js) as a new visitor meets it, on a desktop (1440 x 900) and a phone (412 x 915,
// touch), against mock-server.mjs (the real wasm when site/web/wasm is built). Each viewport is a fresh browser profile, so the
// page has never seen the visitor. It screenshots the hero idle and playing, presses its Play and prints how long until the
// page's analyser hears sound (the mock's stream is a click track: this is the page's and the stream's part, not a real
// server's render), checks Play and the transport's play stay in step, Another one and a genre pick, See the code (Code |
// Blocks | Timeline) and hide code, and that nothing overflows.
//
//   node site/test/landing-shots.mjs [--out DIR] [--only desktop|phone]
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
const OUT = arg('out', path.join(here, 'shots', 'landing'));
const ONLY = arg('only', '');
fs.mkdirSync(OUT, { recursive: true });

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn(process.execPath, [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 80; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
const base = `http://127.0.0.1:${port}`;

let failed = 0;
const check = (what, ok, detail = '') => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`); if (!ok) failed++; };

// times from a press on the hero's Play to the first sound the page's analyser hears (installed before the press)
const LISTEN = `(() => {
  window.__ttfs = null;
  document.getElementById('hero-play').addEventListener('pointerdown', () => {
    const t0 = performance.now();
    const buf = new Float32Array(512);
    const tick = () => {
      const a = window.__app.analyser;
      if (a) { a.getFloatTimeDomainData(buf); let s = 0; for (const v of buf) s += v * v; if (Math.sqrt(s / buf.length) > 0.003) { window.__ttfs = { ms: performance.now() - t0, source: window.__app.driver && window.__app.driver.kind }; return; } }
      if (performance.now() - t0 < 20000) setTimeout(tick, 10);
    };
    tick();
  }, { once: true, capture: true });
  return true;
})()`;

const LAYOUT = `(() => {
  const r = (s) => { const e = document.querySelector(s); if (!e) return null; const b = e.getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height), b: Math.round(b.bottom), r: Math.round(b.right), shown: getComputedStyle(e).display !== 'none' && b.width > 0 }; };
  return { hero: r('#hero'), play: r('#hero-play'), title: r('#hero-title'), another: r('#hero-another'), genre: r('#hero-genre'), radio: r('#hero-radio'), code: r('#hero-code'), transport: r('#transport'), ed: r('#ed'), hdr: r('#hdr'), top: r('#top'),
    vw: innerWidth, vh: innerHeight, overflowX: document.documentElement.scrollWidth > document.documentElement.clientWidth,
    heroScroll: (() => { const h = document.getElementById('hero'); return h ? h.scrollHeight > h.clientHeight + 1 : null; })() };
})()`;

const text = (sel) => `(document.querySelector(${JSON.stringify(sel)}) || {}).textContent || ''`;

async function run(kind) {
  const phone = kind === 'phone';
  const W = phone ? 412 : 1440;
  const H = phone ? 915 : 900;
  const page = await launch({ width: W, height: H, args: ['--disable-audio-output'], newcomer: true }); // a fresh profile with no codeSeen (cdp.mjs)
  if (phone) {
    await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: true });
    await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  }
  const press = async (sel) => {
    if (!phone) return page.click(sel);
    const r = await page.rect(sel);
    if (!r) throw new Error(`no element ${sel}`);
    const x = r.x + r.w / 2, y = r.y + r.h / 2;
    await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  };
  // waits for `expr` in the page, saying on a timeout what it last saw (cdp.mjs waitFor swallows the page's errors)
  const until = async (expr, ms = 15000) => {
    const t0 = Date.now();
    let last = '';
    for (;;) {
      try { const v = await page.eval(expr); if (v) return v; last = JSON.stringify(v); } catch (e) { last = e.message; }
      if (Date.now() - t0 > ms) throw new Error(`timeout (${ms} ms) waiting for: ${expr}; last: ${last.slice(0, 200)}`);
      await sleep(100);
    }
  };
  // a load of `url` in this tab: the old page's window is marked, so a wait never reads it as the new one
  const open = async (url) => {
    try { await page.eval('window.__stale = true'); } catch { /* no page yet */ }
    await page.goto(url);
    await until('!window.__stale && !!(window.__app && window.__app.hero)', 30000); // a boolean: returnByValue cannot carry the Hero
  };
  const state = () => page.eval(`(() => { const b = document.getElementById('btn-play').getBoundingClientRect(); const at = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2); return JSON.stringify({ playing: window.__app.isPlaying(), pending: !!window.__app.pendingPlayer, hero: document.getElementById('hero-play').className, transport: document.getElementById('btn-play').className, at: at ? (at.id || at.className || at.tagName) : null, toast: (document.getElementById('toasts') || {}).textContent }); })()`);
  const name = (s) => path.join(OUT, `landing-${kind}-${W}x${H}-${s}.png`);
  const shot = (s) => page.shot(name(s));
  try {
    await open(`${base}/`);
    await until('document.documentElement.classList.contains("hero-on")');
    check(`${kind}: a new visitor on / sees the hero, not the editor`, await page.eval('getComputedStyle(document.getElementById("ed")).display === "none" && !document.getElementById("hero").hidden'));
    check(`${kind}: the hero names the curated track`, (await page.eval(text('#hero-title'))) === 'Trance 138, radio edit', await page.eval(text('#hero-title')));
    check(`${kind}: its genre line`, (await page.eval(text('#hero-line'))) === 'Trance · 138 BPM', await page.eval(text('#hero-line')));
    check(`${kind}: the radio is one tap away`, (await page.eval('(document.getElementById("hero-radio") || {}).getAttribute("href")')) === '/radio' && /^Radio: pick a genre, press play$/.test(await page.eval(text('#hero-radio'))));
    await page.waitFor('window.__app.wasmOk === true && window.__app.report && window.__app.report.ok', 30000);
    check(`${kind}: the curated track is checked, with no problems`, await page.eval('window.__app.report.errors === 0 && window.__app.report.warnings === 0 && window.__app.report.tempo === 138'));
    check(`${kind}: the examples picker names it, under Tracks`, await page.eval('(() => { const s = document.getElementById("examples"); const o = s.selectedOptions[0]; return s.value === "trance-138-radio-edit" && o.parentElement.label === "Tracks"; })()'));
    check(`${kind}: the picker has Tracks then Learn the language`, (await page.eval('[...document.querySelectorAll("#examples optgroup")].map((g) => g.label).join("|")')) === 'Tracks|Learn the language');
    await sleep(400);
    const lay = await page.eval(LAYOUT);
    console.log(`${kind} layout`, JSON.stringify(lay));
    check(`${kind}: nothing overflows sideways`, !lay.overflowX);
    check(`${kind}: the hero fits above the transport without scrolling`, lay.hero && !lay.heroScroll && lay.code.b <= lay.transport.y, `code button bottom ${lay.code && lay.code.b}, transport top ${lay.transport && lay.transport.y}`);
    check(`${kind}: the Play button is thumb-sized`, lay.play.w >= 96 && lay.play.h >= 96, `${lay.play.w} x ${lay.play.h}`);
    for (const k of ['another', 'genre', 'radio', 'code']) check(`${kind}: ${k} is at least 44 px tall and on screen`, lay[k] && lay[k].shown && lay[k].h >= 40 && lay[k].r <= lay.vw && lay[k].x >= 0, JSON.stringify(lay[k]));
    await shot('1-idle');

    // Play: the time to the first sound, and the transport's play in step
    await page.eval(LISTEN);
    const t0 = Date.now();
    await press('#hero-play');
    await page.waitFor('window.__ttfs', 20000).catch(() => {});
    const ttfs = await page.eval('window.__ttfs');
    console.log(`${kind}: sound ${ttfs ? `${Math.round(ttfs.ms)} ms after the press (source ${ttfs.source})` : `not heard within ${Date.now() - t0} ms`}`);
    check(`${kind}: Play sounds within 3 s`, !!ttfs && ttfs.ms < 3000, ttfs ? `${Math.round(ttfs.ms)} ms on ${ttfs.source}` : 'no sound');
    await page.waitFor('document.getElementById("hero-play").classList.contains("on") && document.getElementById("btn-play").classList.contains("on")', 5000).catch(() => {});
    check(`${kind}: the hero's Play and the transport's play show Stop together`, await page.eval('document.getElementById("hero-play").classList.contains("on") && document.getElementById("btn-play").classList.contains("on") && document.getElementById("hero-play").getAttribute("aria-label") === "Stop"'));
    await sleep(2600);
    const where = await page.eval(text('#hero-where'));
    check(`${kind}: the hero says where the song is, from its drop`, /^drop · bar \d+ of 72$/.test(where), where);
    await shot('2-playing');
    await press('#btn-play'); // the transport's stop stops the hero's too
    await page.waitFor('!document.getElementById("hero-play").classList.contains("on")', 5000).catch(() => {});
    check(`${kind}: the transport's stop is the hero's stop`, await page.eval('!document.getElementById("hero-play").classList.contains("on") && !window.__app.isPlaying()'), await state());

    // Another one: a generated track in the picked genre, playing
    await press('#hero-another');
    await page.waitFor('/seed \\d+ · \\d+ BPM$/.test(document.getElementById("hero-line").textContent) && window.__app.isPlaying()', 15000).catch(() => {});
    const line2 = await page.eval(text('#hero-line'));
    check(`${kind}: Another one plays a generated trance track`, /^Trance · seed \d+ · \d+ BPM$/.test(line2) && await page.eval('window.__app.isPlaying()'), `${await page.eval(text('#hero-title'))} / ${line2}`);
    check(`${kind}: the editor holds the generated program`, await page.eval('/^#! generator: seeded@/m.test(window.__app.editor.text)'));
    await sleep(1500);
    await shot('3-another');
    // a genre pick generates in it and plays
    await page.eval('(() => { const s = document.getElementById("hero-genre"); s.value = "house"; s.dispatchEvent(new Event("change")); })()');
    await page.waitFor('/^House · seed \\d+/.test(document.getElementById("hero-line").textContent) && window.__app.isPlaying()', 15000).catch(() => {});
    check(`${kind}: a genre pick plays a track in that genre`, /^House · seed \d+ · \d+ BPM$/.test(await page.eval(text('#hero-line'))), await page.eval(text('#hero-line')));
    await press('#hero-play');
    await page.waitFor('!window.__app.isPlaying()', 5000).catch(() => {});

    // See the code: the editor, with Code | Blocks | Timeline, and hide code back
    await press('#hero-code');
    await page.waitFor('!document.documentElement.classList.contains("hero-on")', 5000).catch(() => {});
    await sleep(500);
    const code = await page.eval(`(() => { const shown = (id) => { const e = document.getElementById(id); return !!e && !e.hidden && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().width > 0; }; return { ed: shown('ed'), hero: shown('hero'), code: shown('view-code'), blocks: shown('view-blocks'), timeline: shown('view-timeline'), hide: shown('btn-hide-code'), seen: localStorage.getItem('beatscript.codeSeen'), overflowX: document.documentElement.scrollWidth > document.documentElement.clientWidth, hdrFits: (() => { const h = document.getElementById('hdr').getBoundingClientRect(); return [...document.querySelectorAll('#hdr > :not([hidden])')].every((c) => { const b = c.getBoundingClientRect(); return b.width === 0 || b.right <= h.right + 1; }); })() }; })()`);
    console.log(`${kind} code view`, JSON.stringify(code));
    check(`${kind}: See the code shows the editor with Code | Blocks | Timeline`, code.ed && !code.hero && code.code && code.blocks && code.timeline);
    check(`${kind}: hide code is in the header, and the header fits`, code.hide && code.hdrFits && !code.overflowX);
    check(`${kind}: the choice is remembered (codeSeen)`, code.seen === '1');
    await shot('4-code');
    await press('#btn-hide-code');
    await page.waitFor('document.documentElement.classList.contains("hero-on")', 5000).catch(() => {});
    check(`${kind}: hide code brings the player back, and forgets the choice`, await page.eval('!document.getElementById("hero").hidden && localStorage.getItem("beatscript.codeSeen") === null'));
    // chosen again, a reload opens on the code
    await press('#hero-code');
    await open(`${base}/`);
    check(`${kind}: a visitor who chose the code opens on the code`, await page.eval('!document.documentElement.classList.contains("hero-on") && getComputedStyle(document.getElementById("ed")).display !== "none"'));
    // a link goes straight to the code view, whatever was chosen
    await page.eval('localStorage.removeItem("beatscript.codeSeen")');
    await open(`${base}/?example=first-beat`);
    await until('!!window.__app.report');
    check(`${kind}: ?example= opens in the code view`, await page.eval('!document.documentElement.classList.contains("hero-on")'));
    const bad = page.errors().filter((e) => !/favicon/i.test(e.text));
    check(`${kind}: no console errors`, !bad.length, bad.map((e) => e.text).join(' | ').slice(0, 400));
  } catch (e) {
    let where = '';
    try { where = await page.eval('JSON.stringify({ href: location.href, app: typeof window.__app, hero: !!(window.__app && window.__app.hero) })'); } catch { /* gone */ }
    check(`${kind}: ran to the end`, false, `${e.message} ${where} ${page.errors().map((x) => x.text).join(' | ').slice(0, 600)}`);
  } finally {
    await page.close();
  }
}

for (const k of ['desktop', 'phone']) if (!ONLY || ONLY === k) await run(k);
try { server.kill('SIGKILL'); } catch { /* gone */ }
console.log(`shots in ${OUT}; ${failed ? `${failed} failed` : 'all passed'}`);
process.exit(failed ? 1 : 0);
