#!/usr/bin/env node
// layout-probe.mjs: nothing the user can act on is clipped, hidden or off screen, at any supported width.
//
//   node site/test/layout-probe.mjs [--shots DIR] [--url BASE] [--example NAME]
//
// Headless Chrome against mock-server.mjs (real wasm when built; the Blocks view when site/web/blocks/pkg is there), or
// against --url (the live site, for a check after a deploy). At each width of the style guide's matrix (360, 412, 768,
// 1080, 1081, 1280, 1440, 1920) it runs the style guide's overflow probe in the Code view and in the Blocks view, and:
//   - P0: the page scrolls sideways (#app wider than the viewport), or a button, link, select or input is off screen
//   - P0: a toolbar action is neither in the bar nor in the open menu (the priority-plus top bar)
//   - P1: an element clips its own text (overflow hidden or clip, its content wider than its box)
//   - P1: the examples picker is narrower than 150 px (12 characters of a track name)
//   - P1: a palette block in the Blocks view draws past the palette pane (window.__blkBounds(), when the page has it)
//   - P1: the transport's status is cut with the longest status words it shows (a render's progress)
// Any P0 or P1 fails the run. P2 and lower are the visual pass's, not this test's.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const SHOTS = arg('shots', null);
const EXAMPLE = arg('example', 'hand-dubstep-140-v2');
let BASE = arg('url', null);
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
if (!fs.existsSync(CHROME)) { console.log(`SKIP layout-probe: no Chrome at ${CHROME}`); process.exit(0); }

if (!BASE) {
  const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
  const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
  process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
  for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { await sleep(100); } }
  BASE = `http://127.0.0.1:${port}`;
}
const hasBlocks = BASE.startsWith('http://127.0.0.1') ? fs.existsSync(path.join(here, '..', 'web', 'blocks', 'pkg', 'beatscript_blocks.js')) : true;

const MATRIX = [[360, 740], [412, 915], [768, 1024], [1080, 800], [1081, 800], [1280, 800], [1440, 900], [1920, 1080]];
// the top bar's actions (generate and share in the bar, the rest in the menu); Format is the code editor's own now, in its
// corner (blocks-browser 7h and mobile.mjs check it)
const TOOLS = ['btn-generate', 'btn-share', 'btn-open', 'btn-export', 'btn-marks', 'btn-user', 'btn-phone', 'lnk-start', 'lnk-docs', 'lnk-grammar', 'lnk-likstatik', 'lnk-boxes', 'btn-mcp'];

// the style guide's probe (BeatScript UI style guide & test rubric, "Automated probe"), as it is there
const PROBE = `(() => {
  const vw = innerWidth, bad = [];
  const name = e => e.tagName.toLowerCase() + (e.id ? '#' + e.id : '');
  if (document.querySelector('#app').scrollWidth > vw) bad.push(['P0', 'page h-scroll', document.querySelector('#app').scrollWidth]);
  for (const e of document.querySelectorAll('body *')) {
    const cs = getComputedStyle(e);
    if (cs.display === 'none' || cs.visibility === 'hidden' || e.closest('.sr,[hidden]')) continue;
    const r = e.getBoundingClientRect(); if (!r.width) continue;
    if (r.right > vw + 1 && e.matches('button,a,select,input')) bad.push(['P0', 'offscreen', name(e), Math.round(r.right)]);
    if (e.scrollWidth > e.clientWidth + 2 && /hidden|clip/.test(cs.overflowX) && e.children.length < 4 && !e.matches('canvas'))
      bad.push(['P1', 'clipped', name(e), e.textContent.trim().slice(0, 24)]);
  }
  (window.__blkBounds?.() || []).forEach(b => b.right > b.paneRight && bad.push(['P1', 'block past pane', b.label]));
  return bad;
})()`;

/** Each toolbar action: on screen in the bar, or (with the menu open) on screen in the menu. */
const REACH = `(async () => {
  const ids = ${JSON.stringify(TOOLS)};
  const vw = innerWidth, vh = innerHeight;
  const seen = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && r.left >= 0 && r.right <= vw + 1 && r.top >= 0 && r.bottom <= vh + 1; };
  const inline = new Set(ids.filter((id) => seen(document.getElementById(id))));
  const menu = document.getElementById('btn-menu');
  const lost = ids.filter((id) => !inline.has(id));
  if (!lost.length) return { lost: [], inline: inline.size };
  if (!seen(menu)) return { lost, inline: inline.size, why: 'no menu button' };
  menu.click();
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  const still = lost.filter((id) => !seen(document.getElementById(id)));
  menu.click();
  return { lost: still, inline: inline.size, menu: lost.length - still.length };
})()`;

const PALETTE_TABS = ['Settings', 'Blocks', 'Deck', 'Parts', 'Patterns', 'Params', 'Mix', 'Notes'];
// the longest status the bar shows: a render's progress (its detail, `render · rendering 100% · bar 128/128`, is the title)
const LONG_STATUS = 'loading 100%';

