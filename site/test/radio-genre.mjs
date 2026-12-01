#!/usr/bin/env node
// radio-genre.mjs: changing the genre on /radio retunes the station, by a tap (phone, 390 x 844, touch) and by a click (desktop, 1280 x 800).
//
//   node site/test/radio-genre.mjs
//
// Headless Chrome against mock-server.mjs. For each of the two: the genre picker beside the playlist is in view and
// not covered by another element, picking a genre retunes the station without pressing Tune (the tuner's genre control,
// the URL and the playlist's family line all say the new genre; the position stays), and the same through the control
// in the tuner fold. A locked genre cannot be changed.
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
    await page.waitFor(`document.getElementById('pl-genre') && !document.getElementById('pl-genre').disabled`, 20000);
    const g0 = await val('pl-genre');
    const n0 = await val('r-n');
    check(`${label}: the genre picker is in view, enabled, with the station's genre (${g0})`, !!g0 && await page.eval(`(() => { const r = document.getElementById('pl-genre').getBoundingClientRect(); return r.width > 0 && r.height > 0 && r.right <= innerWidth + 1; })()`));
    check(`${label}: nothing covers the genre picker (the pointer lands on it)`, await press('#pl-genre'));
    const pool = ['techno', 'house', 'jazz', 'ambient'];
    const other = pool.find((g) => g !== g0);
    await choose('#pl-genre', other);
    await page.waitFor(`document.getElementById('k-genre').value === ${JSON.stringify(other)} && !document.getElementById('pl-genre').disabled`, 10000);
    check(`${label}: picking ${other} retunes the station (the tuner says ${other}, no Tune press)`, (await val('k-genre')) === other);
    check(`${label}: the URL carries the new genre`, await page.eval(`location.href.includes(${JSON.stringify(other)})`), await page.eval('location.href'));
    check(`${label}: the position stays (${n0})`, (await val('r-n')) === n0);
    check(`${label}: the playlist's family line says ${other}`, await page.eval(`document.getElementById('pl-family').textContent.includes(${JSON.stringify(other)})`));
    // the tuner fold's own genre control retunes at once as well
    await page.eval(`document.querySelector('details.tuner').open = true`);
    const third = pool.find((g) => g !== g0 && g !== other);
    await choose('#k-genre', third);
    await page.waitFor(`document.getElementById('pl-genre').value === ${JSON.stringify(third)} && !document.getElementById('pl-genre').disabled`, 10000);
    check(`${label}: the tuner's genre control retunes at once too (${third}), the picker follows`, await page.eval(`location.href.includes(${JSON.stringify(third)})`), await page.eval('location.href'));
    // a locked genre stays
    await page.eval(`document.querySelector('#r-knobs [data-knob=genre] .lock').click()`);
    await page.waitFor(`document.getElementById('pl-genre').disabled`, 5000);
    check(`${label}: a locked genre cannot be picked`, await page.eval(`document.getElementById('pl-genre').disabled && document.getElementById('k-genre').disabled`));
  } catch (e) {
    check(`${label}: ran to the end`, false, String((e && e.stack) || e));
  }
}

await run('phone tap 390x844', { width: 390, height: 844, touch: true });
await run('desktop click 1280x800', { width: 1280, height: 800, touch: false });
process.exit(failed ? 1 : 0);
