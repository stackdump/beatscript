#!/usr/bin/env node
// radio-genre.mjs: changing the genre on /radio retunes the station, by a tap (phones, 390 x 844 and 412 x 915, touch) and by a click (desktop, 1280 x 800).
//
//   node site/test/radio-genre.mjs
//
// Headless Chrome against mock-server.mjs. For each: the genre picker at the top of the player is labelled "Genre", is on
// the first screen (above the playlist, without scrolling) and not covered by another element; picking a genre retunes the
// station without pressing Tune (the tuner's genre control, the URL and the playlist's family line all say the new genre;
// the position stays); "next genre" goes to the genre the model picks; the tuner fold's control retunes too and the picker
// follows; the lock beside the picker holds the genre; and the playlist no longer has a genre control beside "scan".
import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import fs from 'node:fs';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
if (!fs.existsSync(CHROME)) { console.log(`SKIP radio-genre: no Chrome at ${CHROME}`); process.exit(0); }
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { await sleep(100); } }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

async function run(label, { width, height, touch }) {
  const page = await launch({ width, height, args: ['--disable-audio-output'] });
  await page.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: touch });
  if (touch) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  // a tap or a click on the middle of the element, as the pointer the device has; true when the element there is the element
  const press = async (sel) => {
    await page.eval(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({ block: 'center' })`);
    const r = await page.rect(sel);
    if (!r) throw new Error(`no element ${sel}`);
    const x = r.x + r.w / 2, y = r.y + r.h / 2;
    const hit = await page.eval(`(() => { const e = document.elementFromPoint(${x}, ${y}); const t = document.querySelector(${JSON.stringify(sel)}); return !!e && (e === t || t.contains(e) || e.contains(t)); })()`);
    if (touch) { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] }); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); }
    else { await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }); await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 }); }
    return hit;
  };
  // a native select picks a value by the input and change events its list fires
  const choose = (sel, v) => page.eval(`(() => { const s = document.querySelector(${JSON.stringify(sel)}); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event('input', { bubbles: true })); s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const val = (id) => page.eval(`document.getElementById(${JSON.stringify(id)}).value`);
  try {
    await page.goto(`http://127.0.0.1:${port}/radio`);
    await page.waitFor(`document.getElementById('p-genre') && !document.getElementById('p-genre').disabled`, 20000);
    const g0 = await val('p-genre');
    const n0 = await val('r-n');
    const first = await page.eval(`(() => { const r = document.querySelector('.g-pick').getBoundingClientRect(); const pl = document.querySelector('.plist').getBoundingClientRect(); return { ok: r.width > 0 && r.height >= 40 && r.right <= innerWidth + 1 && r.bottom <= innerHeight && r.bottom < pl.top, top: Math.round(r.top), bottom: Math.round(r.bottom), plTop: Math.round(pl.top) }; })()`);
    check(`${label}: the genre picker is on the first screen, above the playlist, enabled, with the station's genre (${g0})`, !!g0 && first.ok, JSON.stringify(first));
    check(`${label}: it is labelled Genre`, await page.eval(`document.querySelector('label[for=p-genre]').textContent.trim().startsWith('Genre')`));
    check(`${label}: the playlist has no genre control beside scan, and scan says what it does`, await page.eval(`!document.querySelector('.plist-tools select') && document.getElementById('pl-scan').textContent.trim() === 'scan nearby'`));
    check(`${label}: nothing covers the genre picker (the pointer lands on it)`, await press('#p-genre'));
    const pool = ['techno', 'house', 'jazz', 'ambient'];
    const other = pool.find((g) => g !== g0);
    await choose('#p-genre', other);
    await page.waitFor(`document.getElementById('k-genre').value === ${JSON.stringify(other)} && !document.getElementById('p-genre').disabled`, 10000);
    check(`${label}: picking ${other} retunes the station (the tuner says ${other}, no Tune press)`, (await val('k-genre')) === other);
    check(`${label}: the URL carries the new genre`, await page.eval(`location.href.includes(${JSON.stringify(other)})`), await page.eval('location.href'));
    check(`${label}: the position stays (${n0})`, (await val('r-n')) === n0);
    check(`${label}: the playlist's family line says ${other}`, await page.eval(`document.getElementById('pl-family').textContent.includes(${JSON.stringify(other)})`));
    // next genre: the model's pick from the station's CID and N
    const want = await page.eval(`import('/js/station-model.js').then((m) => m.genreBar(window.__radio.state).next)`, true);
    check(`${label}: nothing covers next genre`, await press('#p-genre-next'));
    await page.waitFor(`document.getElementById('p-genre').value === ${JSON.stringify(want)} && !document.getElementById('p-genre').disabled`, 10000).catch(() => {});
    check(`${label}: next genre goes to ${want}, the position stays`, (await val('p-genre')) === want && (await val('k-genre')) === want && (await val('r-n')) === n0, `${await val('p-genre')} n=${await val('r-n')}`);
    // the tuner fold's own genre control retunes at once as well
    await page.eval(`document.querySelector('details.tuner').open = true`);
    const third = pool.find((g) => g !== g0 && g !== other && g !== want);
    await choose('#k-genre', third);
    await page.waitFor(`document.getElementById('p-genre').value === ${JSON.stringify(third)} && !document.getElementById('p-genre').disabled`, 10000);
    check(`${label}: the tuner's genre control retunes at once too (${third}), the picker follows`, await page.eval(`location.href.includes(${JSON.stringify(third)})`), await page.eval('location.href'));
    // a genre the generator gained after the first ones is offered and retunes like any other
    await choose('#p-genre', 'acid');
    await page.waitFor(`document.getElementById('k-genre').value === 'acid' && !document.getElementById('p-genre').disabled`, 10000);
    check(`${label}: acid is offered and retunes the station`, (await val('p-genre')) === 'acid' && await page.eval(`location.href.includes('acid')`), await page.eval('location.href'));
    // the lock beside the picker holds the genre (and the tuner's lock says so too)
    check(`${label}: nothing covers the genre lock`, await press('#p-genre-lock'));
    await page.waitFor(`document.getElementById('p-genre').disabled`, 5000);
    check(`${label}: a locked genre cannot be picked or shuffled`, await page.eval(`document.getElementById('p-genre').disabled && document.getElementById('p-genre-next').disabled && document.getElementById('k-genre').disabled && document.getElementById('p-genre-lock').getAttribute('aria-pressed') === 'true' && document.querySelector('#r-knobs [data-knob=genre] .lock').getAttribute('aria-pressed') === 'true'`));
    await press('#p-genre-lock');
    await page.waitFor(`!document.getElementById('p-genre').disabled`, 5000);
    check(`${label}: unlocked, it can be picked again`, await page.eval(`!document.getElementById('p-genre').disabled && document.getElementById('p-genre-lock').getAttribute('aria-label') === 'Lock genre'`));
  } catch (e) {
    check(`${label}: ran to the end`, false, String((e && e.stack) || e));
  }
}

await run('phone tap 390x844', { width: 390, height: 844, touch: true });
await run('phone tap 412x915', { width: 412, height: 915, touch: true });
await run('desktop click 1280x800', { width: 1280, height: 800, touch: false });
process.exit(failed ? 1 : 0);
