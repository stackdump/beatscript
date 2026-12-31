#!/usr/bin/env node
// generate-browser.mjs: the ✦generate panel in headless Chrome, signed out.
//
//   node site/test/generate-browser.mjs [--server http://127.0.0.1:18097]
//
// A visitor who has not signed in reaches the seeded generator in one click (and by the G key). In view: Genre, Length, the
// dice and Generate & play; the seed, BPM, key, ending, structure, CID and "Insert as reference" are under Advanced (closed).
// A typed seed makes Generate & play write the program that checks clean with the pinned CID for (genre, seed), and one line
// says what plays; +1 steps to the next seed's program while it plays; the next press rolls a new seed, as the dice does;
// "Insert as reference" puts the gen@N call at the caret; the panel's genre follows a track the landing generates. Against
// the mock server (mock-server.mjs) with the real wasm.
// Skips (exit 0) when the wasm is not built or Chrome is not installed (CHROME=/usr/bin/google-chrome on Linux).
// Screenshots go to site/test/shots/gen-*.png. Exit code 1 if any check failed or the page logged a console error.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import net from 'node:net';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';
import { LATEST_GENERATOR } from '../web/js/station-model.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const SHOTS = path.join(here, 'shots');
fs.mkdirSync(SHOTS, { recursive: true });
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };

if (!fs.existsSync(path.join(web, 'wasm', 'beatscript_bg.wasm'))) { console.log('SKIP generate-browser: no built module in site/web/wasm'); process.exit(0); }
if (!fs.existsSync(CHROME)) { console.log(`SKIP generate-browser: no Chrome at ${CHROME}`); process.exit(0); }

// The pins: what seeded@2 prints for these inputs never changes (a generator that would print another program is a new
// version), so these CIDs are the generator's, and the node-side module must agree with them too.
const PINS = { 'techno 42': null, 'techno 43': null };
const m = await import(pathToFileURL(path.join(web, 'wasm', 'beatscript.js')).href);
m.initSync({ module: fs.readFileSync(path.join(web, 'wasm', 'beatscript_bg.wasm')) });
const gen = (genre, seed) => JSON.parse(m.beatscript_generate(JSON.stringify({ genre, seed, length: 'standard' })));
// generator 2's, pinned: an old version prints what it always printed (the panel's own programs, PINS, are the latest's)
const gen2 = (genre, seed) => (JSON.parse(m.beatscript_expand(`arrange from gen@2 ${genre} seed=${seed}\n`, true)).text || '').match(/-> (z\w+)/)?.[1];
const EXPECT = {
  'techno 42': 'z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf',
  'techno 43': 'z4EBG9j8eoPMaSiPo6vfKXkWLj84e6GjWvZUDr5DHvsSXKkt2kh',
};
for (const k of Object.keys(PINS)) { const [g, s] = k.split(' '); PINS[k] = gen(g, s).cid; }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

check('the module prints the pinned CID for gen@2 techno seed 42', gen2('techno', 42) === EXPECT['techno 42'], `${gen2('techno', 42)} != ${EXPECT['techno 42']}`);
check('and for gen@2 techno seed 43', gen2('techno', 43) === EXPECT['techno 43'], `${gen2('techno', 43)} != ${EXPECT['techno 43']}`);

let serverProc = null;
let base = arg('server', null);
if (!base) {
  const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
  serverProc = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
  base = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 50; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
}
process.on('exit', () => { try { serverProc && serverProc.kill('SIGKILL'); } catch { /* gone */ } });

