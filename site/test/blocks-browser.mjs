#!/usr/bin/env node
// blocks-browser.mjs: the Code | Blocks toggle (js/blocks.js) in headless Chrome, against mock-server.mjs with the real wasm.
//
//   node site/test/blocks-browser.mjs [--stub] [--strict-csp]
//
// --stub         the page uses the workspace's stand-in (?blocks=stub, site/web/blocks/stub/) even when the package is built
// --strict-csp   the mock server sends the tightest policy the page lives with (mock-server.mjs STRICT_CSP)
//
// Checks: a toggle keeps the text and the CID on three examples (both ways) and the view is remembered across a reload;
// a part dropped among the statements does not snap (the text and the CID stay), while a statement dropped among the
// statements does; a tap on a grid step changes the program's text by that step and Cmd/Ctrl+Enter in the Blocks view
// plays it; a touch tap does the same and a pinch zooms; a field edit (the tempo) writes the text; a program loaded the
// way an MCP eval loads one is shown at once; a check error is drawn on its piece; a def's $names and parameters are drawn in the
// variable colour, and a line's target (master:, deck A:) is a label, both with the CID unchanged; in a focus a click or a touch tap on
// the ✕ steps back out as Escape does; Format is the code editor's own (in Code, gone in Blocks).
// Screenshots: site/test/shots/blocks-*.png.
// Skips (exit 0) when the wasm is not built or Chrome is not installed (CHROME=/usr/bin/google-chrome on Linux). Exit 1 if any
// check failed or the page logged a console error.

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
const flag = (k) => process.argv.includes(`--${k}`);
const STUB = flag('stub') || !fs.existsSync(path.join(web, 'blocks', 'pkg', 'beatscript_blocks.js'));
const QS = STUB ? '?blocks=stub' : '';

if (!fs.existsSync(path.join(web, 'wasm', 'beatscript_bg.wasm'))) { console.log('SKIP blocks-browser: no built module in site/web/wasm'); process.exit(0); }
if (!fs.existsSync(CHROME)) { console.log(`SKIP blocks-browser: no Chrome at ${CHROME}`); process.exit(0); }
console.log(`blocks-browser: workspace = ${STUB ? 'stub (site/web/blocks/stub)' : 'wasm package (site/web/blocks/pkg)'}`);

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const srv = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port), '--web', web, ...(flag('strict-csp') ? ['--csp', 'strict'] : [])], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { srv.kill('SIGKILL'); } catch { /* gone */ } });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 80; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

const page = await launch({ width: 1280, height: 800, args: ['--disable-audio-output', '--autoplay-policy=no-user-gesture-required'] });
const A = 'window.__btw.app';
const ready = () => page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()', true);
const state = () => page.eval(`(()=>{ const a=${A}; const d=a.blocks.debug(); return { text: a.editor.text, cid: a.report && a.report.cid, name: document.getElementById('h-name').textContent, view: d.view, pkg: d.pkg, ops: d.ops.length, wsText: d.text, cam: d.cam, blkHidden: document.getElementById('blk').hidden, edHidden: getComputedStyle(document.getElementById('ed')).display === 'none' }; })()`);
const frame = () => page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))', true);
const ops = () => page.eval(`${A}.blocks.debug().ops`);
const client = (x, y) => page.eval(`${A}.blocks.clientOf(${x}, ${y})`);
const mouse = (type, p, extra = {}) => page.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...extra });
async function tapAt(p) { await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: p.x, y: p.y }); await mouse('mousePressed', p); await mouse('mouseReleased', p); await frame(); }
async function dragFromTo(a, b, steps = 12) {
  await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: a.x, y: a.y });
  await mouse('mousePressed', a);
  for (let i = 1; i <= steps; i++) { await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: a.x + ((b.x - a.x) * i) / steps, y: a.y + ((b.y - a.y) * i) / steps, button: 'left', buttons: 1 }); await sleep(10); }
  await frame();
  await mouse('mouseReleased', b);
  await frame();
}
const touch = (type, pts) => page.cdp('Input.dispatchTouchEvent', { type, touchPoints: pts.map((p, i) => ({ x: p.x, y: p.y, id: p.id ?? i, radiusX: 4, radiusY: 4, force: 1 })) });

await page.goto(`${base}/${QS}`);
await ready();
await page.eval("try { localStorage.removeItem('beatscript.editorView') } catch {}; true");

// ---- 1. a toggle keeps the text and the CID, three examples, both ways ----
for (const ex of ['first-beat', 'matrix-130', 'acid-line']) {
  await page.eval(`${A}.loadExample(${JSON.stringify(ex)}, { quiet: true })`, true);
  if ((await state()).view === 'blocks') await page.click('#view-code');
  await frame();
  const before = await state();
  await page.click('#view-blocks');
  await page.waitFor(`${A}.blocks.debug().ops.length > 0`, 8000).catch(() => {});
  await frame();
  const inB = await state();
  check(`${ex}: Blocks shows pieces (${inB.ops} ops, ${inB.pkg}) and hides the code editor`, inB.view === 'blocks' && inB.ops > 0 && !inB.blkHidden && inB.edHidden);
  check(`${ex}: the CID and the text are the same in Blocks (${String(before.cid).slice(-8)})`, inB.cid === before.cid && inB.text === before.text && inB.wsText === before.text && inB.name === before.name, JSON.stringify({ before: before.cid, after: inB.cid }));
  if (ex === 'first-beat') await page.shot(path.join(SHOTS, 'blocks-desktop.png'));
  await page.click('#view-code');
  await frame();
  const back = await state();
  check(`${ex}: back to Code, the same CID and text`, back.view === 'code' && back.cid === before.cid && back.text === before.text && !back.edHidden && back.blkHidden);
}

