#!/usr/bin/env node
// timeline-browser.mjs: the read-only Timeline view (js/timeline.js) in headless Chrome, against mock-server.mjs with the real wasm.
//
//   node site/test/timeline-browser.mjs        (the mock serves the site's own CSP, style-src 'self': a style="" is a console error)
//
// Checks: the header's view switch has Timeline beside Code and Blocks, the three one size and shape; Timeline hides the code editor and Blocks, draws the
// engine's view (beatscript_timeline_view: the same bytes for the program's canonical text, its sha256 printed) with the check's
// sections and lanes and every block (three examples), its ruler at the engine's step, keeps the text and the CID, and has no
// editing handle; it is remembered across a reload; a playhead appears when the program plays and moves with it, inside its
// section, and leaves when it stops; on the engine a tap does not seek; on a render of the program a still tap seeks to the
// start of the tapped bar (forward and back), playing and paused, and the header and the playhead read that bar; a swipe, a tap
// on a label or under the last lane does not; on the engine a tap says what would seek, with a Use render button. A song whose
// tempo moves (examples/beatscript/tempo.beatscript, CC0): a tap on bar N reads bar N in the header and on the playhead, playing
// and paused, and the render is as long as the check says. A program that uses a stored program's section (`use <cid>.drop`)
// draws. Stopped, the transport's tempo is the loaded program's (the engine's one tempo), none for one whose tempo moves, never
// the last one that played. In Code view, Play builds no Timeline on the page's thread (the clock is made in a Worker) and the
// render's playhead is the engine clock's bar. A text that does not check clears the drawing and says why in words. Desktop has no rotate hint. A phone in landscape
// gets the full labels over thin lanes; in portrait a compact fallback with the "Rotate for timeline" hint; under a coarse
// pointer the header's view switch and Follow are 44 px.
// Screenshots: site/test/shots/timeline-*.png, and the header's view switch in view-switch-{desktop,phone}.png.
// Skips (exit 0) when the wasm is not built or Chrome is not installed. Exit 1 if any check failed or the page logged a console error.

