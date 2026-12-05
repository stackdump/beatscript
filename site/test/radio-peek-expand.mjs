#!/usr/bin/env node
// radio-peek-expand.mjs: the radio peek's "show expanded" on a phone (412 x 915, touch) and a desktop (1280 x 800).
//
//   node site/test/radio-peek-expand.mjs
//
// Headless Chrome against mock-server.mjs with the real wasm (the language service is in it; SKIP without site/web/wasm).
// Play, open the peek ({ } code): "show expanded" swaps the station's short text for the written-out program (the
// service's eject: no gen@2 or template(...) left on the arrange line, each `# from:` line kept), "show short" brings
// the short text back, and applying the written-out text plays it (it checks, the peek says edited); "back to station"
// returns, still written out.
import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
if (!fs.existsSync(CHROME)) { console.log(`SKIP radio-peek-expand: no Chrome at ${CHROME}`); process.exit(0); }
if (!fs.existsSync(path.join(here, '..', 'web', 'wasm', 'beatscript.js'))) { console.log('SKIP radio-peek-expand: no site/web/wasm (the language service is in the real module)'); process.exit(0); }
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { await sleep(100); } }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

async function run(label, { width, height, touch }) {
  const page = await launch({ width, height, args: ['--disable-audio-output', '--autoplay-policy=no-user-gesture-required'] });
  await page.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: touch });
  if (touch) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  const tap = async (sel) => {
    await page.eval(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({ block: 'center' })`);
    const r = await page.rect(sel);
    const x = r.x + r.w / 2, y = r.y + r.h / 2;
    if (touch) { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] }); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); }
    else { await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }); await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 }); }
  };
  const text = () => page.eval(`document.getElementById('peek-text').value`);
  const btn = () => page.eval(`(() => { const b = document.getElementById('peek-expand'); return { label: b.textContent, pressed: b.getAttribute('aria-pressed'), disabled: b.disabled }; })()`);
  try {
    await page.goto(`http://127.0.0.1:${port}/radio`);
    await page.waitFor('window.__radio && window.__radio.state.cid && window.__radio.state.now && !window.__radio.waiting && window.__radio.beatscript', 30000);
    await tap('#p-play');
    await page.waitFor('window.__radio.playing && window.__radio.item && window.__radio.item.kind === "track" && window.__radio.playingFrom === "live"', 30000);
    await tap('#p-peek');
    await page.waitFor(`!document.getElementById('peek').hidden && document.getElementById('peek-text').value.length > 0`, 5000);
    const short = await text();
    check(`${label}: the peek shows the short text (a reference on its arrange line)`, /^arrange from (gen@2|template\()/m.test(short), short.slice(0, 200));
    let b = await btn();
    check(`${label}: "show expanded" is there and enabled`, b.label === 'show expanded' && !b.disabled && b.pressed === 'false', JSON.stringify(b));
    await tap('#peek-expand');
    await page.waitFor(`document.getElementById('peek-expand').getAttribute('aria-pressed') === 'true'`, 10000);
    const long = await text();
    check(`${label}: the written-out program replaces it, its # from line kept`, long.length > short.length * 3 && /^# from: (gen@2|template\()/m.test(long) && !/^arrange from (gen@2|template\()/m.test(long), long.slice(0, 300));
    check(`${label}: the #! station line stays first`, long.split('\n')[0] === short.split('\n')[0]);
    check(`${label}: the peek title says written out`, await page.eval(`document.getElementById('peek-what').textContent.includes('written out')`));
    b = await btn();
    check(`${label}: the button now says show short`, b.label === 'show short' && !b.disabled, JSON.stringify(b));
    await tap('#peek-expand');
    check(`${label}: show short brings the short text back exactly`, (await text()) === short);
    await tap('#peek-expand');
    await page.waitFor(`document.getElementById('peek-expand').getAttribute('aria-pressed') === 'true'`, 10000);
    await tap('#peek-apply');
    await page.waitFor(`window.__radio.edited && /^Applied/.test(document.getElementById('peek-msg').textContent)`, 10000).catch(() => {});
    check(`${label}: applying the written-out text plays it (it checks)`, await page.eval(`!!window.__radio.edited && window.__radio.edited.text === document.getElementById('peek-text').value && /^Applied/.test(document.getElementById('peek-msg').textContent)`), await page.eval(`document.getElementById('peek-msg').textContent`));
    // an edit to the written-out text holds "show short" until it is applied, kept or put back
    await page.eval(`(() => { const t = document.getElementById('peek-text'); t.value += '\\n# a note'; t.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    b = await btn();
    check(`${label}: an edit to the written-out text holds show short`, b.label === 'show short' && b.disabled, JSON.stringify(b));
    await tap('#peek-revert');
    await sleep(200);
    const back = await text();
    check(`${label}: back to station returns the station's track, still written out`, !(await page.eval('!!window.__radio.edited')) && back === long, back.slice(0, 120));
    const bad = page.errors().filter((e) => !/favicon/i.test(e.text));
    check(`${label}: no console errors`, !bad.length, bad.map((e) => e.text).join(' | ').slice(0, 400));
  } catch (e) {
    check(`${label}: ran to the end`, false, String((e && e.stack) || e));
  } finally {
    await page.close();
  }
}

await run('phone tap 412x915', { width: 412, height: 915, touch: true });
await run('desktop click 1280x800', { width: 1280, height: 800, touch: false });
process.exit(failed ? 1 : 0);