// ---- 1b. the toggle is in the hdr row beside follow, so the top bar's examples picker keeps its room at 1280px ----
check('the Code | Blocks toggle is in the hdr row, before follow', await page.eval(`(()=>{ const s=document.getElementById('view-seg'); const f=document.getElementById('btn-follow'); return s.parentElement.id === 'hdr' && s.nextElementSibling === f; })()`));
// (at 1280px the top bar's own tools already hold the picker at its 56px floor, as on main; at 1440px it has its room)
check('the top bar holds no view toggle', await page.eval(`!document.getElementById('top').querySelector('#view-seg')`));
await page.resize(1440, 800);
await frame();
const exW = await page.eval(`Math.round(document.getElementById('examples').getBoundingClientRect().width)`);
check(`at 1440px the examples picker is not squeezed (${exW}px)`, exW >= 140);
await page.resize(1280, 800);
await frame();

// ---- 2. the view is remembered per browser ----
await page.click('#view-blocks');
await page.goto(`${base}/${QS}`);
await ready();
await page.waitFor(`${A}.blocks && ${A}.blocks.debug().ops.length > 0`, 8000).catch(() => {});
check('a reload opens in Blocks (localStorage beatscript.editorView)', (await state()).view === 'blocks' && (await page.eval("localStorage.getItem('beatscript.editorView')")) === 'blocks');

await page.eval(`${A}.loadExample('first-beat', { quiet: true })`, true);
await frame();