const page = await launch({ width: 1280, height: 800, args: ['--disable-audio-output', '--autoplay-policy=no-user-gesture-required'] });
const shot = (name) => page.shot(path.join(SHOTS, `gen-${name}.png`));
const q = (s) => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(s)}); return e ? e.textContent : null})()`);
const set = (sel, v) => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); e.value=${JSON.stringify(v)}; e.dispatchEvent(new Event('change',{bubbles:true})); return e.value})()`);
// typed, as a person types: an input event (which keeps the seed for the next press) and then the change
const typeIn = (sel, v) => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); e.value=${JSON.stringify(v)}; e.dispatchEvent(new Event('input',{bubbles:true})); e.dispatchEvent(new Event('change',{bubbles:true})); return e.value})()`);
// on screen: a closed <details> still lays its content out (content-visibility), so its size alone does not say it is hidden
// Generate & play and the dice take no press while a generation plays in (a stream is still starting: aria-disabled, so they
// keep the focus): a press waits for them
const press = async (sel) => { await page.waitFor('["gen-go", "gen-random"].every((id) => { const b = document.getElementById(id); return !b.disabled && b.getAttribute("aria-disabled") !== "true"; })', 20000).catch(() => {}); await page.click(sel); };
// scroll `sel` into view until it is the element under its own centre (the drawer's lines can still be settling)
const reach = async (sel) => {
  for (let i = 0; i < 20; i++) {
    const ok = await page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); if(!e) return false; e.scrollIntoView({block:'center', behavior:'instant'}); const r=e.getBoundingClientRect(); return document.elementFromPoint(r.x+r.width/2, r.y+r.height/2) === e})()`);
    if (ok) return true;
    await sleep(100);
  }
  return false;
};
const shown = (sel) => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); if(!e) return false; const r=e.getBoundingClientRect(); return r.width>0 && r.height>0 && (!e.checkVisibility || e.checkVisibility())})()`);
const report = () => page.eval('(()=>{const r=__app.report; return r ? {ok: r.ok, errors: r.errors, cid: r.cid} : null})()');

try {
  await page.goto(`${base}/`);
  await page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready; return true })()', true);
  await sleep(300);
  check('the page is up and nobody is signed in', (await page.eval('__app.wasmOk')) === true && (await page.eval('!__app.user')) === true);
  check('the top bar has a generate button in view, beside share, and no compose', (await page.eval('!!document.getElementById("btn-generate") && document.getElementById("btn-generate").nextElementSibling.id === "btn-share" && document.getElementById("btn-generate").getClientRects().length > 0 && !document.getElementById("btn-compose")')) === true);
  await shot('toolbar');

  // one click
  await page.click('#btn-generate');
  await sleep(200);
  check('one click opens the Generate panel', (await page.eval('!document.getElementById("drawer").hidden')) === true && (await q('#drawer-title')) === 'Generate');
  check('with genre, seed, -1/+1, random, length, BPM, key, structure, Generate and insert as reference, none of them disabled', (await page.eval('["gen-genre","gen-seed","gen-prev","gen-next","gen-random","gen-length","gen-bpm","gen-key","gen-structure","gen-go","gen-section","gen-part","gen-insert"].every(id => { const e = document.getElementById(id); return e && !e.disabled && !e.closest("fieldset:disabled"); })')) === true);
  check('in view: genre, length, the dice and Generate & play', (await shown('#gen-genre')) && (await shown('#gen-length')) && (await shown('#gen-random')) && (await shown('#gen-go')) && (await q('#gen-go')) === 'Generate & play');
  check('the rest is under Advanced, closed: the seed, BPM, key, ending and Insert as reference are out of view', (await page.eval('!document.getElementById("gen-adv").open')) === true && !(await shown('#gen-seed')) && !(await shown('#gen-bpm')) && !(await shown('#gen-key')) && !(await shown('#gen-ending')) && !(await shown('#gen-insert')));
  check('it asks nobody to sign in', !/sign in/i.test(await q('#drawer-body')));
  check('the focus is in the panel (the genre)', (await page.eval('document.activeElement && document.activeElement.id')) === 'gen-genre');
  await shot('panel');
  await page.click('#gen-adv > summary');
  await sleep(150);
  check('Advanced opens with the seed, -1/+1, BPM, key and ending', (await page.eval('document.getElementById("gen-adv").open')) === true && (await shown('#gen-seed')) && (await shown('#gen-next')) && (await shown('#gen-bpm')) && (await shown('#gen-key')) && (await shown('#gen-ending')));

  await set('#gen-genre', 'techno');
  await set('#gen-length', 'standard');
  await typeIn('#gen-seed', '42');
  const structure = await q('#gen-structure');
  check('the structure is shown before generating', /^Structure: intro \d+ · .+ \(\d+ bars\)$/.test(structure || ''), String(structure));
  await shot('advanced');

  await press('#gen-go');
  await page.waitFor('__app.report && __app.report.cid && /^#! generator: seeded@\\d+$/m.test(__app.editor.text)', 15000);
  await sleep(300);
  let r = await report();
  check('Generate & play writes the program into the editor and it checks clean', r && r.ok === true && r.errors === 0, JSON.stringify(r));
  check('a typed seed is the one it uses: the CID the module prints for techno seed 42', r && r.cid === PINS['techno 42'], `${r && r.cid}`);
  check('the panel says the CID (under Advanced)', ((await page.eval('document.getElementById("gen-cid").title')) || '') === PINS['techno 42'] && (await page.eval('!!document.getElementById("gen-cid").closest("#gen-adv")')) === true);
  await page.waitFor('__app.isPlaying()', 15000).catch(() => {});
  check('and it plays', (await page.eval('__app.isPlaying()')) === true, String(await page.eval('__app.driver && __app.driver.kind')));
  check('one line says what plays', (await q('#gen-status')) === 'Playing: Techno, seed 42', String(await q('#gen-status')));
  await shot('generated');

  // the knob: +1 while it plays (under Advanced)
  await page.click('#gen-next');
  await page.waitFor(`__app.report && __app.report.cid === ${JSON.stringify(PINS['techno 43'])}`, 15000).catch(() => {});
  r = await report();
  check('+1 while playing writes seed 43, which checks clean with its CID', (await page.eval('document.getElementById("gen-seed").value')) === '43' && r && r.ok && r.cid === PINS['techno 43'], JSON.stringify(r));
  await sleep(500);
  check('and it is still playing', (await page.eval('__app.isPlaying()')) === true);
  await page.click('#gen-prev');
  await page.waitFor(`__app.report && __app.report.cid === ${JSON.stringify(PINS['techno 42'])}`, 15000).catch(() => {});
  check('-1 goes back to seed 42', ((await report()) || {}).cid === PINS['techno 42']);
  check('and the line says so', (await q('#gen-status')) === 'Playing: Techno, seed 42', String(await q('#gen-status')));

  // the next press rolls a new seed (nothing typed or stepped since), and so does the dice, and both play
  await press('#gen-go');
  await page.waitFor(`__app.report && __app.report.ok && __app.report.cid !== ${JSON.stringify(PINS['techno 42'])} && __app.isPlaying()`, 15000).catch(() => {});
  const rolled = await page.eval('document.getElementById("gen-seed").value');
  check('Generate & play again rolls a new seed and plays it', rolled !== '42' && /^\d{1,5}$/.test(rolled) && (await q('#gen-status')) === `Playing: Techno, seed ${rolled}` && (await page.eval('__app.isPlaying()')) === true, `${rolled} ${await q('#gen-status')}`);
  await press('#gen-random');
  await page.waitFor(`document.getElementById("gen-seed").value !== ${JSON.stringify(rolled)} && __app.isPlaying() && document.getElementById("gen-status").textContent.endsWith("seed " + document.getElementById("gen-seed").value)`, 15000).catch(() => {});
  const diced = await page.eval('document.getElementById("gen-seed").value');
  check('the dice rolls a new seed and plays it', diced !== rolled && (await q('#gen-status')) === `Playing: Techno, seed ${diced}` && (await page.eval('__app.isPlaying()')) === true, `${diced} ${await q('#gen-status')}`);
  // BPM and key (what the compose panel had) reach the generator
  await typeIn('#gen-seed', '42');
  await set('#gen-bpm', '128');
  await set('#gen-key', 'dm');
  await press('#gen-go');
  await page.waitFor('__app.report && __app.report.ok && __app.report.tempo === 128', 15000).catch(() => {});
  check('BPM and key under Advanced reach the generator', (await page.eval('__app.report && __app.report.tempo')) === 128 && /^key dm$/m.test(await page.eval('__app.editor.text')), `${await page.eval('__app.report && __app.report.tempo')}`);
  await set('#gen-bpm', '');
  await set('#gen-key', '');
  await typeIn('#gen-seed', '42');
  await press('#gen-go');
  await page.waitFor(`__app.report && __app.report.cid === ${JSON.stringify(PINS['techno 42'])}`, 15000).catch(() => {});
  check('and empty they are the genre\'s again (techno seed 42\'s CID)', ((await report()) || {}).cid === PINS['techno 42']);

  // insert as reference, at the caret
  await set('#gen-section', 'drop');
  const parts = await page.eval('[...document.getElementById("gen-part").options].map(o=>o.value)');
  check('the drop offers its parts', parts.includes('bass') && parts.includes('kick'), parts.join(','));
  await set('#gen-part', 'bass');
  // a let at the end of the program, the caret after its `=`
  await page.eval('(()=>{const ed=__app.editor; const n=ed.text.length; ed.applyEdit(n, n, "let bed = "); const e=ed.text.length; ed.ta.setSelectionRange(e, e);})()');
  // it sits below the drawer's fold under Advanced: scrolled to, as a person would (the click lands where it is on screen)
  check('Insert as reference can be scrolled to and is not covered', await reach('#gen-insert'));
  await page.click('#gen-insert');
  await sleep(400);
  const tail = await page.eval('__app.editor.text.trimEnd().split("\\n").pop()');
  check('insert as reference puts the gen@N call at the caret', tail === `let bed = ${LATEST_GENERATOR} techno seed=42 section=drop part=bass`, tail);
  const ins = await page.eval('(()=>{const r=__app.beatscript.check(__app.editor.text); return {ok: r.ok, refs: (r.refs||[]).map(x=>x.call)}})()');
  check('and the program with it checks clean, the call one of its references', ins.ok === true && ins.refs.includes(`${LATEST_GENERATOR} techno seed=42 section=drop part=bass`), JSON.stringify(ins));
  await shot('reference');

  // the keyboard: Esc closes, G opens
  await page.eval('document.activeElement && document.activeElement.blur && document.activeElement.blur()');
  await page.key('Escape');
  await sleep(150);
  check('Esc closes the panel', (await page.eval('document.getElementById("drawer").hidden')) === true);
  await page.eval('document.body.focus()');
  await page.key('g');
  await sleep(200);
  check('G opens it again', (await page.eval('!document.getElementById("drawer").hidden')) === true && (await q('#drawer-title')) === 'Generate');
  check('and it remembers the seed', (await page.eval('document.getElementById("gen-seed").value')) === '42');
  check('and Advanced as it was left (open)', (await page.eval('document.getElementById("gen-adv").open')) === true);

  // in step with the landing: a track the landing's genre picker makes is the panel's genre too
  await page.eval('__app.hero.another("house"); 0');
  await page.waitFor('/^#! genre: house$/m.test(__app.editor.text) && __app.isPlaying()', 15000).catch(() => {});
  check('the panel\'s genre follows a track the landing generates', (await page.eval('document.getElementById("gen-genre").value')) === 'house', String(await page.eval('document.getElementById("gen-genre").value')));
  check('and the line about the last generation goes with it', (await q('#gen-status')) === '', String(await q('#gen-status')));

  const errors = page.errors();
  check('no console errors', errors.length === 0, errors.map((e) => e.text).join(' | '));
} catch (e) {
  check('the run finished', false, e.stack || String(e));
} finally {
  await page.close();
}
console.log(failed ? `\n${failed} failed` : '\nall passed');
process.exit(failed ? 1 : 0);
