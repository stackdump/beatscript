#!/usr/bin/env node
// blocks-breadcrumb.mjs: leaving a zoomed-in Blocks view on the desktop canvas (1440x900 and 1024x768).
//   node site/test/blocks-breadcrumb.mjs [--shots DIR]
// The way out is the back control top left (← all blocks / the parent's name), Escape and a click on empty canvas; the
// breadcrumb keeps the branch it came up from, dimmed, and a click on one goes back down; ‹ and › (and Alt+Left/Right, [ and ])
// step through the views visited. None of it touches the text or the CID. There is no X anywhere.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const SHOTS = arg('shots', null);
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
if (!fs.existsSync(CHROME)) { console.log(`SKIP blocks-breadcrumb: no Chrome at ${CHROME}`); process.exit(0); }
if (!fs.existsSync(path.join(here, '..', 'web', 'blocks', 'pkg', 'beatscript_blocks.js'))) { console.log('SKIP blocks-breadcrumb: no blocks package built'); process.exit(0); }
let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const DEEP = '#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\narrange verse\n';

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const srv = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { srv.kill('SIGKILL'); } catch { /* gone */ } });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 80; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

const page = await launch({ width: 1440, height: 900, args: ['--disable-audio-output'] });
const A = 'window.__btw.app';
const ready = () => page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()', true);
const frame = () => page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))', true);
const st = () => page.eval(`(()=>{ const a=${A}; const d=a.blocks.debug(); return { focus: d.focus, crumbs: d.crumbs.map((c) => ({ id: c.piece_id, label: c.label, ahead: !!c.ahead })), nav: a.blocks.nav, cid: a.report && a.report.cid, text: d.text, back: !document.querySelector('.blk-back').hidden && document.querySelector('.blk-back').textContent, ops: d.ops.filter((o) => o.op === 'text').map((o) => o.text) }; })()`);
const idOf = (label) => page.eval(`(${A}.blocks.debug().pieces.find((p) => p.label.startsWith(${JSON.stringify(label)})) || {}).piece_id`);
const focusTo = async (id) => { await page.eval(`${A}.blocks._manual(); ${A}.blocks._apply(${A}.blocks.ws.set_focus(${id})); true`); await frame(); await sleep(450); };
const mouse = (type, p) => page.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
const click = async (p) => { await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: p.x, y: p.y }); await mouse('mousePressed', p); await mouse('mouseReleased', p); await frame(); await sleep(450); };
const key = async (k, mods = 0) => { await page.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code: k, modifiers: mods, windowsVirtualKeyCode: ({ ArrowLeft: 37, ArrowRight: 39, '[': 219, ']': 221, Escape: 27 })[k] }); await page.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code: k, modifiers: mods }); await frame(); await sleep(450); };
// a crumb's centre in client px (its rect is in world units, pinned to the viewport: the camera maps it like any piece)
const crumbAt = (id, ahead) => page.eval(`(()=>{ const b=${A}.blocks; const c=b.crumbs.find((x) => x.piece_id===${id} && !!x.ahead===${ahead}); if(!c) return null; return b.clientOf(c.rect.x + c.rect.w/2, c.rect.y + c.rect.h/2); })()`);
// the bar's ‹ (k=0) and › (k=1): drawn at the bar's left, 8 + 36k from its edge, 32 x 22, 9 under the top (layout.rs)
const navAt = (k) => page.eval(`(()=>{ const b=${A}.blocks; const pp=b.palettePanel||{x:0,w:0}; const vx = b.cam.x, vy = b.cam.y; return b.clientOf(vx + pp.w + 8 + 36*${k} + 16, vy + 9 + 11); })()`);