// ---- 3. an incompatible drop does not snap; a compatible one does ----
// Pieces are found by their text ops (docs/blocks.md: every op carries piece_id), so the test reads the crate's display
// list and the stub's alike: a press on a piece's label picks the piece up. The page takes the crate's #! header hat out of
// the display list (blocks-mobile-model.js withoutHeader); the stub draws the header lines as plain statements, which stay.
const texts = (list) => list.filter((o) => o.op === 'text');
const grabOf = (t) => ({ x: t.x + 3, y: t.y - Math.max(3, (t.size || 12) * 0.35) });
{
  const s0 = await state();
  const list = await ops();
  const ts = texts(list);
  const part = ts.find((t) => t.text === 'kick');
  const tempo = ts.find((t) => /^tempo\b/.test(t.text));
  const headers = ts.filter((t) => /^#!/.test(t.text)).sort((p, q) => p.y - q.y);
  if (!STUB) {
    check('the #! header lines are not drawn as blocks, and the text still has them', headers.length === 0 && /^#! /m.test(s0.text), `${headers.length} header ops`);
    // where the hat was is background: a drag there pans the camera, and the text does not change
    const area = await page.eval(`${A}.blocks.headerArea`);
    if (area) {
      // the start camera begins below where the hat was: scroll up to it first
      await page.eval(`(()=>{ const b = ${A}.blocks; b.cam = { ...b.cam, y: b.headerArea.y - 20 }; b.draw(); return true; })()`);
      await frame();
      const at = await client(area.x + area.w / 2, area.y + area.h / 2);
      const cam0 = (await state()).cam;
      await dragFromTo(at, { x: at.x + 40, y: at.y + 60 });
      const sp = await state();
      check('a drag where the header was pans the canvas; nothing is picked up', sp.text === s0.text && (sp.cam.x !== cam0.x || sp.cam.y !== cam0.y), JSON.stringify({ cam0, cam: sp.cam }));
      await dragFromTo({ x: at.x + 40, y: at.y + 60 }, at); // back where it was
    } else check('the hidden header has an area', false);
  }
  // the slot between two statements: under the header lines (the stub); with the crate (no header drawn) the program's own
  // statements from its piece boxes, outside the palette: under the tempo for the part, above the first statement for the tempo
  const stmts = STUB ? [] : (await page.eval(`${A}.blocks.debug().pieces`)).filter((p) => p.piece_id > 0 && p.piece_id < 2 ** 30 && ['Setting', 'DeckLine', 'Comment', 'End', 'Let', 'Section'].includes(p.kind)).sort((p, q) => p.rect.y - q.rect.y);
  const slotAfter = (i) => (stmts[i] && stmts[i + 1] ? { x: stmts[i].rect.x + 20, y: stmts[i + 1].rect.y - 2 } : null);
  const ti = stmts.findIndex((p) => p.kind === 'Setting' && /^tempo\b/.test(p.label));
  const lastHeader = headers[headers.length - 1];
  const below = lastHeader && ts.filter((t) => t.y > lastHeader.y + 4).sort((p, q) => p.y - q.y)[0];
  const slotPart = headers.length ? (below ? { x: lastHeader.x + 20, y: (lastHeader.y + below.y) / 2 - 6 } : null) : slotAfter(ti);
  // (the crate meets a place across a stack with the piece's top edge, within 26 units: the press is a few units into the piece)
  const slotTempo = headers.length ? { x: headers[0].x + 4, y: headers[0].y - 24 } : ti > 0 ? { x: stmts[0].rect.x + 4, y: stmts[0].rect.y + 6 } : null;
  check('the pieces are labelled: a part (kick), the tempo, the statements under it', !!(part && tempo && slotPart && slotTempo));
  if (part && slotPart) {
    const from = await client(grabOf(part).x, grabOf(part).y);
    const to = await client(slotPart.x, slotPart.y); // the slot between two statements
    await dragFromTo(from, to);
    const s1 = await state();
    check('a part dropped among the statements does not snap: the text and the CID are unchanged', s1.text === s0.text && s1.cid === s0.cid, s1.text.split('\n').find((l, i) => l !== s0.text.split('\n')[i]));
    check('… and the page says so (the shake)', await page.eval("document.getElementById('blk').classList.contains('blk-rejected')"));
  }
  if (tempo && slotTempo) {
    const from = await client(grabOf(tempo).x, grabOf(tempo).y);
    // above the first header line (the stub), else above the program's first statement (the crate: under the hidden header)
    const to = await client(slotTempo.x, slotTempo.y);
    await dragFromTo(from, to);
    const s2 = await state();
    const lines = (t) => t.split('\n').filter(Boolean).sort().join('\n');
    check('a statement dropped among the statements snaps: the text has it moved', s2.text !== s0.text && lines(s2.text) === lines(s0.text), s2.text.slice(0, 200));
    // Cmd/Ctrl+Z in the Blocks view undoes it
    await page.eval("document.querySelector('.blk-canvas').focus(); true");
    await page.key('z', { ctrl: true });
    await frame();
    const s3 = await state();
    check('Ctrl+Z undoes the move: the CID is back', s3.cid === s0.cid);
  }
}

// ---- 4. a tap on a grid step changes the text, and it plays ----
{
  const s0 = await state();
  const list = await ops();
  const cell = list.find((o) => o.op === 'cell' && o.step === 1 && !o.on);
  check('a grid has a step that is off', !!cell);
  if (cell) {
    await tapAt(await client(cell.x + cell.w / 2, cell.y + cell.h / 2));
    const s1 = await state();
    const changed = s1.text.split('\n').filter((l, i) => l !== s0.text.split('\n')[i]);
    check('a tap on step 2 changes one line of the text, and its CID', changed.length === 1 && s1.cid && s1.cid !== s0.cid, JSON.stringify(changed));
    check('… the step is on in the grid', (await ops()).some((o) => o.op === 'cell' && o.piece_id === cell.piece_id && o.step === 1 && o.on));
    await page.eval("document.querySelector('.blk-canvas').focus(); true");
    await page.key('Enter', { ctrl: true });
    const played = await page.waitFor(`${A}.isPlaying() && ${A}.evalReport && ${A}.evalReport.cid === ${JSON.stringify(s1.cid)}`, 15000).then(() => true, () => false);
    check('Ctrl+Enter in Blocks evaluates the edited program: it plays, with the new CID', played, await page.eval(`JSON.stringify({ playing: ${A}.isPlaying(), cid: ${A}.evalReport && ${A}.evalReport.cid })`));
    if (!STUB) {
      const lit = await page.waitFor(`${A}.blocks.debug().ops.some((o) => o.op === 'cell' && o.playing)`, 8000).then(() => true, () => false);
      check('while it plays, the grids light the sounding step (set_playhead)', lit, JSON.stringify(await page.eval(`${A}.blocks.debug().playhead`)));
    }
    await page.shot(path.join(SHOTS, 'blocks-playing.png'));
    // a second tap while it plays: the next eval lands on the next bar like the code editor's
    await tapAt(await client(cell.x + cell.w / 2, cell.y + cell.h / 2));
    await page.key('Enter', { meta: true });
    const again = await page.waitFor(`${A}.evalReport && ${A}.evalReport.cid === ${JSON.stringify(s0.cid)}`, 15000).then(() => true, () => false);
    check('a second tap and Cmd+Enter while playing evaluates again (the step off: the first CID)', again);
    await page.eval(`${A}.stop(); true`);
  }
}

// ---- 5. a field edit: the tempo ----
{
  const ts = texts(await ops());
  const tempo = ts.find((t) => /^tempo\b/.test(t.text));
  // the crate draws the number as its own field piece beside the keyword; the stub as one piece
  const num = tempo && ts.find((t) => /^\d+(\.\d+)?$/.test(t.text) && Math.abs(t.y - tempo.y) < 6 && t.x > tempo.x);
  if (tempo) {
    const at = num ? grabOf(num) : { x: tempo.x + 30, y: grabOf(tempo).y };
    await tapAt(await client(at.x, at.y));
    const opened = await page.waitFor("document.querySelector('.blk-field')", 3000).then(() => true, () => false);
    check('a tap on the tempo opens a native field over it', opened);
    if (opened) {
      await page.eval("(()=>{ const f=document.querySelector('.blk-field'); f.select && f.select(); return true })()");
      await page.type('140');
      await page.key('Enter');
      await frame();
      const s = await state();
      check('Enter writes it: the text says tempo 140', /^tempo 140$/m.test(s.text) && !(await page.eval("!!document.querySelector('.blk-field')")), s.text.split('\n').find((l) => /tempo/.test(l)));
    }
  } else check('a tempo piece', false);
}

// ---- 6. touch: a tap on a step, and a pinch ----
{
  await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await page.eval(`${A}.loadExample('first-beat', { quiet: true })`, true);
  await frame();
  const s0 = await state();
  const cell = (await ops()).find((o) => o.op === 'cell' && o.step === 2 && !o.on);
  if (cell) {
    const p = await client(cell.x + cell.w / 2, cell.y + cell.h / 2);
    await touch('touchStart', [p]);
    await touch('touchEnd', []);
    await frame();
    const s1 = await state();
    check('a touch tap on a step changes the text', s1.text !== s0.text && s1.cid !== s0.cid);
  } else check('a step for the touch tap', false);
  const c = await page.rect('.blk-canvas');
  const mx = c.x + c.w * 0.6;
  const my = c.y + c.h * 0.6;
  const z0 = (await state()).cam.zoom;
  await touch('touchStart', [{ x: mx - 40, y: my, id: 1 }]);
  await touch('touchStart', [{ x: mx - 40, y: my, id: 1 }, { x: mx + 40, y: my, id: 2 }]);
  for (let i = 1; i <= 8; i++) await touch('touchMove', [{ x: mx - 40 - i * 10, y: my, id: 1 }, { x: mx + 40 + i * 10, y: my, id: 2 }]);
  await touch('touchEnd', []);
  await frame();
  const z1 = (await state()).cam.zoom;
  check(`a pinch zooms (${z0.toFixed(2)} -> ${z1.toFixed(2)})`, z1 > z0 * 1.4);
  await page.click('.blk-zoom [data-z="fit"]');
}

// ---- 7. a program loaded the way an MCP eval loads one is shown at once; a check error is drawn on its piece ----
{
  const text = '#! beatscript 2\ntempo 120\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n';
  await page.eval(`${A}.setProgram(${JSON.stringify(text)}, { name: 'mcp' })`);
  await frame();
  const s = await state();
  check('setProgram (what an MCP eval does) refreshes the Blocks view', s.wsText === text && s.view === 'blocks');
  const bad = '#! beatscript 2\ntempo 120\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ inst=no-such-voice\n';
  await page.eval(`${A}.setProgram(${JSON.stringify(bad)}, { name: 'bad' })`);
  await frame();
  const errs = (await ops()).filter((o) => o.op === 'highlight' && o.kind === 'error');
  const report = await page.eval(`${A}.report && ${A}.report.diagnostics.length`);
  check(`a check error is drawn on its piece (${report} diagnostic(s), ${errs.length} highlight(s))`, report > 0 && errs.length > 0);
  await page.shot(path.join(SHOTS, 'blocks-error.png'));
}

// ---- 7b. a long press asks for the piece's menu; Duplicate copies the statement; a problem's row brings its piece into view ----
if (!STUB) {
  await page.eval(`${A}.loadExample('first-beat', { quiet: true })`, true);
  await page.click('.blk-zoom [data-z="fit"]');
  await frame();
  const s0 = await state();
  const tempo = texts(await ops()).find((t) => /^tempo\b/.test(t.text));
  if (tempo) {
    const p = await client(grabOf(tempo).x - 2, grabOf(tempo).y);
    await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: p.x, y: p.y });
    await mouse('mousePressed', p);
    await sleep(750);
    await mouse('mouseReleased', p);
    await frame();
    const menu = await page.eval(`${A}.blocks.debug().menu`);
    check(`a long press opens the piece's menu (${JSON.stringify(menu)})`, Array.isArray(menu) && menu.includes('duplicate') && menu.includes('delete'));
    if (menu && menu.includes('duplicate')) {
      await page.shot(path.join(SHOTS, 'blocks-menu.png'));
      await page.click('.blk-menu [data-act="duplicate"]');
      await frame();
      const s1 = await state();
      const n = (t) => t.split('\n').filter((l) => /^tempo\b/.test(l)).length;
      check('Duplicate writes the statement twice into the text', n(s1.text) === n(s0.text) + 1 && s1.cid !== s0.cid, s1.text.slice(0, 300));
      await page.eval("document.querySelector('.blk-canvas').focus(); true");
      await page.key('z', { ctrl: true });
      await frame();
      check('… and Ctrl+Z takes it back: the CID is the first one', (await state()).cid === s0.cid);
    }
  } else check('a tempo piece for the long press', false);
  // a problem's row: the piece it is on comes into view
  const bad = '#! beatscript 2\ntempo 120\n' + Array.from({ length: 30 }, (_, i) => `# filler ${i}`).join('\n') + '\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ inst=no-such-voice\n';
  await page.eval(`${A}.setProgram(${JSON.stringify(bad)}, { name: 'far' })`);
  await page.click('.blk-zoom [data-z="fit"]');
  await frame();
  const cam0 = (await state()).cam;
  await page.eval("(()=>{ const l=document.getElementById('pr-list'); l.hidden=false; const b=l.querySelector('.pr-row'); b && b.click(); return !!b })()");
  await frame();
  const cam1 = (await state()).cam;
  check(`a problem's row scrolls the Blocks view to its piece (y ${Math.round(cam0.y)} -> ${Math.round(cam1.y)})`, cam1.y > cam0.y + 100);
}

