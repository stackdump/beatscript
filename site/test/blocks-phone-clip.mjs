#!/usr/bin/env node
// blocks-phone-clip.mjs: a short clip of the phone's Blocks view (390x844): scroll the list, open a piece in the sheet, swipe it
// away, step the history, + add a piece. Frames are screenshots; ffmpeg joins them.
//   node site/test/blocks-phone-clip.mjs --out DIR/blocks-phone.mp4 [--theme a]
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';
const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const OUT = arg('out', path.join(here, 'shots', 'blocks-phone.mp4'));
const THEME = arg('theme', 'a');
const TEXT = fs.readFileSync(path.join(here, '..', 'examples', 'hand-dubstep-140-v4.beatscript'), 'utf8');
const frames = fs.mkdtempSync(path.join(os.tmpdir(), 'blk-clip-'));
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const srv = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { srv.kill('SIGKILL'); } catch {} });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch {} await sleep(100); }
const page = await launch({ width: 390, height: 844, args: ['--disable-audio-output'] });
await page.cdp('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
await page.goto(`http://127.0.0.1:${port}/?view=blocks&blocks-theme=${THEME}`);
await page.eval("(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()", true);
await page.eval(`window.__btw.app.setProgram(${JSON.stringify(TEXT)}, { name: 'hand-dubstep-140-v4', quiet: true })`, true);
await page.eval("window.__btw.app.blocks.setView('blocks', { remember: false })", true);
await page.waitFor('document.querySelectorAll(".blk-row").length > 5', 25000);
await sleep(600);
let n = 0;
const snap = async (count = 1, gap = 90) => { for (let i = 0; i < count; i++) { await page.shot(path.join(frames, `f${String(n++).padStart(4, '0')}.png`)); await sleep(gap); } };
const tapXY = async (x, y) => { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] }); await sleep(40); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); };
const tapSel = async (sel) => { const r = await page.rect(sel); await tapXY(r.x + r.w / 2, r.y + r.h / 2); };
const swipe = async (x0, y0, x1, y1, steps = 8) => { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: x0, y: y0 }] }); for (let i = 1; i <= steps; i++) { await page.cdp('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x0 + ((x1 - x0) * i) / steps, y: y0 + ((y1 - y0) * i) / steps }] }); await sleep(16); } await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); };
await snap(6);
for (let i = 1; i <= 6; i++) { await page.eval(`document.querySelector('.blk-m-list').scrollTop = ${i * 140}; true`); await snap(2, 60); }
await page.eval(`document.querySelector('.blk-m-list').scrollTop = 0; true`); await snap(3);
await tapSel('.blk-row[data-kind="Let"] .blk-row-main'); await snap(8, 100);
await tapSel('.blk-sheet-done'); await snap(4);
await tapSel('.blk-row[data-kind="Let"]:nth-of-type(8) .blk-row-more'); await snap(5);
await tapXY(5, 760); await sleep(200);
await tapSel('.blk-m-add'); await snap(6, 100);
await tapSel('.blk-add-tab:nth-child(2)'); await snap(5, 100);
await tapSel('.blk-add-item'); await snap(8, 110);
const r = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-framerate', '8', '-i', path.join(frames, 'f%04d.png'), '-vf', 'scale=390:-2', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', OUT], { stdio: 'inherit' });
console.log(r.status === 0 ? `wrote ${OUT} (${n} frames)` : 'ffmpeg failed');
process.exit(r.status === 0 ? 0 : 1);