let failed = 0;
const findings = [];
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const page = await launch({ width: 1280, height: 800, args: ['--disable-audio-output'] });
try {
  for (const [W, H] of MATRIX) {
    await page.resize(W, H);
    await page.goto(`${BASE}/?example=${EXAMPLE}&keepalive=0`);
    await page.waitFor('window.__app && window.__app.wasmOk !== undefined', 30000);
    await sleep(600);
    const views = hasBlocks ? ['code', 'blocks'] : ['code'];
    for (const view of views) {
      if (view === 'blocks') {
        await page.eval(`document.getElementById('view-blocks').click()`);
        await page.waitFor(`document.querySelector('#blk') && !document.querySelector('#blk').hidden && Number(document.querySelector('#blk').dataset.ops || 0) > 0`, 20000).catch(() => {});
        await sleep(400);
      }
      const tag = `${W}x${H} ${view}`;
      const bad = await page.eval(PROBE);
      const hard = bad.filter((b) => b[0] === 'P0' || b[0] === 'P1');
      for (const b of hard) findings.push([tag, ...b]);
      check(`${tag}: the probe finds no P0 or P1`, !hard.length, JSON.stringify(hard));
      const reach = await page.eval(REACH, true);
      check(`${tag}: every toolbar action is in the bar or the menu (${reach.inline} inline${reach.menu ? `, ${reach.menu} in the menu` : ''})`, !reach.lost.length, JSON.stringify(reach));
      const pick = await page.rect('#examples');
      check(`${tag}: the examples picker shows a track name (${Math.round(pick ? pick.w : 0)} px)`, pick && pick.w >= 150, JSON.stringify(pick));
      if (view === 'blocks') {
        // the palette folds to its tabs under about 730 px; open, each of its tabs is drawn and probed in turn
        const tabs = W >= 768 ? await page.eval(`(() => { const b = window.__app.blocks; const names = ${JSON.stringify(PALETTE_TABS)};
          const r = b.canvas.getBoundingClientRect();
          return b.ops.filter((o) => o.op === 'text' && o.piece_id === 0 && names.includes(o.text)).map((o) => ({ name: o.text, x: r.x + (o.x - b.cam.x + 6) * b.cam.zoom, y: r.y + (o.y - b.cam.y - 4) * b.cam.zoom })); })()`) : [];
        if (W >= 768) check(`${tag}: the palette has its ${PALETTE_TABS.length} tabs (${tabs.length})`, tabs.length === PALETTE_TABS.length, JSON.stringify(tabs));
        for (const t of tabs) {
          for (const type of ['mousePressed', 'mouseReleased']) await page.cdp('Input.dispatchMouseEvent', { type, x: t.x, y: t.y, button: 'left', clickCount: 1 });
          await sleep(250);
          const n = await page.eval('window.__blkBounds().length');
          const past = await page.eval('window.__blkBounds().filter((b) => b.right > b.paneRight + 0.5).map((b) => `${b.label} ${Math.round(b.right)}>${Math.round(b.paneRight)}`)');
          for (const p of past) findings.push([`${tag} ${t.name}`, 'P1', 'block past pane', p]);
          check(`${tag} palette ${t.name}: ${n} pieces, none past the pane`, n > 0 && !past.length, JSON.stringify(past));
          if (SHOTS && past.length) await page.shot(path.join(SHOTS, `${W}-palette-${t.name}.png`));
        }
        // a track switch with the camera panned away: the next program starts from the fitted (⌂) camera
        const other = await page.eval(`(() => { const s = document.getElementById('examples'); const o = [...s.options].find((x) => x.value && x.value !== ${JSON.stringify(EXAMPLE)}); return o ? o.value : ''; })()`);
        if (other) {
          await page.eval(`(() => { const b = window.__app.blocks; b.cam = { x: 900, y: 1600, zoom: 1 }; b.draw(); const s = document.getElementById('examples'); s.value = ${JSON.stringify(other)}; s.dispatchEvent(new Event('change')); })()`);
          await page.waitFor(`window.__app.blocks.wsText === window.__app.editor.text && window.__app.editor.text.includes(${JSON.stringify(other)})`, 15000).catch(() => {});
          await sleep(500);
          const s2 = await page.eval('window.__blkStack()');
          check(`${tag}: after a track switch (${other}) the program's first stack is on screen`, s2 && s2.top >= 0 && s2.top < s2.height * 0.25 && s2.left >= 0 && s2.left < s2.width, JSON.stringify(s2));
          await page.eval(`(() => { const s = document.getElementById('examples'); s.value = ${JSON.stringify(EXAMPLE)}; s.dispatchEvent(new Event('change')); })()`);
          await sleep(800);
        }
        const stack = await page.eval(`(() => { const s = window.__blkStack && window.__blkStack(); return s; })()`);
        if (stack) check(`${tag}: the program's first stack is on screen (top ${Math.round(stack.top)} of ${Math.round(stack.height)})`, stack.top >= 0 && stack.top < stack.height * 0.25 && stack.left < stack.width, JSON.stringify(stack));
      }
      if (SHOTS) await page.shot(path.join(SHOTS, `${W}-${view}.png`));
      if (view === 'blocks') await page.eval(`document.getElementById('view-code').click()`);
    }
    // the longest status words, as a render shows them: the bar makes room (or uses the short form), it does not cut them
    if (W > 480) {
      const cut = await page.eval(`(async () => {
        const st = document.getElementById('st-long');
        st.textContent = ${JSON.stringify(LONG_STATUS)};
        if (window.__app && window.__app.fitTransport) window.__app.fitTransport(true);
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        const t = document.getElementById('t-status');
        const tb = document.getElementById('transport');
        return { cut: t.scrollWidth > t.clientWidth + 1, over: tb.scrollWidth > tb.clientWidth + 1, text: t.innerText.trim() };
      })()`, true);
      check(`${W}x${H}: the longest status is readable, not cut (${JSON.stringify(cut.text)})`, !cut.cut && !cut.over, JSON.stringify(cut));
    }
  }
} finally {
  await page.close();
}
if (findings.length) {
  console.log('\nfindings:');
  for (const f of findings) console.log(`  ${f.join('  ')}`);
}
console.log(failed ? `layout-probe: ${failed} FAILED` : 'layout-probe: ok');
process.exit(failed ? 1 : 0);