// ---- 7b. the first edit of a text that is not in the formatter's layout says once that it reformats ----
{
  await page.eval(`(()=>{ const a=${A}; a.__toasts=[]; const t=a.toast.bind(a); a.toast=(m,k)=>{ a.__toasts.push(String(m)); return t(m,k); }; try { localStorage.removeItem('beatscript.blocksFormatNoted') } catch {}; return true })()`);
  // an edit: a grid step toggled through the workspace's own pointer (world units), after the camera is back at the start
  const edit = async () => { await page.click('.blk-zoom [data-z="fit"]'); await frame(); await frame(); return page.eval(`(()=>{ const b=${A}.blocks; b.paint(); const c=b.ops.find((o)=>o.op==='cell'); if (!c) return false; for (const kind of ['down','up']) b._apply(b.ws.pointer(JSON.stringify({ kind, x: c.x + c.w / 2, y: c.y + c.h / 2, pointer_id: 9 }))); return true })()`); };
  const loose = (await page.eval(`${A}.editor.text`)).replace(/^(?!#)(\S+) /m, '$1   '); // a statement (not a #! line) with extra spaces
  await page.eval(`(()=>{ const a=${A}; a.editor.setText(${JSON.stringify(loose)}); a.onInput(a.editor.text, {}); a.runCheckNow(); return true })()`);
  await page.waitFor(`${A}.blocks.debug().text === ${A}.editor.text && ${A}.blocks.debug().ops.length > 0`, 8000).catch(() => {});
  const canon = await page.eval(`${A}.blocks.wsCanonical`);
  if (canon === false && !STUB) {
    const did = await edit(); await frame();
    const t1 = await page.eval(`${A}.__toasts.filter((m)=>/standard layout/.test(m)).length`);
    await edit(); await frame();
    const t2 = await page.eval(`${A}.__toasts.filter((m)=>/standard layout/.test(m)).length`);
    check(`the first Blocks edit of a non-canonical text says it reformats, once (${t1}, then ${t2})`, did && t1 === 1 && t2 === 1);
    await page.eval(`(()=>{ const b=${A}.blocks; b._apply(b.ws.undo()); b._apply(b.ws.undo()); return true })()`);
  } else {
    console.log(`  skip  the reformat note (the workspace read the text as canonical: ${canon}, ${STUB ? 'stub' : 'wasm'})`);
  }
}

// ---- 7c. click-to-zoom with a breadcrumb back out, and collapse, on green pieces nested five levels and more ----
if (!STUB) {
  const DEEP = '#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\narrange verse\n';
  await page.eval(`${A}.setProgram(${JSON.stringify(DEEP)}, { name: 'deep' })`);
  await page.click('.blk-zoom [data-z="fit"]');
  await frame(); await frame();
  await page.shot(path.join(SHOTS, 'blocks-deep.png'));
  const s0 = await state();
  const dbg = () => page.eval(`${A}.blocks.debug()`);
  const d0 = await dbg();
  const deg = d0.pieces.find((b) => b.kind === 'Call' && /^degrade\(/.test(b.label));
  check('the deep program lays out its degrade( call, with a fold toggle', !!deg && deg.collapsible === true, JSON.stringify(deg));
  if (deg) {
    // a click on the call's own words (not a piece inside it) zooms into it
    await tapAt(await client(deg.rect.x + 30, deg.rect.y + deg.rect.h / 2));
    await frame();
    const mid = await dbg();
    await page.waitFor(`!${A}.blocks.debug().anim`, 3000).catch(() => {});
    await frame();
    const d1 = await dbg();
    const s1 = await state();
    check(`the camera eases into the focus (a tween to zoom ${mid.anim ? mid.anim.to.zoom.toFixed(2) : '-'} over ${mid.anim ? mid.anim.dur : '-'} s), and settles`, !!mid.anim && mid.anim.dur > 0.15 && mid.anim.dur <= 0.4 && !d1.anim && Math.abs(d1.cam.zoom - mid.anim.to.zoom) < 1e-6, JSON.stringify(mid.anim));
    check(`… to a capped zoom: ${d1.cam.zoom.toFixed(2)} <= 1.5 and <= 1.6 x ${d0.cam.zoom.toFixed(2)} (a small piece does not fill the screen)`, d1.cam.zoom <= 1.5 + 1e-6 && d1.cam.zoom <= Math.max(1, d0.cam.zoom * 1.6) + 1e-6);
    check(`a click on a nested piece focuses on it (focus ${d1.focus}, ${d1.crumbs.length} crumbs)`, d1.focus === deg.piece_id && /^Program( > section verse)? > deck B > melody > pattern > <…> > degrade\(\)$/.test(d1.crumbs.filter((c) => !c.ahead).map((c) => c.label).join(' > ')) /* section verse is elided when the back and forward buttons leave no room */, d1.crumbs.map((c) => c.label).join(' > '));
    check(`… zoomed in (${d0.cam.zoom.toFixed(2)} -> ${d1.cam.zoom.toFixed(2)}), the text and the CID unchanged`, d1.cam.zoom > d0.cam.zoom && s1.text === s0.text && s1.cid === s0.cid);
    await page.shot(path.join(SHOTS, 'blocks-zoom-focus.png'));
    // Escape: one step back out
    await page.eval("document.querySelector('.blk-canvas').focus(); true");
    await page.key('Escape');
    await frame(); await frame();
    // the camera eases out over FOCUS_EASE_SECS: let it settle before reading where the crumbs are
    await page.waitFor(`!${A}.blocks.debug().anim`, 3000).catch(() => {});
    await frame();
    const d2 = await dbg();
    check(`Escape steps back out one level (focus ${d2.focus}), and does not stop the transport`, d2.focus === d1.crumbs[d1.crumbs.length - 2].piece_id);
    // the breadcrumb's "Program": the whole program, and the camera it had
    const home = d2.crumbs[0];
    await tapAt(await client(home.rect.x + home.rect.w / 2, home.rect.y + home.rect.h / 2));
    await frame();
    const out = await dbg();
    await page.waitFor(`!${A}.blocks.debug().anim`, 3000).catch(() => {});
    await frame();
    const d3 = await dbg();
    check('… and eases back out', !!out.anim, JSON.stringify(out.anim));
    check(`the breadcrumb's Program goes back to the whole program and its camera`, d3.focus == null && d3.crumbs.filter((c) => !c.ahead).length === 1 /* just Program: the branch it came up from stays, dimmed */ && Math.abs(d3.cam.zoom - d0.cam.zoom) < 1e-6 && Math.abs(d3.cam.x - d0.cam.x) < 1e-3, JSON.stringify({ d0: d0.cam, d3: d3.cam, anim: d3.anim, out: out.anim }));
    // the fold toggle: the call becomes one row; again, it opens; never an edit
    const chev = d3.ops.find((o) => o.op === 'path' && o.piece_id === deg.piece_id && o.bbox && o.bbox.w === 10);
    check('the call draws its fold toggle', !!chev);
    if (chev) {
      await tapAt(await client(chev.bbox.x + 5, chev.bbox.y + 5));
      await frame();
      const d4 = await dbg();
      const b4 = d4.pieces.find((b) => b.piece_id === deg.piece_id);
      const s4 = await state();
      check(`its toggle folds it to one row (${Math.round(deg.rect.w)} -> ${Math.round(b4 && b4.rect.w)} wide), the CID unchanged`, b4 && b4.collapsed && b4.rect.w < deg.rect.w && s4.cid === s0.cid && s4.text === s0.text);
      await page.shot(path.join(SHOTS, 'blocks-collapse.png'));
      const chev2 = d4.ops.find((o) => o.op === 'path' && o.piece_id === deg.piece_id && o.bbox && o.bbox.w === 10);
      if (chev2) await tapAt(await client(chev2.bbox.x + 5, chev2.bbox.y + 5));
      await frame();
      const b5 = (await dbg()).pieces.find((b) => b.piece_id === deg.piece_id);
      check('… and opens again', b5 && !b5.collapsed && Math.abs(b5.rect.w - deg.rect.w) < 0.5);
    }
  }
}

// ---- 7d. follow in Blocks: the sounding line outlined, its section lit, a folded section held open while it plays ----
if (!STUB) {
  const SONG = '#! beatscript 2\ntempo 124\nkey am\n\nsection verse 2 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\n\nsection drop 2 bars {\n  deck A: kick x~4 x~4 x~4 x~4\n}\narrange verse drop\n';
  await page.eval(`${A}.setFollow(true); true`);
  await page.eval(`${A}.setProgram(${JSON.stringify(SONG)}, { name: 'follow' })`);
  await page.click('.blk-zoom [data-z="fit"]');
  await frame(); await frame();
  // fold the verse by hand before it plays
  const verse = (await page.eval(`${A}.blocks.debug()`)).pieces.find((b) => b.kind === 'Section' && /^section verse/.test(b.label));
  await page.eval(`(()=>{ const b=${A}.blocks; b._apply(b.ws.set_collapsed(${verse.piece_id}, true)); return true })()`);
  await frame();
  await page.eval("document.querySelector('.blk-canvas').focus(); true");
  await page.key('Enter', { ctrl: true });
  const lit = await page.waitFor(`(()=>{ const d=${A}.blocks.debug(); return d.follow && d.follow.sounding.length > 0 && d.ops.some((o)=>o.op==='highlight'&&o.kind==='sounding') && d.ops.some((o)=>o.op==='highlight'&&o.kind==='active') })()`, 15000).then(() => true, () => false);
  const d1 = await page.eval(`${A}.blocks.debug()`);
  check(`follow outlines the sounding lines and lights their section (${d1.follow ? d1.follow.sounding.length : 0} sounding, ${d1.follow ? d1.follow.active.length : 0} active)`, lit, JSON.stringify(d1.follow));
  const held = await page.waitFor(`(()=>{ const d=${A}.blocks.debug(); const v=d.pieces.find((b)=>b.piece_id===${verse.piece_id}); return d.follow && d.follow.opened.includes(${verse.piece_id}) && v && !v.collapsed })()`, 8000).then(() => true, () => false);
  check('the folded verse is held open while it plays', held);
  await page.shot(path.join(SHOTS, 'blocks-follow.png'));
  // the drop plays: the verse folds again (follow opened it, the user did not)
  const refolded = await page.waitFor(`(()=>{ const d=${A}.blocks.debug(); const v=d.pieces.find((b)=>b.piece_id===${verse.piece_id}); return d.follow && d.follow.active.length && !d.follow.opened.includes(${verse.piece_id}) && v && v.collapsed })()`, 15000).then(() => true, () => false);
  check('when the drop plays the verse folds again', refolded, JSON.stringify((await page.eval(`${A}.blocks.debug()`)).follow));
  // a drag on the background pauses follow, as a scroll of the code does
  const cv = (await page.eval(`${A}.blocks.debug()`)).canvas;
  const from = { x: cv.x + cv.w - 60, y: cv.y + cv.h - 120 };
  await dragFromTo(from, { x: from.x - 120, y: from.y - 80 });
  check('a manual pan pauses follow', await page.eval(`${A}.blocks.debug().followPaused`));
  await page.eval(`${A}.stop(); true`);
  const clear = await page.waitFor(`(()=>{ const d=${A}.blocks.debug(); return !d.ops.some((o)=>o.op==='highlight'&&(o.kind==='sounding'||o.kind==='active')) })()`, 8000).then(() => true, () => false);
  check('stopped: nothing is lit', clear);
  check('… and the CID is the program\'s own', (await state()).cid === (await page.eval(`${A}.evalReport && ${A}.evalReport.cid`)));
}

// ---- 7e. variables: a def's $name and its parameters drawn in their own colour (category variable), the CID unchanged ----
if (!STUB) {
  const VARS = '#! beatscript 2\ntempo 140\n\ndef wub(rate, bars) {\n  deck A: bass c1 ~ c1 ~\n  repeat $bars every $rate bars {\n    master: filter lp 300 -> 2800 over $rate bars\n  }\n}\nsection drop 4 bars {\n  wub(1, 4)\n}\narrange drop\n';
  if ((await state()).view === 'blocks') await page.click('#view-code');
  await page.eval(`${A}.setProgram(${JSON.stringify(VARS)}, { name: 'variables' })`);
  await page.waitFor(`${A}.report && ${A}.report.cid && /wub/.test(${A}.editor.text)`, 15000);
  const codeCid = (await state()).cid;
  await page.click('#view-blocks');
  await frame(); await frame();
  const d = await page.eval(`(()=>{ const d=${A}.blocks.debug(); const texts={}; for (const o of d.ops) if (o.op==='text') texts[o.piece_id]=o.text; return { vars: d.ops.filter((o)=>o.op==='path'&&o.category==='variable').map((o)=>({ text: texts[o.piece_id], fill: o.fill })), plain: d.ops.filter((o)=>o.op==='path'&&o.category==='value').map((o)=>({ text: texts[o.piece_id], fill: o.fill })) } })()`);
  const names = d.vars.map((v) => v.text).sort();
  check(`$ references and def parameters are drawn as variables (${names.join(' ')})`, ['$bars', '$rate', '$rate', 'bars', 'rate'].every((n) => names.includes(n)) && !names.some((n) => /^\d/.test(n)), JSON.stringify(d));
  const vfill = new Set(d.vars.map((v) => v.fill));
  check('… in one colour of their own, not a plain field\'s', vfill.size === 1 && d.plain.length > 0 && !d.plain.some((p) => vfill.has(p.fill)), JSON.stringify({ vfill: [...vfill], plain: [...new Set(d.plain.map((p) => p.fill))] }));
  const s = await state();
  check('… colour only: the text and the CID are the code view\'s', s.cid === codeCid && s.wsText === s.text, JSON.stringify({ codeCid, cid: s.cid }));
  await page.shot(path.join(SHOTS, 'blocks-variables.png'));
}

// ---- 7f. line targets are labels: master: and deck A: on a dark tab, bold, the deck a word in it; the CID unchanged ----
if (!STUB) {
  const TARGETS = '#! beatscript 2\ntempo 128\n\nsection groove 4 bars {\n  deck A: kick x ~ x ~\n  master: filter lp 300 -> 2800 over 4 bars\n  deck B: level 0.5\n}\narrange groove\n';
  if ((await state()).view === 'blocks') await page.click('#view-code');
  await page.eval(`${A}.setProgram(${JSON.stringify(TARGETS)}, { name: 'targets' })`);
  await page.waitFor(`${A}.report && ${A}.report.cid && /master:/.test(${A}.editor.text)`, 15000);
  const codeCid = (await state()).cid;
  await page.click('#view-blocks');
  await frame(); await frame();
  const d = await page.eval(`(()=>{ const d=${A}.blocks.debug(); const tabs=d.ops.filter((o)=>o.op==='path'&&o.category==='label'); const on=(t)=>tabs.some((r)=>t.x>=r.bbox.x&&t.x<=r.bbox.x+r.bbox.w&&t.y>=r.bbox.y&&t.y<=r.bbox.y+r.bbox.h+4); const words=d.ops.filter((o)=>o.op==='text'&&/^(master:|deck|A|B|:)$/.test(o.text)); const deckPills=d.ops.filter((o)=>o.op==='path'&&words.some((w)=>/^[AB]$/.test(w.text)&&w.piece_id===o.piece_id)); return { tabs: tabs.length, fill: tabs[0] && tabs[0].fill, words: words.map((w)=>({ t: w.text, bold: w.bold, on: on(w) })), deckPills: deckPills.length } })()`);
  check(`master: and deck A:/B: are labels: ${d.tabs} tabs behind bold words`, d.tabs >= 3 && d.words.length >= 7 && d.words.every((w) => w.bold && w.on), JSON.stringify(d));
  check('… the deck letter is a word on the tab, not a white field', d.deckPills === 0, JSON.stringify(d));
  const s = await state();
  check('… drawing only: the text and the CID are the code view\'s', s.cid === codeCid && s.wsText === s.text, JSON.stringify({ codeCid, cid: s.cid }));
  await page.shot(path.join(SHOTS, 'blocks-labels.png'));
}

// ---- 7g. in a focus the ✕ (the trash) is a close button: a click, and a touch tap, step back out exactly as Escape does ----
if (!STUB) {
  const DEEP = '#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\narrange verse\n';
  if ((await state()).view !== 'blocks') await page.click('#view-blocks');
  await page.eval(`${A}.setProgram(${JSON.stringify(DEEP)}, { name: 'deep-x' })`);
  await page.click('.blk-zoom [data-z="fit"]');
  await frame(); await frame();
  const dbg = () => page.eval(`${A}.blocks.debug()`);
  const s0 = await state();
  const deg = (await dbg()).pieces.find((b) => b.kind === 'Call' && /^degrade\(/.test(b.label));
  await tapAt(await client(deg.rect.x + 30, deg.rect.y + deg.rect.h / 2));
  await frame(); await frame();
  const d1 = await dbg();
  // the ✕ is pinned to the view; read it once the camera has settled (a focus eases in and out)
  const xAt = async () => { await page.waitFor(`!${A}.blocks.debug().anim`, 3000).catch(() => {}); await frame(); const t = (await dbg()).ops.find((o) => o.op === 'text' && o.text === '✕'); return client(t.x + 8, t.y - 8); };
  check(`a click on degrade( zooms in (focus ${d1.focus})`, d1.focus === deg.piece_id);
  await tapAt(await xAt());
  await frame(); await frame();
  const d2 = await dbg();
  check(`a click on the ✕ steps back out one level, as Escape does (focus ${d1.focus} -> ${d2.focus})`, d2.focus === d1.crumbs[d1.crumbs.length - 2].piece_id, JSON.stringify(d2.crumbs.map((c) => c.label)));
  // a touch tap on the ✕ does the same, all the way out to the program
  for (let i = 0; i < 10 && (await dbg()).focus != null; i++) {
    const p = await xAt();
    await touch('touchStart', [p]); await touch('touchEnd', []);
    await frame(); await frame();
  }
  const d3 = await dbg();
  const s3 = await state();
  check('touch taps on the ✕ step out to the whole program, the text and the CID unchanged', d3.focus == null && d3.crumbs.length === 0 && s3.text === s0.text && s3.cid === s0.cid, JSON.stringify({ focus: d3.focus, crumbs: d3.crumbs }));
  await page.shot(path.join(SHOTS, 'blocks-x-closed.png'));
}

// ---- 7h. Format is the code editor's own: in its corner in Code, not in the top bar, and absent in Blocks ----
{
  const fmtState = () => page.eval(`(()=>{ const b=document.getElementById('btn-fmt'); const r=b.getBoundingClientRect(); const e=document.getElementById('ed').getBoundingClientRect(); return { inEd: !!b.closest('#ed'), inTop: !!b.closest('#top'), shown: !!b.offsetParent && r.width > 0 && r.height > 0, inCorner: r.right <= e.right && r.top >= e.top && r.top - e.top < 40 && e.right - r.right < 60, hit: document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === b || b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) } })()`);
  if ((await state()).view === 'blocks') await page.click('#view-code');
  await frame();
  const c = await fmtState();
  check('Code: Format is in the editor\'s top right corner, not in the top bar, and can be clicked', c.inEd && !c.inTop && c.shown && c.inCorner && c.hit, JSON.stringify(c));
  await page.click('#view-blocks');
  await frame(); await frame();
  const b = await fmtState();
  check('Blocks: Format is not shown', !b.shown, JSON.stringify(b));
  await page.click('#view-code');
  await frame();
  check('… and back in Code it is', (await fmtState()).shown);
  // the view is remembered across a reload: leave Blocks on, as the phone check below expects
  await page.click('#view-blocks');
  await frame();
}

// ---- 8. a phone ----
// a phone loads the page at its own size (a resize after load keeps the desktop layout viewport)
await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
await page.resize(390, 780);
await page.goto(`${base}/${QS}`);
await ready();
await page.eval(`${A}.loadExample('first-beat', { quiet: true })`, true);
await page.waitFor(`${A}.blocks.debug().ops.length > 0`, 8000).catch(() => {});
await sleep(200);
await frame();
await page.shot(path.join(SHOTS, 'blocks-mobile.png'));
const m = await state();
check('on a phone the Blocks view still draws', m.ops > 0 && m.view === 'blocks');
check('on a phone the Code | Blocks toggle and follow are on screen in the hdr row', await page.eval(`['view-blocks','btn-follow'].every((id)=>{ const r=document.getElementById(id).getBoundingClientRect(); return r.width > 0 && r.left >= 0 && r.right <= innerWidth; })`));
check('on a phone the top bar fits the screen (no sideways scroll)', await page.eval('document.documentElement.scrollWidth <= innerWidth && document.getElementById("btn-menu").getBoundingClientRect().right <= innerWidth'));
if (!STUB) {
  // the crate folds its palette to the group tabs on a narrow viewport; a program piece is on screen beside it
  const vis = await page.eval(`(()=>{ const d=${A}.blocks.debug(); const z=d.cam.zoom; return d.pieces.filter((b)=> (b.rect.x - d.cam.x) * z < d.canvas.w && (b.rect.x + b.rect.w - d.cam.x) * z > 0 && (b.rect.y - d.cam.y) * z < d.canvas.h).length })()`);
  check(`on a phone program pieces are on screen beside the folded palette (${vis})`, vis > 3);
}

const errors = page.errors().filter((l) => !/favicon/.test(l.text));
check('no console errors', errors.length === 0, errors.map((e) => e.text).join('\n         '));
await page.close();
console.log(failed ? `\n${failed} check(s) failed` : '\nall checks passed');
process.exit(failed ? 1 : 0);