async function suite(label, W, H) {
  await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false });
  await page.goto(`${base}/?view=blocks&blocks-theme=a&blocks-layout=canvas`);
  await ready();
  await page.eval(`${A}.setProgram(${JSON.stringify(DEEP)}, { name: 'deep', quiet: true }); ${A}.blocks.setView('blocks', { remember: false })`, true);
  await page.waitFor(`${A}.blocks.debug().ops.length > 0`, 10000);
  await sleep(500);
  const base0 = await st();
  const degrade = await idOf('degrade(');
  const inner = await idOf('<g4');
  const every = await idOf('every('); // (a focus lays out only its own piece: find every piece while the whole program is shown)
  check(`${label}: found the nested pieces`, degrade > 0 && inner > 0, JSON.stringify({ degrade, inner }));
  // zoom deep: degrade, then a piece far inside it
  await focusTo(degrade);
  await focusTo(inner);
  let s = await st();
  check(`${label}: zoomed two levels in; the back control says where it goes (${s.back})`, s.focus === inner && /←/.test(s.back || ''), JSON.stringify(s.crumbs));
  check(`${label}: no X is drawn anywhere (no ✕ glyph)`, !s.ops.includes('✕') && !s.ops.includes('\u2715'));
  if (SHOTS) await page.shot(path.join(SHOTS, `desktop-${W}x${H}-zoomed.png`));
  const path0 = s.crumbs.filter((c) => !c.ahead);
  const parent = path0[path0.length - 2].id;
  const grand = path0[path0.length - 3].id;
  // the way out is the back control; Escape too
  await page.click('.blk-back'); await sleep(450);
  s = await st();
  check(`${label}: the back control goes up one level`, s.focus === parent, JSON.stringify({ f: s.focus, want: parent }));
  await page.click('.blk-back'); await sleep(450);
  s = await st();
  check(`${label}: and a second level (up two)`, s.focus === grand && s.crumbs.some((c) => c.ahead), JSON.stringify({ f: s.focus, want: grand, crumbs: s.crumbs }));
  if (SHOTS) await page.shot(path.join(SHOTS, `desktop-${W}x${H}-trail.png`));
  // click the first dimmed crumb: back down one level to the piece it names, the rest stays dimmed
  const firstAhead = s.crumbs.find((c) => c.ahead);
  await click(await crumbAt(firstAhead.id, true)); await sleep(300);
  s = await st();
  check(`${label}: a click on a dimmed crumb goes back down to it (or straight to the end of the branch, for the "…" crumb)`, s.focus === firstAhead.id, JSON.stringify({ f: s.focus, want: firstAhead.id, crumbs: s.crumbs }));
  for (let i = 0; i < 12 && s.focus !== inner && s.crumbs.some((c) => c.ahead); i++) {
    const a = s.crumbs.find((c) => c.ahead);
    await click(await crumbAt(a.id, true)); await sleep(250);
    s = await st();
  }
  check(`${label}: and down the branch again to where it started`, s.focus === inner && s.crumbs.every((c) => !c.ahead), JSON.stringify({ f: s.focus, want: inner }));
  // up to the program through the breadcrumb: the whole branch is dimmed beside it
  await click(await crumbAt(0, false)); await sleep(300);
  s = await st();
  check(`${label}: at the program, the deeper crumbs stay, dimmed (${s.crumbs.map((c) => (c.ahead ? '~' : '') + c.label).join(' > ')})`, s.focus === null && s.crumbs.filter((c) => c.ahead).length >= 2, JSON.stringify(s.crumbs));
  const dimmed = await crumbAt(degrade, true);
  if (dimmed) { await click(dimmed); s = await st(); check(`${label}: a dimmed crumb picks the branch up from the program`, s.focus === degrade, JSON.stringify({ f: s.focus })); }
  if (SHOTS) await page.shot(path.join(SHOTS, `desktop-${W}x${H}-dimmed.png`));
  while ((await st()).focus !== inner) { const q = await st(); const a = q.crumbs.find((c) => c.ahead); if (!a) break; await click(await crumbAt(a.id, true)); await sleep(250); }
  s = await st();
  // history: ‹ steps back through the views visited, › forward; forward is disabled at the newest view
  check(`${label}: at the newest view forward is disabled, back is live`, s.nav && s.nav.back === true && s.nav.forward === false, JSON.stringify(s.nav));
  const before = s.focus;
  await click(await navAt(0)); s = await st();
  check(`${label}: ‹ steps back (to the view before)`, s.focus !== before && s.nav.forward === true, JSON.stringify({ f: s.focus, was: before, nav: s.nav }));
  const back1 = s.focus;
  await click(await navAt(1)); s = await st();
  check(`${label}: › steps forward again`, s.focus === before && s.nav.forward === false, JSON.stringify({ f: s.focus, nav: s.nav }));
  await key('ArrowLeft', 1); s = await st(); // Alt+Left
  check(`${label}: Alt+Left is back`, s.focus === back1, JSON.stringify({ f: s.focus }));
  await key(']'); s = await st();
  check(`${label}: ] is forward`, s.focus === before, JSON.stringify({ f: s.focus }));
  await key('['); s = await st();
  check(`${label}: [ is back`, s.focus === back1, JSON.stringify({ f: s.focus }));
  // a different branch drops the trail
  await focusTo(0); await focusTo(every);
  s = await st();
  check(`${label}: going down another branch drops the old trail`, s.focus === every && s.crumbs.every((c) => !c.ahead && c.id !== degrade && c.id !== inner), JSON.stringify(s.crumbs));
  // Escape and a click on empty canvas also leave the focus
  await key('Escape'); s = await st();
  check(`${label}: Escape goes up`, s.focus !== every, JSON.stringify({ f: s.focus }));
  await focusTo(degrade);
  const empty = await page.eval(`(()=>{ const r = document.querySelector('.blk-canvas').getBoundingClientRect(); return { x: r.left + r.width - 60, y: r.top + r.height - 120 }; })()`);
  await click(empty); s = await st();
  check(`${label}: a click on empty canvas zooms out`, s.focus !== degrade, JSON.stringify({ f: s.focus }));
  // none of it touched the program
  const end = await st();
  check(`${label}: the text and the CID are the same after all of it`, end.text === base0.text && end.cid === base0.cid, `${end.cid} vs ${base0.cid}`);
  const undo = await page.eval(`${A}.blocks.ws.undo ? JSON.parse(${A}.blocks.ws.undo()).text_changed === true : false`);
  check(`${label}: and there is nothing to undo`, undo === false);
}
await suite('1440x900', 1440, 900);
await suite('1024x768', 1024, 768);
console.log(failed ? `\n${failed} FAILED` : '\nall ok');
process.exit(failed ? 1 : 0);