import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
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
// where bar `bar` (from 0) is on screen in the first lane, scrolled into view first
const barPoint = (bar) => page.eval(`(()=>{ const t=window.__timeline(), sc=document.querySelector('#tl .tl-scroll'), g=document.querySelector('#tl .tl-grid'), lane=document.querySelector('#tl .tl-lane .tl-track') || document.querySelector('#tl .tl-head .tl-track'); const lw=parseFloat(getComputedStyle(g).getPropertyValue('--tl-label'))||120; const want=${bar}*t.px; if (want < sc.scrollLeft || want > sc.scrollLeft + sc.clientWidth - lw - 10) sc.scrollLeft = Math.max(0, want - 40); const gr=g.getBoundingClientRect(), lr=lane.getBoundingClientRect(); return { x: gr.left + lw + want, y: lr.top + lr.height / 2 } })()`);
const press = async (x, y, x2 = x, y2 = y) => {
  await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  if (x2 !== x || y2 !== y) for (let i = 1; i <= 4; i++) await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: x + ((x2 - x) * i) / 4, y: y + ((y2 - y) * i) / 4, button: 'left', buttons: 1 });
  await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: x2, y: y2, button: 'left', clickCount: 1 });
};
const tapBar = async (bar) => { await sleep(50); const p = await barPoint(bar); await press(p.x, p.y); };
const swipe = async (bar, dx) => { const p = await barPoint(bar); await press(p.x, p.y, p.x + dx, p.y); };
const tapLabel = async () => { const r = await page.rect('#tl .tl-lane .tl-lab'); if (r) await press(r.x + r.w / 2, r.y + r.h / 2); };
// under the last lane, where nothing is drawn (the grid's padding, or the scroller's empty space)
const tapBelow = async (bar) => { const p = await barPoint(bar); const y = await page.eval(`(()=>{ const ls=[...document.querySelectorAll('#tl .tl-lane')]; const sc=document.querySelector('#tl .tl-scroll').getBoundingClientRect(); const last=ls.at(-1).getBoundingClientRect(); return Math.min(sc.bottom - 2, last.bottom + 8) })()`); await press(p.x, y); };
const header = () => page.eval(`document.getElementById('h-bar').textContent`);
// the corner's two lines (the song's bars over its time, on the ruler's row): each whole, never cut to an ellipsis
const cornerFit = () => page.eval(`(()=>{ const c=document.querySelector('#tl .tl-corner'), t=document.querySelector('#tl .tl-time'); if (!c || !t) return { ok: false }; const fit=(e)=>e.scrollWidth <= e.clientWidth + 1; return { ok: fit(c) && fit(t) && /^\\d+ bars$/.test(c.firstChild.textContent) && /^\\d+:\\d\\d$/.test(t.textContent), text: c.textContent, bars: [c.scrollWidth, c.clientWidth], time: [t.scrollWidth, t.clientWidth] } })()`);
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
  const rep = await page.eval(`(()=>{ const r=${A}.report; return { sections: (r.sections||[]).map(x=>x.name), lanes: r.timeline.lanes.length, blocks: r.timeline.blocks.length, song_bars: r.song_bars, canonical: r.canonical, cid: r.cid } })()`);
  const drawn = t.lanes.reduce((n, l) => n + l.blocks.length, 0);
  check(`${ex}: Timeline is shown, Code and Blocks are hidden, its button is pressed`, s.tl && !s.ed && !s.blk && s.pressed.join() === 'view-timeline', JSON.stringify(s));
  check(`${ex}: the check's sections (${rep.sections.length}) and lanes (${rep.lanes}) are drawn, every block (${rep.blocks})`, JSON.stringify(t.sections) === JSON.stringify(rep.sections) && t.lanes.length === rep.lanes && drawn === rep.blocks, JSON.stringify({ t: t.sections, lanes: t.lanes.length, drawn }));
  check(`${ex}: the drawing is the song (${rep.song_bars} bars; it draws ${t.bars})`, t.songBars === rep.song_bars && t.bars >= rep.song_bars);
  // the drawing is the engine's view of the text, the same bytes as the view of its canonical text (a function of the CID)
  const again = await page.eval(`${A}.beatscript.timelineView(${JSON.stringify(rep.canonical)})`);
  check(`${ex}: the view is the module's, of the program's CID (${t.cid === rep.cid}), the same bytes from its canonical text`, typeof t.json === 'string' && t.json === again && t.cid === rep.cid);
  console.log(`       view sha256 ${ex} ${createHash('sha256').update(t.json, 'utf8').digest('hex')} (${Buffer.byteLength(t.json)} B)`);
  const v = JSON.parse(t.json);
  check(`${ex}: the lanes are the view's, with its labels`, JSON.stringify(t.lanes.map((l) => l.label)) === JSON.stringify(v.lanes.map((l) => l.label)));
  // the ruler: labels every `step` bars, the step the engine's for this bar width, bars from 1
  const ru = await page.eval(`(()=>{ const ts=[...document.querySelectorAll('#tl .tl-tick')]; return { n: ts.length, first: ts[0] && ts[0].textContent, second: ts[1] && ts[1].textContent, step: ${A}.beatscript.rulerStep(window.__timeline().px) } })()`);
  check(`${ex}: the ruler labels every ${t.step} bars (the engine's step at ${t.px.toFixed(1)} px a bar), from bar 1`, ru.step === t.step && ru.n === Math.floor(t.bars / t.step) + 1 && ru.first === '1' && (t.bars <= t.step || ru.second === String(t.step + 1)), JSON.stringify(ru));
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
  // the engine cannot start from a bar: a tap there is nothing (no seek, the playhead goes on)
  const before = await tl();
  check('on the engine the lanes do not seek (no pointer)', before.seekable === false && (await page.eval(`document.getElementById('tl').dataset.seek`)) === 'off');
  await tapBar(Math.min(before.bars - 1, 12.5));
  await sleep(400);
  const after = await tl();
  check(`on the engine a tap seeks nothing (seeks ${after.seeks}, playhead ${before.playhead.toFixed(2)} → ${after.playhead.toFixed(2)})`, after.seeks === 0 && after.playhead >= before.playhead && after.playhead < before.playhead + 2);
  const hint = await page.eval(`(()=>{ const b=document.getElementById('banner'); return { shown: !b.hidden, text: b.textContent, buttons: [...b.querySelectorAll('button')].map(x=>x.textContent) } })()`);
  check(`on the engine a tap says what would seek, with a button for it ("${after.seekHint}")`, hint.shown && /needs the Render source/.test(hint.text) && hint.buttons.includes('Use render'), JSON.stringify(hint));
  await page.shot(path.join(SHOTS, 'timeline-seek-hint.png'));
  await page.eval(`[...document.querySelectorAll('#banner button')].find(b=>b.textContent==='Not now').click()`);
  const x = await page.eval(`(()=>{ const ph=document.querySelector('#tl .tl-ph'); const r=ph.getBoundingClientRect(); const s=document.querySelector('#tl .tl-sec[data-i="0"]').getBoundingClientRect(); return { ph: r.x, a: s.x, b: s.x + s.width, vis: !ph.hidden } })()`);
  check('the playhead is drawn inside its section', x.vis && x.ph >= x.a - 2 && x.ph <= x.b + 2, JSON.stringify(x));
  await page.shot(path.join(SHOTS, 'timeline-playing.png'));
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  const gone = await page.waitFor('window.__timeline().playhead == null', 5000).then(() => true, () => false);
  check('stopped: the playhead leaves', gone);
}

