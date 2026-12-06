#!/usr/bin/env node
// timeline-browser.mjs: the read-only Timeline view (js/timeline.js) in headless Chrome, against mock-server.mjs with the real wasm.
//
//   node site/test/timeline-browser.mjs        (the mock serves the site's own CSP, style-src 'self': a style="" is a console error)
//
// Checks: the header's view switch has Timeline beside Code and Blocks, the three one size and shape; Timeline hides the code editor and Blocks, draws the
// check's sections and lanes with their blocks (three examples), keeps the text and the CID, and has no editing handle; it is
// remembered across a reload; a playhead appears when the program plays and moves with it, inside its section, and leaves
// when it stops; a text that does not check keeps the last good drawing with a note. Desktop has no rotate hint. A phone in
// landscape gets the full lanes; in portrait a compact fallback with the "Rotate for timeline" hint.
// Screenshots: site/test/shots/timeline-*.png, and the header's view switch in view-switch-{desktop,phone}.png.
// Skips (exit 0) when the wasm is not built or Chrome is not installed. Exit 1 if any check failed or the page logged a console error.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import net from 'node:net';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const SHOTS = path.join(here, 'shots');
fs.mkdirSync(SHOTS, { recursive: true });

if (!fs.existsSync(path.join(web, 'wasm', 'beatscript_bg.wasm'))) { console.log('SKIP timeline-browser: no built module in site/web/wasm'); process.exit(0); }
if (!fs.existsSync(CHROME)) { console.log(`SKIP timeline-browser: no Chrome at ${CHROME}`); process.exit(0); }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const srv = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port), '--web', web, '--csp', 'strict'], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { srv.kill('SIGKILL'); } catch { /* gone */ } });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 80; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

const page = await launch({ width: 1280, height: 800, args: ['--disable-audio-output', '--autoplay-policy=no-user-gesture-required'] });
const A = 'window.__btw.app';
const ready = () => page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()', true);
const frame = () => page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))', true);
const tl = () => page.eval('window.__timeline ? window.__timeline() : null');
const segSizes = () => page.eval(`[...document.getElementById('view-seg').querySelectorAll('button')].map(b=>{ const r=b.getBoundingClientRect(), s=getComputedStyle(b); return [Math.round(r.width*10)/10, Math.round(r.height*10)/10, s.padding, s.fontSize, s.fontWeight, s.borderRadius].join(' ') })`);
const sameSize = (xs) => xs.length === 3 && xs.every((x) => x === xs[0]);
const state = () => page.eval(`(()=>{ const a=${A}; const v=id=>{const e=document.getElementById(id); return e && getComputedStyle(e).display !== 'none' && !e.hidden}; return { text: a.editor.text, cid: a.report && a.report.cid, ed: v('ed'), blk: v('blk'), tl: v('tl'), pressed: ['view-code','view-blocks','view-timeline'].filter(id=>document.getElementById(id).getAttribute('aria-pressed')==='true') }; })()`);

await page.goto(`${base}/`);
await ready();
await page.eval("try { localStorage.removeItem('beatscript.editorView') } catch {}; true");

