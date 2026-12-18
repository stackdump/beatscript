#!/usr/bin/env node
// mobile.mjs: the narrow-screen layout (an Android phone: 412 x 915 css px, touch) and a check that the desktop layout is the same.
//
//   node site/test/mobile.mjs [--shots DIR]
//
// Headless Chrome with touch emulation against mock-server.mjs (real wasm when built). Taps, not clicks. Checks, at 412 x 915:
//   - the bar is one row: stop/play, a short status (an icon and a word: playing, loading, stopped), the problems as a dot and a
//     count (none at all with nothing to list, a faint ⓘ for notes only), the sound settings' gear and the caret
//   - the sound source (auto, engine, stream, render) is behind the gear; the level and the problems strip are not in the bar until
//     the caret opens the sheet
//   - every control is at least 44 x 44 css px, and nothing in the bar or the sheet is cut off or wider than the screen
//   - the dot and count (or the ⓘ) open the list of problems on a tap; the caret opens the sheet; the gear opens the sound settings, where a
//     tap on `stream` switches the source and `auto` goes back
//   - the bar clears the bottom safe-area inset (env(safe-area-inset-bottom)), here emulated at 34 px
// and at 1280 x 800: the strip, the gear, the level and the hint are in the bar, with the status's word and its detail as its title.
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
if (!fs.existsSync(CHROME)) { console.log(`SKIP mobile: no Chrome at ${CHROME}`); process.exit(0); }

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
const stop = () => { try { server.kill('SIGKILL'); } catch { /* gone */ } };
process.on('exit', stop);
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { await sleep(100); } }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const W = 412, H = 915;
const page = await launch({ width: W, height: H, args: ['--disable-audio-output'] });
await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: true });
await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
const tap = async (sel) => {
  const r = await page.rect(sel);
  if (!r) throw new Error(`no element ${sel}`);
  const x = r.x + r.w / 2, y = r.y + r.h / 2;
  await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
};
const shot = (n) => (SHOTS ? page.shot(path.join(SHOTS, `${n}.png`)) : null);
/** Size and visibility of the elements matching `sel` (only those that take up room). */
const boxes = (sel) => page.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].map((e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return { id: e.id || e.className, w: r.width, h: r.height, x: r.x, right: r.right, y: r.y, bottom: r.bottom, shown: r.width > 0 && r.height > 0 && cs.visibility !== 'hidden', cut: e.scrollWidth > e.clientWidth + 1, text: (e.textContent || '').trim() }; })`);
const one = async (sel) => (await boxes(sel))[0] || { shown: false, w: 0, h: 0 };

try {
  await page.goto(`http://127.0.0.1:${port}/?example=hand-dubstep-140-v2&keepalive=0`);
  await page.waitFor('window.__app && window.__app.wasmOk', 20000);
  await sleep(500);

  // ---- idle -----------------------------------------------------------------------------------------------------------
  const st0 = await one('#st-short');
  check(`idle: the status is one short word (${JSON.stringify(st0.text)})`, st0.shown && st0.text.length > 0 && st0.text.length <= 10 && !st0.cut, JSON.stringify(st0));
  check('no horizontal overflow of the page', !(await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth')));

  // ---- play on the engine ----------------------------------------------------------------------------------------------------
  await tap('.ed'); // the first touch makes the AudioContext; the engine loads behind it
  await page.waitFor("window.__app.engineState === 'ready'", 30000);
  await tap('#btn-play');
  await page.waitFor('(()=>{ const l = __app.driver && __app.driver.last; return !!(l && l.grid && l.grid.playing && l.grid.playing.A); })()', 30000);
  await sleep(600);
  check('a tap on play plays on the engine', (await page.eval('__app.driver.kind')) === 'engine');
  const bar = await one('#transport');
  check(`the bar is one row (${Math.round(bar.h)} px high)`, bar.h > 0 && bar.h <= 66, `${bar.h}`);
  const st = await one('#st-short');
  check(`the status is an icon and a word: ${JSON.stringify(st.text)} (playing, loading, stopped ...)`, st.shown && /^(playing|loading|stopped|paused|ended|offline|error|no sound)$/.test(st.text) && !st.cut, JSON.stringify(st));
  check('playing on the engine, it says playing, and its title says the rest', st.text === 'playing' && /^engine · live/.test(await page.eval('document.getElementById("t-status").title')), await page.eval('document.getElementById("t-status").title'));
  check('the status icon is there', (await one('#t-status .st-ic')).shown);
  const inBar = { play: await one('#btn-play'), gear: await one('#btn-sound'), caret: await one('#btn-decks') };
  check('the bar has stop/play, the gear and the caret', inBar.play.shown && inBar.gear.shown && inBar.caret.shown, JSON.stringify(inBar));
  for (const [k, v] of Object.entries(inBar)) check(`${k}: a touch target of at least 44 x 44 (${Math.round(v.w)} x ${Math.round(v.h)})`, v.w >= 44 && v.h >= 44);
  for (const sel of ['#t-source', '.t-level', '#pr-sum', '.t-hint', '.t-bpm']) check(`${sel} is not in the bar`, !(await one(sel)).shown);
  check('the strip above the bar is gone', !(await one('#problems')).shown);
  // the top bar: the logo, the example picker and the menu button; the tools are in the menu, each with its label
  const top = (await boxes('.top .tb, .top select')).filter((b) => b.shown);
  check(`the top bar's controls are at least 44 px (${top.map((b) => `${Math.round(b.w)}x${Math.round(b.h)}`).join(' ')})`, top.length >= 2 && top.every((b) => b.w >= 44 && b.h >= 44), JSON.stringify(top.map((b) => [b.id, b.w, b.h])));
  check('and they fit the screen', top.every((b) => b.x >= 0 && b.right <= W + 0.5));
  check('the logo and the example picker are shown', (await one('.brand-mark')).shown && (await one('#examples')).shown && (await one('#btn-menu')).shown);
  await tap('#btn-menu');
  await sleep(150);
  // the priority-plus bar (fit.js): on a phone no tool fits beside the logo and the picker, so the menu has every one shown
  const items = (await boxes('#tools-more .tb')).filter((b) => b.shown);
  const tools = await page.eval('[...document.querySelectorAll("#tools .tb, #tools-more .tb")].filter((t) => !t.hidden).length');
  check(`the menu lists the ${tools} tools, each with its label, 44 px high, on screen (${items.map((b) => b.text.replace(/\s+/g, ' ')).join(', ')})`,
    items.length === tools && items.every((b) => b.h >= 44 && b.x >= 0 && b.right <= W + 0.5 && /[a-z]{2,}/.test(b.text)), JSON.stringify(items.map((b) => [b.id, b.text, b.h])));
  await shot('menu');
  await tap('#btn-menu');
  await sleep(100);
  check('the menu closes again', !(await one('#btn-share')).shown);
  // Format: the {  } button floated over the first rows of the text, so a phone has it in the menu (#btn-fmt-m) and not in the corner
  const fmt = await one('#btn-fmt');
  check('the corner Format button is not on a phone: it floated over the text', !fmt.shown, JSON.stringify(fmt));
  await tap('#btn-menu');
  await sleep(150);
  const fmtM = await one('#btn-fmt-m');
  check(`Format is a menu entry in the code view, 44 px high and on screen (${Math.round(fmtM.w)} x ${Math.round(fmtM.h)})`, fmtM.shown && fmtM.h >= 44 && fmtM.x >= 0 && fmtM.right <= W + 0.5, JSON.stringify(fmtM));
  await tap('#btn-menu');
  await sleep(100);
  // the code does not wrap: a pattern line stays one row with its columns in line, and a longer line scrolls sideways
  check('the code does not wrap: the <pre> and the textarea are `white-space: pre`', await page.eval('["ly-hl", "ed-ta"].every((c) => getComputedStyle(document.querySelector("." + c)).whiteSpace === "pre")'));
  check('... so every line is one row: the layout is as tall as the line count', await page.eval('(() => { const e = window.__app.editor; const n = e.text.split("\\n").length; return e.wrap.height === n * e.metrics.lineH; })()'));
  check('... and the page itself does not scroll sideways', await page.eval('document.documentElement.scrollWidth <= document.documentElement.clientWidth'));
  check('a line longer than the screen scrolls the editor sideways, under the gutter', await page.eval('(() => { const s = document.querySelector(".ed-scroll"); const g = document.querySelector(".ed-gutter"); s.scrollLeft = 120; const ok = s.scrollLeft > 0 && g.getBoundingClientRect().left <= s.getBoundingClientRect().left + 0.5; s.scrollLeft = 0; return ok; })()'));
  // the header's second row: the section label has the whole width of its own row, the controls a row of theirs, and none is cut off
  const rowOk = await page.eval('(() => { const r = (id) => document.getElementById(id).getBoundingClientRect(); const vw = document.documentElement.clientWidth; const ids = ["view-code", "view-blocks", "view-timeline", "btn-follow", "btn-hide-code"].map(r); const sec = document.getElementById("h-sec"); return { inside: ids.every((b) => b.left >= 0 && b.right <= vw + 0.5), tall: ids.every((b) => b.height >= 44 - 0.5), secWhole: sec.scrollWidth <= sec.clientWidth + 1, secAbove: r("h-sec").bottom <= r("view-code").top + 1 }; })()');
  check('the header: Code, Blocks, Timeline, Follow and the close (back to the player) are all on screen and 44 px high', rowOk.inside && rowOk.tall, JSON.stringify(rowOk));
  check("... and the playing section's name is whole, on a row above them", rowOk.secWhole && rowOk.secAbove, JSON.stringify(rowOk));
  const follow = await one('#btn-follow');
  check(`the header's Follow button is on screen and 44 px (${Math.round(follow.w)} x ${Math.round(follow.h)})`, follow.shown && follow.right <= W + 0.5 && follow.w >= 44 && follow.h >= 44, JSON.stringify(follow));
  // nothing to list: no problems indicator at all, so no second green dot beside the status's (only errors and warnings are
  // counted: errors.js problemBadge; notes alone get a faint ⓘ, below)
  check('with nothing to list, the bar has no problems indicator', (await page.eval('(__app.report.diagnostics || []).length')) === 0 && !(await one('#t-prob')).shown, JSON.stringify(await one('#t-prob')));
  await shot('bar-playing');

  // ---- a problem: the dot and count open the list --------------------------------------------------------------------------------
  await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length);})()');
  await page.type('\nfoo bar\n');
  await sleep(600);
  check('the count says 1 problem and the dot is red', (await one('#t-prob-n')).text === '1 problem' && /error/.test(await page.eval('document.getElementById("t-prob-dot").className')));
  const prob1 = await one('#t-prob');
  check(`the dot and count: a touch target of at least 44 x 44 (${Math.round(prob1.w)} x ${Math.round(prob1.h)})`, prob1.shown && prob1.w >= 44 && prob1.h >= 44, JSON.stringify(prob1));
  const bar1 = await one('#transport');
  check(`playing, with the heart and a problem counted, the bar is still one row (${Math.round(bar1.h)} px high)`, bar1.h > 0 && bar1.h <= 66, `${bar1.h}`);
  check('the list is closed until asked for', !(await one('#pr-list')).shown);
  await tap('#t-prob');
  await sleep(250);
  const list = await one('#pr-list');
  const row = await one('.pr-row');
  check('a tap on the dot and count opens the list of problems', list.shown && (await page.eval('document.getElementById("t-prob").getAttribute("aria-expanded")')) === 'true', JSON.stringify(list));
  check(`a row is at least 44 px high (${Math.round(row.h)})`, row.h >= 44);
  check('the list is above the bar, on screen', list.bottom <= (await one('#transport')).y + 1 && list.y >= 0);
  await shot('problems-open');
  await tap('#t-prob');
  await sleep(200);
  check('a second tap closes it', !(await one('#pr-list')).shown);
  // a tap on a problem puts the caret there (the list is the same list as on a wide page)
  await tap('#t-prob');
  await sleep(150);
  await tap('.pr-row');
  await sleep(150);
  check('a tap on a problem jumps to it', (await page.eval('__app.editor.ta.selectionStart')) > 0 && (await page.eval('document.activeElement === __app.editor.ta')));
  await tap('#t-prob');
  await sleep(150);

  // ---- notes only (a generated track's, from the generator): a faint ⓘ, no dot and no count, and it opens the list -------------
  const noted = await page.eval(`(() => {
    for (const genre of ['techno', 'trance', 'house', 'dubstep', 'lofi', 'drum-and-bass']) for (let s = 1; s <= 30; s++) {
      let r;
      try { r = __app.beatscript.generate({ genre, seed: String(s), length: 'standard' }); } catch { continue; }
      const ds = (r && r.check && r.check.diagnostics) || [];
      if (r && r.ok && ds.length && ds.every((d) => ['info', 'note', 'hint', 'style'].includes(String(d.severity).toLowerCase()))) { __app.setProgram(r.text, { name: 'notes' }); return genre + ' ' + s; }
    }
    return null;
  })()`);
  if (!noted) console.log('  note: no generated track with notes only in the seeds tried; the ⓘ is not checked');
  else {
    await page.waitFor('(__app.report.diagnostics || []).length > 0 && __app.report.errors === 0', 5000).catch(() => {});
    await sleep(300);
    const pi = await one('#t-prob');
    const glyph = await one('#t-prob .t-prob-i');
    check(`notes only (${noted}): a faint ⓘ, with no dot and no count`, pi.shown && glyph.shown && glyph.text === 'ⓘ' && !(await one('#t-prob-dot')).shown && !(await one('#t-prob-n')).shown, JSON.stringify({ pi, glyph }));
    check(`the ⓘ: a touch target of at least 44 x 44 (${Math.round(pi.w)} x ${Math.round(pi.h)})`, pi.w >= 44 && pi.h >= 44);
    await tap('#t-prob');
    await sleep(250);
    check('a tap on the ⓘ opens the list, its notes in their info colour', (await one('#pr-list')).shown && (await page.eval('document.querySelectorAll("#pr-list .sev-info").length')) > 0);
    await shot('notes-open');
    await tap('#t-prob');
    await sleep(150);
  }

  // ---- the sheet: the caret ------------------------------------------------------------------------------------------------------
  await tap('#btn-decks');
  await sleep(300);
  const lvl = await one('.t-level');
  const rng = await one('#level');
  check('the caret opens the sheet: the level (the source is behind the gear)', lvl.shown && !(await one('#t-source')).shown, JSON.stringify({ lvl }));
  check(`the level slider is 44 px high (${Math.round(rng.h)})`, rng.shown && rng.h >= 44, JSON.stringify(rng));
  check('the sheet fits the screen and nothing in it is cut off', lvl.right <= W + 0.5 && !(await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth')) && !(await boxes('#transport *:not(.sr)')).some((b) => b.shown && b.cut), JSON.stringify((await boxes('#transport *:not(.sr)')).filter((b) => b.cut)));
  check('the caret turns over (aria-expanded)', (await page.eval('document.getElementById("btn-decks").getAttribute("aria-expanded")')) === 'true');
  await shot('sheet-open');
  await tap('#btn-decks');
  await sleep(200);
  check('the caret closes the sheet', !(await one('.t-level')).shown);

  // ---- the sound settings: the gear --------------------------------------------------------------------------------------------
  await tap('#btn-sound');
  await sleep(250);
  const set = await one('#t-set');
  const segs = await boxes('#t-source button');
  check('the gear opens the sound settings over the bar', set.shown && set.bottom <= (await one('#transport')).y + 1 && set.y >= 0 && (await page.eval('document.getElementById("btn-sound").getAttribute("aria-expanded")')) === 'true', JSON.stringify(set));
  check(`the source's buttons are 44 px and say auto, engine, stream and render in full (${segs.map((b) => `${b.text} ${Math.round(b.w)}x${Math.round(b.h)}`).join(', ')})`, segs.length === 4 && segs.every((b) => b.h >= 44 && b.w >= 44 && !b.cut) && segs.map((b) => b.text).join() === 'auto,engine,stream,render', JSON.stringify(segs));
  check('auto is chosen, and the settings say what plays now', (await page.eval('document.getElementById("src-auto").getAttribute("aria-pressed")')) === 'true' && /^Now: engine · live/.test((await one('#t-detail')).text), (await one('#t-detail')).text);
  check('the settings fit the screen', set.x >= 0 && set.right <= W + 0.5 && !(await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth')));
  await shot('sound-settings');
  await tap('#src-stream');
  await sleep(200);
  check('a tap on stream chooses it', (await page.eval('__app.sourcePref')) === 'stream' && (await page.eval('document.getElementById("src-stream").getAttribute("aria-pressed")')) === 'true');
  await tap('#src-auto'); // back to automatic
  await sleep(150);
  check('a tap on auto goes back to it', (await page.eval('__app.sourcePref')) === 'auto');
  await tap('#btn-sound');
  await sleep(200);
  check('the gear closes them', !(await one('#t-set')).shown);

  // ---- safe area: the bar clears the home indicator ------------------------------------------------------------------------------
  let safe = null;
  try { await page.cdp('Emulation.setSafeAreaInsetsOverride', { insets: { top: 0, bottom: 34, left: 0, right: 0 } }); safe = true; } catch { safe = false; }
  if (safe) {
    await sleep(200);
    const pb = await page.eval('parseFloat(getComputedStyle(document.getElementById("transport")).paddingBottom)');
    check(`the bar keeps clear of the bottom inset (padding-bottom ${pb}px with a 34 px inset)`, pb >= 34, `${pb}`);
    const pl = await page.eval('(()=>{ const c = getComputedStyle(document.getElementById("transport")); return [parseFloat(c.paddingLeft), parseFloat(c.paddingRight)]; })()');
    check(`and its sides have at least 10 px (${pl.join(', ')})`, pl.every((v) => v >= 10));
    await page.cdp('Emulation.setSafeAreaInsetsOverride', { insets: { top: 0, bottom: 0, left: 0, right: 0 } }).catch(() => {});
  } else {
    console.log('  note: this Chrome has no Emulation.setSafeAreaInsetsOverride: the safe-area check reads the stylesheet instead');
    const css = fs.readFileSync(path.join(here, '..', 'web', 'css', 'beatscript.css'), 'utf8');
    check('the stylesheet pads the bar by env(safe-area-inset-bottom)', /\.transport \{[^}]*safe-area-inset-bottom/.test(css));
  }

  // ---- wide: nothing moved ----------------------------------------------------------------------------------------------------------
  await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  const wide = {};
  for (const sel of ['#btn-sound', '.t-level', '#pr-sum', '.t-hint', '#t-status .st-long', '#t-status .st-ic', '#btn-decks']) wide[sel] = (await one(sel)).shown;
  check('desktop: the strip, the gear, the level, the hint and the status dot are in place', Object.values(wide).every(Boolean), JSON.stringify(wide));
  check('desktop: the problems dot-and-count and the short status are not shown, nor the source until the gear opens it', !(await one('#t-prob')).shown && !(await one('#t-status .st-short')).shown && !(await one('#t-source')).shown);
  const wbar = await one('#transport');
  check(`desktop: the bar is 54 px high as before (${wbar.h})`, Math.abs(wbar.h - 54) <= 1, `${wbar.h}`);
  check('desktop: the status says playing, and its title the source and what it does', (await one('#st-long')).text === 'playing' && /engine · live: edits land/.test(await page.eval('document.getElementById("t-status").title')), (await one('#st-long')).text);
  check('desktop: the sheet class does nothing (toggle the caret: decks open, bar height unchanged)', await (async () => { await page.click('#btn-decks'); await sleep(200); const h = (await one('#transport')).h; await page.click('#btn-decks'); return Math.abs(h - wbar.h) <= 1; })());
  await shot('wide');
} catch (e) {
  console.log(`mobile: ${e.message}`);
  failed++;
} finally {
  const errors = page.errors().filter((e) => !/favicon/i.test(e.text));
  await page.close();
  stop();
  check('no console error or exception', errors.length === 0, errors.map((e) => e.text).join(' | ').slice(0, 400));
  console.log(failed ? `mobile: ${failed} FAILED` : 'mobile: all ok');
  process.exit(failed ? 1 : 0);
}