// ---- 3b. a render of the program: a still tap seeks to the start of the tapped bar; a swipe or a label does not ----
{
  // 16 bars at 120 (a bar is 2 s): verse 4, chorus 4, twice (render-source.mjs's song)
  const DRUMS = 'let four = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\nlet backs = ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~\nlet offs = ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~\n';
  const SONG = `#! name: timeline seek\ntempo 120\nkey am\n${DRUMS}section verse 4 bars {\n  deck A: kick four | hihat offs\n  deck B: melody a4 ~ c5 ~ e5 ~ c5 ~ a4 ~ g4 ~ a4 ~ ~ ~\n}\nsection chorus 4 bars {\n  deck A: kick four | snare backs | hihat offs\n}\narrange verse chorus verse chorus\n`;
  await page.eval(`(()=>{ const a=${A}; if (a.sourcePref !== 'render') a.setSourcePref('render'); a.setProgram(${JSON.stringify(SONG)}, { name: 'timeline seek', quiet: true, keepHash: true }); return true })()`);
  await frame();
  await page.click('#btn-play');
  const playing = await page.waitFor(`(()=>{ const p=${A}.player; return !!(p && p.kind === 'render' && p.state === 'playing') })()`, 90000).then(() => true, () => false);
  check('the render source plays the program', playing);
  if (playing) {
    await page.waitFor('window.__timeline().seekable && window.__timeline().playhead != null', 5000).catch(() => {});
    const t0 = await tl();
    check('a render of the drawn program: the lanes seek (a pointer over them)', t0.seekable === true && (await page.eval(`document.getElementById('tl').dataset.seek`)) === 'on');
    const where = () => page.eval(`(()=>{ const p=${A}.player, e=document.querySelector('#tl .tl-sec.now'); return { t: p.mediaTime(), epoch: p.epoch, head: window.__timeline().playhead, seeks: window.__timeline().seeks, lit: e ? Number(e.dataset.i) : -1 } })()`);
    // forward, into the third play (verse again, bars 9-12): bar 10.4 is bar 10's start, 20 s
    await tapBar(10.4);
    await sleep(800);
    let w = await where();
    check(`a tap at bar 11.4 (from 1) seeks the render to bar 11's start: ${w.t.toFixed(2)} s, playhead ${w.head && w.head.toFixed(2)}, section ${w.lit}`, w.seeks === 1 && w.t >= 20 && w.t < 22 && w.head >= 10 && w.head < 11.5 && w.lit === 2, JSON.stringify(w));
    check(`the header reads the tapped bar (${await header()})`, /^bar 11\//.test(await header()));
    await page.shot(path.join(SHOTS, 'timeline-seek.png'));
    // paused: the playhead and the header go to the tapped bar and stay there
    await page.eval(`${A}.player.pause()`);
    await sleep(300);
    await tapBar(13.6);
    await sleep(700);
    w = await where();
    const hp = await header();
    const fl = (await tl()).flash;
    check(`paused, a tap at bar 14 goes there: ${w.t.toFixed(2)} s, playhead ${w.head && w.head.toFixed(2)}, header "${hp}", "${fl}"`, w.seeks === 2 && w.t >= 26 && w.t < 28 && w.head >= 13 && w.head < 13.01 && /^bar 14\//.test(hp) && /^bar 14/.test(fl || ''), JSON.stringify({ w, hp, fl }));
    await page.shot(path.join(SHOTS, 'timeline-seek-paused.png'));
    await page.eval(`${A}.player.resume()`);
    await sleep(400);
    // back, to bar 2 (1.5 is bar 1's start, 2 s): a fresh run that catches up
    await tapBar(1.5);
    await sleep(900);
    w = await where();
    check(`a tap back at bar 2.5 seeks to bar 2's start (${w.t.toFixed(2)} s, epoch ${w.epoch}, playhead ${w.head && w.head.toFixed(2)})`, w.seeks === 3 && w.t >= 2 && w.t < 4 && w.epoch >= 1 && w.head >= 1 && w.head < 2.5, JSON.stringify(w));
    // a swipe is not a tap, nor is a press on a lane's label, nor one under the last lane
    await swipe(6.5, 120);
    await tapLabel();
    await tapBelow(8.5);
    await sleep(300);
    w = await where();
    check(`a swipe, a tap on a label and one under the last lane seek nothing (seeks ${w.seeks})`, w.seeks === 3);
  }
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  await page.eval(`(()=>{ const a=${A}; if (a.sourcePref !== 'auto') a.setSourcePref(a.sourcePref); return true })()`);
  await page.waitFor('window.__timeline().playhead == null', 5000).catch(() => {});
}

// ---- 3c. a song whose tempo moves (a curve, section tempos): a tap on bar N is bar N, playing and paused ----
{
  const TEMPO = fs.readFileSync(path.join(here, '..', '..', 'examples', 'beatscript', 'tempo.beatscript'), 'utf8');
  await page.eval(`(()=>{ const a=${A}; if (a.sourcePref !== 'render') a.setSourcePref('render'); a.setProgram(${JSON.stringify(TEMPO)}, { name: 'tempo', quiet: true, keepHash: true }); return true })()`);
  await frame();
  await page.click('#btn-play');
  const playing = await page.waitFor(`(()=>{ const p=${A}.player; return !!(p && p.kind === 'render' && p.state === 'playing') })()`, 120000).then(() => true, () => false);
  check('tempo curve: the render source plays it', playing);
  if (playing) {
    const len = await page.eval(`({ dur: ${A}.player.duration, check: ${A}.report.seconds, view: window.__timeline().seconds })`);
    check(`tempo curve: the render is as long as the check says (${len.dur.toFixed(2)} s, the check's ${len.check} s, the Timeline's ${len.view} s)`, Math.abs(len.dur - len.check) < 0.01 && Math.abs(len.view - len.check) < 0.01, JSON.stringify(len));
    for (const [bar, paused] of [[12, false], [24, false], [36, false], [30, true], [6, true]]) {
      if (paused) { await page.eval(`${A}.player.state === 'playing' && ${A}.player.pause()`); await sleep(250); }
      const n = (await tl()).seeks;
      await tapBar(bar + 0.4);
      await sleep(paused ? 700 : 900);
      const t = await tl();
      const hb = await header();
      const at = await page.eval(`${A}.player.mediaTime()`);
      const want = await page.eval(`${A}.beatscript.barSeconds(${A}.editor.text, ${bar})`);
      const ok = t.seeks === n + 1 && new RegExp(`^bar ${bar + 1}/`).test(hb) && t.playhead >= bar && t.playhead < bar + (paused ? 0.01 : 1) && at >= want && at < want + (paused ? 0.05 : 2.5);
      check(`tempo curve, ${paused ? 'paused' : 'playing'}: a tap on bar ${bar + 1} reads "${hb}", playhead ${t.playhead == null ? '-' : t.playhead.toFixed(2)}, ${at.toFixed(3)} s (bar ${bar + 1} starts at ${want.toFixed(3)} s)`, ok, JSON.stringify({ seeks: t.seeks, n }));
      if (bar === 30) await page.shot(path.join(SHOTS, 'timeline-tempo-paused.png'));
    }
  }
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  await page.eval(`(()=>{ const a=${A}; if (a.sourcePref !== 'auto') a.setSourcePref(a.sourcePref); return true })()`);
  await page.waitFor('window.__timeline().playhead == null', 5000).catch(() => {});
}

// ---- 3d. a program that uses a stored program's section (use <cid>.<section>) draws ----
{
  const ex = await page.eval(`(async()=>{ const a=${A}; await a.loadExample('trance-138', { quiet: true }); const r=a.report; return { cid: r.cid, section: r.sections[r.sections.length - 1].name } })()`, true);
  const USES = `#! beatscript 2\ntempo 138\nkey am\n\nuse ${ex.cid}.${ex.section} as hook\n\nsection intro 8 bars {\n  deck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n}\n\narrange {\n  intro hook\n  intro hook\n}\n`;
  await page.eval(`${A}.setProgram(${JSON.stringify(USES)}, { name: 'uses', quiet: true, keepHash: true })`, true);
  const drew = await page.waitFor(`(()=>{ const t=window.__timeline(); return t.bars > 0 && t.sections.includes('hook') })()`, 10000).then(() => true, () => false);
  const t = await tl();
  check(`a program that uses ${ex.cid.slice(0, 10)}….${ex.section} draws: sections ${JSON.stringify(t.sections)}, ${t.lanes.length} lanes, ${t.bars} bars, note "${t.note}"`, drew && t.note === '' && t.lanes.length > 0, JSON.stringify({ note: t.note }));
  await page.shot(path.join(SHOTS, 'timeline-uses-cid.png'));
}

// ---- 3e. stopped, the transport's tempo is the program loaded (the engine's one tempo), never the last one that played ----
{
  const bpm = () => page.eval(`document.getElementById('t-bpm').textContent`);
  await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
  await frame();
  await page.click('#btn-play');
  const heard = await page.waitFor(`${A}.isPlaying() && document.getElementById('t-bpm').textContent === '138 bpm'`, 15000).then(() => true, () => false);
  check(`playing trance-138, the tempo is the runtime's ("${await bpm()}")`, heard);
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  await page.waitFor('window.__timeline().playhead == null', 5000).catch(() => {});
  const NINETY = '#! beatscript 2\n#! name: ninety\ntempo 90\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n';
  await page.eval(`(()=>{ ${A}.setProgram(${JSON.stringify(NINETY)}, { name: 'ninety', quiet: true, keepHash: true }); return true })()`);
  const ninety = await page.waitFor(`document.getElementById('t-bpm').textContent === '90 bpm'`, 8000).then(() => true, () => false);
  check(`stopped, another program loaded: the tempo is its own ("${await bpm()}"), not the one that played`, ninety);
  const MOVES = fs.readFileSync(path.join(here, '..', '..', 'examples', 'beatscript', 'tempo.beatscript'), 'utf8');
  await page.eval(`(()=>{ ${A}.setProgram(${JSON.stringify(MOVES)}, { name: 'tempo', quiet: true, keepHash: true }); return true })()`);
  await page.waitFor(`(()=>{ const a=${A}; return a.reportText === a.editor.text && (!a.clockFor || !!a.clockFor(a.reportText)) })()`, 8000).catch(() => {});
  await frame();
  const moves = await page.eval(`(()=>{ const a=${A}; return { shown: document.getElementById('t-bpm').textContent, tempo: a.clockFor && a.clockFor(a.reportText) ? a.clockFor(a.reportText).tempo() : 'no clock', view: window.__timeline() && window.__timeline().json && JSON.parse(window.__timeline().json).tempo } })()`);
  check(`stopped, a program whose tempo moves: no one tempo, as the view says ("${moves.shown}", the engine's ${moves.tempo}, the view's ${moves.view})`, moves.shown === '' && moves.tempo === null && moves.view === null, JSON.stringify(moves));
}

// ---- 3f. Code view: pressing Play checks nothing on the page's thread (the clock is made in a Worker); the render plays on the engine's clock ----
{
  await page.click('#view-code');
  await frame();
  await page.eval(`(()=>{ const a=${A}, bs=a.beatscript; a.__tlBuilt = 0; if (!bs.__counted) { const f=bs.newTimeline; bs.newTimeline=(t)=>{ a.__tlBuilt++; return f(t); }; bs.__counted = true; } if (a.sourcePref !== 'render') a.setSourcePref('render'); return true })()`);
  // two tempos (a section's own), a text this page has not drawn: no Timeline of it is kept
  const TWO = '#! beatscript 2\n#! name: two tempos in code\ntempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~ | hihat ~ x ~ x\n}\narrange verse ballad\n';
  await page.eval(`(()=>{ ${A}.setProgram(${JSON.stringify(TWO)}, { name: 'two tempos in code', quiet: true, keepHash: true }); return true })()`);
  await frame();
  const cleared = await page.eval(`${A}.__tlBuilt = 0`);
  await page.click('#btn-play');
  const playing = await page.waitFor(`(()=>{ const p=${A}.player; return !!(p && p.kind === 'render' && p.state === 'playing') })()`, 60000).then(() => true, () => false);
  check('Code view: the render source plays the program', playing);
  if (playing) {
    await sleep(600);
    const r = await page.eval(`(()=>{ const a=${A}, p=a.player; const t=p.mediaTime(); const built=a.__tlBuilt; const tl=a.beatscript.newTimeline(a.editor.text); try { const k=tl.clock(); return { built, clock: !!p.clock, t, mine: p.clock && p.clock.runBar(t), engine: k.runBar(t), at10: [p.clock && p.clock.runBar(10), k.runBar(10)], dur: [p.duration, k.runSeconds(8)] } } finally { tl.free() } })()`);
    check(`Code view: Play built no Timeline on the page's thread (${r.built} built), and the render has the engine's clock`, cleared === 0 && r.built === 0 && r.clock, JSON.stringify(r));
    check(`Code view: the render's playhead is the engine clock's bar (${r.mine && r.mine.toFixed(4)} at ${r.t.toFixed(2)} s; at 10 s ${r.at10.join(' = ')}; ${r.dur.join(' = ')} s long)`, r.mine === r.engine && r.at10[0] === r.at10[1] && r.at10[0] === 4.5 && Math.abs(r.dur[0] - r.dur[1]) < 0.01, JSON.stringify(r));
  }
  await page.key('Escape');
  await page.eval(`${A}.stop && ${A}.stop()`);
  await page.eval(`(()=>{ const a=${A}; if (a.sourcePref !== 'auto') a.setSourcePref(a.sourcePref); return true })()`);
  await page.click('#view-timeline');
  await page.waitFor('window.__timeline && window.__timeline().shown', 8000).catch(() => {});
}

// ---- 4. a text that does not check clears the drawing and says why, in words ----
await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
await frame();
await page.eval(`(()=>{ const a=${A}; a.editor.setText ? a.editor.setText(a.editor.text + '\\ndeck Q: nonsense ((') : null; a.runCheckNow(); return true })()`);
await frame();
const bad = await tl();
const badDom = await page.eval(`document.querySelectorAll('#tl .tl-lane').length`);
check(`a broken text draws nothing of the last program (${bad.lanes.length} lanes, ${badDom} in the DOM) and says why: "${bad.note}"`, bad.lanes.length === 0 && badDom === 0 && bad.json == null && /check yet/.test(bad.note) && !/\d+:\d+/.test(bad.note), JSON.stringify({ note: bad.note, lanes: bad.lanes.length }));
await page.shot(path.join(SHOTS, 'timeline-refused.png'));
await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
await frame();
check('a good text again: the note goes', (await tl()).note === '');
{
  const DEEP = fs.readFileSync(path.join(here, '..', '..', 'examples', 'beatscript', 'deep-house-60.beatscript'), 'utf8');
  await page.eval(`(()=>{ ${A}.setProgram(${JSON.stringify(DEEP)}, { name: 'deep-house-60', quiet: true, keepHash: true }); return true })()`);
}
await page.waitFor(`document.querySelector('#tl .tl-time') && /:/.test(document.querySelector('#tl .tl-time').textContent)`, 8000).catch(() => {});
{ const c = await cornerFit(); check(`desktop: the corner says the song's bars and time whole, on two lines ("${c.text}")`, c.ok, JSON.stringify(c)); }
await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
await frame();

const errs = page.errors();
check('no console errors on desktop', errs.length === 0, JSON.stringify(errs.slice(0, 3)));

// ---- 5. a phone: landscape gets the lanes; portrait the compact fallback with the hint ----
await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
await page.cdp('Emulation.setEmitTouchEventsForMouse', { enabled: true, configuration: 'mobile' });
for (const [w, hgt, name] of [[915, 412, 'phone-landscape'], [844, 390, 'phone-landscape-844'], [412, 915, 'phone-portrait']]) {
  await page.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: hgt, deviceScaleFactor: 2, mobile: true, screenOrientation: w > hgt ? { type: 'landscapePrimary', angle: 90 } : { type: 'portraitPrimary', angle: 0 } });
  await page.goto(`${base}/?view=timeline`);
  await ready();
  await page.eval(`${A}.loadExample('trance-138', { quiet: true })`, true);
  await page.waitFor('window.__timeline && window.__timeline().shown', 8000).catch(() => {});
  await frame();
  const coarse = await page.eval(`matchMedia('(pointer: coarse)').matches`);
  const t = await tl();
  const overflow = await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth');
  if (w > hgt) {
    check(`${name}: the full labels over thin lanes, no hint (coarse pointer: ${coarse})`, t.layout === 'short' && !t.hint && t.lanes.length > 0, JSON.stringify({ layout: t.layout, hint: t.hint }));
    const vis = await page.eval(`(()=>{ const sc=document.querySelector('#tl .tl-scroll').getBoundingClientRect(); return [...document.querySelectorAll('#tl .tl-lane')].filter(l=>{ const r=l.getBoundingClientRect(); return r.top >= sc.top - 1 && r.bottom <= sc.bottom + 1 }).length + '/' + document.querySelectorAll('#tl .tl-lane').length })()`);
    console.log(`       ${name}: ${vis} lanes in view`);
    // the header folds back to one row on a phone on its side, so the lanes get the height (two rows were 77 px at 844 x 390,
    // and the Timeline 173 px of 390)
    const hgts = await page.eval(`({ hdr: Math.round(document.querySelector('.hdr').getBoundingClientRect().height), tl: Math.round(document.querySelector('#tl .tl-scroll').getBoundingClientRect().height), screen: innerHeight })`);
    check(`${name}: the header is one row (${hgts.hdr} px) and the Timeline has over half the screen (${hgts.tl} of ${hgts.screen} px, ${vis} lanes)`, hgts.hdr <= 50 && hgts.tl > hgts.screen / 2, JSON.stringify({ ...hgts, vis }));
  }
  else {
    check(`${name}: the compact fallback with the hint (coarse pointer: ${coarse})`, t.layout === 'compact' && t.hint && t.lanes.length > 0, JSON.stringify({ layout: t.layout, hint: t.hint }));
    check(`${name}: the hint reads "Rotate for timeline"`, await page.eval(`document.querySelector('#tl .tl-hint').textContent.includes('Rotate for timeline')`));
  }
  check(`${name}: the page does not scroll sideways`, !overflow);
  { const z = await segSizes(); check(`${name}: Code, Blocks and Timeline are one size and shape`, sameSize(z), JSON.stringify(z)); }
  { const hs = await page.eval(`['view-code','view-blocks','view-timeline','btn-follow'].map(id=>{ const e=document.getElementById(id); return e && !e.hidden ? Math.round(e.getBoundingClientRect().height) : 44 })`); check(`${name}: the view switch and Follow are 44 px under a coarse pointer (${hs.join(', ')})`, !coarse || hs.every((x) => x >= 44), JSON.stringify(hs)); }
  // the transport's targets and the logo's link are a finger's size too (those on screen: a phone's sheet holds the rest)
  { const ts = await page.eval(`['#btn-play','#btn-sound','#level','#btn-decks','#btn-feedback','.top .brand'].map(q=>{ const e=document.querySelector(q); const r=e && e.getBoundingClientRect(); return r && r.width > 0 && r.height > 0 ? [q, Math.round(r.width), Math.round(r.height)] : null }).filter(Boolean)`); check(`${name}: the transport's buttons, the level and the logo are 44 px targets under a coarse pointer (${ts.map((x) => x.join(' ')).join(', ')})`, !coarse || (ts.length >= 3 && ts.every(([q, wd, ht]) => ht >= 44 && (q === '.top .brand' || q === '#level' || wd >= 44))), JSON.stringify(ts)); }
  { const c = await cornerFit(); check(`${name}: the corner says the song's bars and time whole ("${c.text}")`, c.ok, JSON.stringify(c)); }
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
