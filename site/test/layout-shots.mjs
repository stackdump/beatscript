#!/usr/bin/env node
// layout-shots.mjs: the editor at phone and desktop widths, playing, in the Code, Blocks and Timeline views.
//   node site/test/layout-shots.mjs --prefix before --out DIR [--example hand-dubstep-140-v4] [--widths 360,412,1280]
// Writes DIR/<prefix>-<width>-<view>.png and prints, per width and view, every control in the second row (#hdr) with its
// box, and whether it is inside the viewport.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const PREFIX = arg('prefix', 'shot');
const OUT = arg('out', path.join(here, 'shots', 'mobile'));
const EXAMPLE = arg('example', 'hand-dubstep-140-v4');
const WIDTHS = arg('widths', '360,412,1280').split(',').map(Number);
const KEYBOARD = arg('keyboard', '1') !== '0';
fs.mkdirSync(OUT, { recursive: true });

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

const PROBE = `(() => {
  const vw = document.documentElement.clientWidth;
  const out = [];
  for (const e of document.querySelectorAll('#top > *, #top .tools > *, #hdr > *, #ed-tools > *')) {
    const cs = getComputedStyle(e); if (cs.display === 'none' || e.hidden) continue;
    const r = e.getBoundingClientRect(); if (!r.width) continue;
    out.push((e.id || e.className) + ' ' + Math.round(r.left) + '..' + Math.round(r.right) + (r.right > vw + 0.5 || r.left < -0.5 ? '  OFFSCREEN' : '') + (e.scrollWidth > e.clientWidth + 1 && cs.overflow !== 'visible' ? '  CLIPS-ITS-TEXT' : ''));
  }
  return JSON.stringify({ vw, pageScrollX: document.documentElement.scrollWidth > vw, rows: out });
})()`;

let code = 0;
try {
  for (const W of WIDTHS) {
    const mobile = W < 600;
    const H = mobile ? 915 : 800;
    const page = await launch({ width: W, height: H, args: ['--disable-audio-output'] });
    try {
      await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: mobile ? 2 : 1, mobile });
      if (mobile) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      const tap = async (sel) => {
        const r = await page.rect(sel); if (!r) throw new Error(`no element ${sel}`);
        const x = r.x + r.w / 2, y = r.y + r.h / 2;
        if (mobile) { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] }); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); } else await page.click(sel);
      };
      await page.goto(`http://127.0.0.1:${port}/?example=${EXAMPLE}&keepalive=0`);
      await page.waitFor('window.__btw && window.__app && window.__app.wasmOk', 20000);
      await sleep(600);
      await tap('.ed');
      await page.waitFor("window.__app.engineState === 'ready'", 30000).catch(() => {});
      await tap('#btn-play');
      await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 15000).catch(() => {});
      await sleep(2500);
      // the keyboard: a phone's visible height with the on-screen keyboard up (about 45% of it)
      const KH = mobile && KEYBOARD ? 520 : H;
      for (const view of ['code', 'blocks', 'timeline']) {
        await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: mobile ? 2 : 1, mobile });
        await tap(`#view-${view}`); await sleep(700);
        if (KH !== H) await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: KH, deviceScaleFactor: 2, mobile });
        await sleep(300);
        await page.shot(path.join(OUT, `${PREFIX}-${W}-${view}.png`));
        console.log(`${W} ${view}: ${await page.eval(PROBE)}`);
      }
      // the code view at the top of the program (its header, the patterns), then scrolled sideways, then the menu
      await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: mobile ? 2 : 1, mobile });
      await tap('#view-code'); await sleep(500);
      if (KH !== H) await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: KH, deviceScaleFactor: 2, mobile });
      await page.eval('(() => { const s = document.querySelector(".ed-scroll"); s.scrollTop = 0; s.scrollLeft = 0; })()'); await sleep(300);
      await page.shot(path.join(OUT, `${PREFIX}-${W}-code-top.png`));
      console.log(`${W} code-top: ${await page.eval('(() => { const s = document.querySelector(".ed-scroll"); const t = document.querySelector(".ed-ta"); return JSON.stringify({ scrollW: s.scrollWidth, clientW: s.clientWidth, sidewaysScroll: s.scrollWidth > s.clientWidth + 1 }); })()')}`);
      if (mobile) {
        await page.eval('(() => { const s = document.querySelector(".ed-scroll"); s.scrollLeft = 140; })()'); await sleep(300);
        await page.shot(path.join(OUT, `${PREFIX}-${W}-code-hscroll.png`));
        await tap('#btn-menu'); await sleep(400);
        await page.shot(path.join(OUT, `${PREFIX}-${W}-menu.png`));
        console.log(`${W} menu: ${await page.eval('JSON.stringify([...document.querySelectorAll("#tools-more .tb")].filter(b => b.offsetParent).map(b => b.id + " " + Math.round(b.getBoundingClientRect().top) + "-" + Math.round(b.getBoundingClientRect().bottom) + " h" + Math.round(b.getBoundingClientRect().height)))')}`);
        await tap('#btn-menu'); await sleep(200);
      }
      const bad = page.errors().filter((e) => !/favicon/i.test(e.text));
      if (bad.length) { console.log('console errors:', bad.map((e) => e.text).join(' | ').slice(0, 300)); code = 1; }
    } finally { await page.close(); }
  }
} catch (e) { console.log('layout-shots:', e.message); code = 1; } finally {
  try { server.kill('SIGKILL'); } catch { /* gone */ }
  console.log(`shots in ${OUT}`);
  process.exit(code);
}