// ---- 1. the switch, and three examples drawn ----
check('the view switch is Code | Blocks | Timeline', await page.eval(`[...document.getElementById('view-seg').querySelectorAll('button')].map(b=>b.textContent).join('|') === 'Code|Blocks|Timeline'`));
{ const z = await segSizes(); check('desktop: Code, Blocks and Timeline are one size and shape (width, height, padding, font, corners)', sameSize(z), JSON.stringify(z)); }
const hdrShot = async (file) => { const c = await page.eval(`(()=>{ const r=document.getElementById('hdr').getBoundingClientRect(); return { x: 0, y: r.y, width: innerWidth, height: r.height } })()`); await page.shot(path.join(SHOTS, file), { clip: c }); };
await hdrShot('view-switch-desktop.png');
for (const ex of ['trance-138', 'vocals', 'arrange-mutations']) {
  await page.eval(`${A}.loadExample(${JSON.stringify(ex)}, { quiet: true })`, true);
  if ((await state()).pressed[0] !== 'view-code') await page.click('#view-code');
  await frame();
  const before = await state();
  await page.click('#view-timeline');
  await frame();
  const s = await state();
  const t = await tl();
  const rep = await page.eval(`(()=>{ const r=${A}.report; return { sections: (r.sections||[]).map(x=>x.name), lanes: r.timeline.lanes.length, blocks: r.timeline.blocks.length, song_bars: r.song_bars } })()`);
  const drawn = t.lanes.reduce((n, l) => n + l.blocks.length, 0);
  check(`${ex}: Timeline is shown, Code and Blocks are hidden, its button is pressed`, s.tl && !s.ed && !s.blk && s.pressed.join() === 'view-timeline', JSON.stringify(s));
  check(`${ex}: the check's sections (${rep.sections.length}) and lanes (${rep.lanes}) are drawn, every block (${rep.blocks})`, JSON.stringify(t.sections) === JSON.stringify(rep.sections) && t.lanes.length === rep.lanes && drawn === rep.blocks, JSON.stringify({ t: t.sections, lanes: t.lanes.length, drawn }));
  check(`${ex}: the drawing is the song (${rep.song_bars} bars)`, t.bars === rep.song_bars);
  check(`${ex}: the text and the CID are the same`, s.text === before.text && s.cid === before.cid);
  check(`${ex}: read-only: no handles, no inputs, nothing draggable`, t.handles === 0 && !(await page.eval(`!!document.querySelector('#tl [contenteditable], #tl button')`)));
  check(`${ex}: desktop has no rotate hint`, !t.hint && t.layout === 'full');
  const dom = await page.eval(`(()=>({ lanes: document.querySelectorAll('#tl .tl-lane').length, blocks: document.querySelectorAll('#tl .tl-blk').length, secs: document.querySelectorAll('#tl .tl-sec').length }))()`);
  check(`${ex}: the DOM has the lanes (${dom.lanes}), blocks (${dom.blocks}) and section bands (${dom.secs})`, dom.lanes === rep.lanes && dom.blocks === rep.blocks && dom.secs === rep.sections.length);
  if (ex === 'trance-138') await page.shot(path.join(SHOTS, 'timeline-desktop.png'));
}

// ---- 2. remembered across a reload ----
await page.goto(`${base}/`);
await ready();
await page.waitFor('window.__timeline && window.__timeline().shown', 8000).catch(() => {});
check('Timeline is remembered across a reload', (await tl()).shown && (await state()).pressed.join() === 'view-timeline');

// ---- 3. the playhead follows the running program ----
await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
await frame();
check('nothing playing: no playhead', (await tl()).playhead == null && await page.eval(`document.querySelector('#tl .tl-ph').hidden`));
await page.click('#btn-play');
const appeared = await page.waitFor('window.__timeline().playhead != null', 15000).then(() => true, () => false);
check('playing: the playhead appears', appeared);
if (appeared) {
  const p1 = (await tl()).playhead;
  await sleep(2500);
  const p2 = (await tl()).playhead;
  check(`the playhead moves with the song (${p1.toFixed(2)} → ${p2.toFixed(2)} bars)`, p2 > p1, `${p1} ${p2}`);
  const lit = await page.eval(`(()=>{ const e=document.querySelector('#tl .tl-sec.now'); return e ? e.textContent : null })()`);
  check(`the section under the playhead is lit (${lit})`, lit === 'intro');
  const x = await page.eval(`(()=>{ const ph=document.querySelector('#tl .tl-ph'); const r=ph.getBoundingClientRect(); const s=document.querySelector('#tl .tl-sec[data-i="0"]').getBoundingClientRect(); return { ph: r.x, a: s.x, b: s.x + s.width, vis: !ph.hidden } })()`);
  check('the playhead is drawn inside its section', x.vis && x.ph >= x.a - 2 && x.ph <= x.b + 2, JSON.stringify(x));
  await page.shot(path.join(SHOTS, 'timeline-playing.png'));
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  const gone = await page.waitFor('window.__timeline().playhead == null', 5000).then(() => true, () => false);
  check('stopped: the playhead leaves', gone);
}

// ---- 4. a text that does not check keeps the last good drawing, with a note ----
const good = (await tl()).lanes.length;
await page.eval(`(()=>{ const a=${A}; a.editor.setText ? a.editor.setText(a.editor.text + '\\ndeck Q: nonsense ((') : null; a.runCheckNow(); return true })()`);
await frame();
const bad = await tl();
check(`a broken text keeps the last good drawing (${bad.lanes.length} lanes) and says so`, bad.lanes.length === good && /does not check/.test(bad.note), JSON.stringify({ note: bad.note, lanes: bad.lanes.length }));
await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
await frame();
check('a good text again: the note goes', (await tl()).note === '');

const errs = page.errors();
check('no console errors on desktop', errs.length === 0, JSON.stringify(errs.slice(0, 3)));

// ---- 5. a phone: landscape gets the lanes; portrait the compact fallback with the hint ----
await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
await page.cdp('Emulation.setEmitTouchEventsForMouse', { enabled: true, configuration: 'mobile' });
for (const [w, hgt, name] of [[915, 412, 'phone-landscape'], [412, 915, 'phone-portrait']]) {
  await page.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: hgt, deviceScaleFactor: 2, mobile: true, screenOrientation: w > hgt ? { type: 'landscapePrimary', angle: 90 } : { type: 'portraitPrimary', angle: 0 } });
  await page.goto(`${base}/?view=timeline`);
  await ready();
  await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
  await page.waitFor('window.__timeline && window.__timeline().shown', 8000).catch(() => {});
  await frame();
  const coarse = await page.eval(`matchMedia('(pointer: coarse)').matches`);
  const t = await tl();
  const overflow = await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth');
  if (w > hgt) check(`${name}: the full lanes, no hint (coarse pointer: ${coarse})`, t.layout === 'full' && !t.hint && t.lanes.length > 0, JSON.stringify({ layout: t.layout, hint: t.hint }));
  else {
    check(`${name}: the compact fallback with the hint (coarse pointer: ${coarse})`, t.layout === 'compact' && t.hint && t.lanes.length > 0, JSON.stringify({ layout: t.layout, hint: t.hint }));
    check(`${name}: the hint reads "Rotate for timeline"`, await page.eval(`document.querySelector('#tl .tl-hint').textContent.includes('Rotate for timeline')`));
  }
  check(`${name}: the page does not scroll sideways`, !overflow);
  { const z = await segSizes(); check(`${name}: Code, Blocks and Timeline are one size and shape`, sameSize(z), JSON.stringify(z)); }
  if (w < hgt) await hdrShot('view-switch-phone.png');
  check(`${name}: Follow is on screen`, await page.eval(`(()=>{ const f=[...document.querySelectorAll('.hdr button')].find(b=>/follow/i.test(b.textContent)||/follow/i.test(b.title||'')); if (!f) return false; const r=f.getBoundingClientRect(); return r.width > 0 && r.right <= innerWidth + 1 })()`));
  check(`${name}: the Timeline button is on screen`, await page.eval(`(()=>{ const r=document.getElementById('view-timeline').getBoundingClientRect(); return r.width > 0 && r.right <= innerWidth + 1 })()`));
  await page.shot(path.join(SHOTS, `timeline-${name}.png`));
}

const errs2 = page.errors();
check('no console errors', errs2.length === 0, JSON.stringify(errs2.slice(0, 3)));
await page.close();
console.log(failed ? `timeline-browser: ${failed} FAILED` : 'timeline-browser: all ok');
process.exit(failed ? 1 : 0);
