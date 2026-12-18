#!/usr/bin/env node
// caret-check.mjs: on a phone the code scrolls sideways; typing at the end of a long line keeps the caret on screen, the lamps stay on the text.
import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';
const here = path.dirname(fileURLToPath(import.meta.url));
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
const W = 360, H = 520;
const page = await launch({ width: W, height: H, args: ['--disable-audio-output'] });
let code = 0;
try {
  await page.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: true });
  await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await page.goto(`http://127.0.0.1:${port}/?example=hand-dubstep-140-v4&keepalive=0`);
  await page.waitFor('window.__btw && window.__app && window.__app.wasmOk', 20000);
  await sleep(500);
  // the caret at the end of the 123-character line, then type a word
  const r = await page.eval(`(() => {
    const e = window.__app.editor; const t = e.text; const lines = t.split('\\n');
    let best = 0; lines.forEach((l, i) => { if (l.length > lines[best].length) best = i; });
    let at = 0; for (let i = 0; i < best; i++) at += lines[i].length + 1; at += lines[best].length;
    e.ta.focus(); e.ta.setSelectionRange(at, at); return { line: best + 1, len: lines[best].length };
  })()`);
  await page.type(' # tail');
  await sleep(500);
  const m = await page.eval(`(() => {
    const e = window.__app.editor; const s = e.scroller; const { line, vcol } = e.caretLineCol();
    const x = e.code.offsetLeft + e.metrics.padLeft + vcol * e.metrics.charW - s.scrollLeft;
    return { scrollLeft: Math.round(s.scrollLeft), caretX: Math.round(x), viewW: s.clientWidth, gut: e.code.offsetLeft, codeW: e.code.offsetWidth, nowrap: e.nowrap };
  })()`);
  console.log('long line', JSON.stringify(r), JSON.stringify(m));
  const ok = m.caretX > m.gut && m.caretX < m.viewW;
  console.log(ok ? 'ok   the caret at the end of a long line is on screen after typing' : 'FAIL the caret is off screen');
  if (!ok) code = 1;
  await page.shot(path.join(process.env.OUT || '.', 'after-360-typing-end-of-line.png'));
  // the caret back at the line's start (Home) to the left edge
  await page.eval(`(() => { const e = window.__app.editor; const t = e.text; const at = t.lastIndexOf('\\n', e.ta.selectionStart - 1) + 1; e.ta.setSelectionRange(at, at); e.ta.dispatchEvent(new KeyboardEvent('keyup', { key: 'Home' })); })()`); await sleep(300);
  const m2 = await page.eval(`(() => { const e = window.__app.editor; return Math.round(e.scroller.scrollLeft); })()`);
  console.log(m2 === 0 ? 'ok   Home scrolls back to the left edge' : `FAIL scrollLeft after Home = ${m2}`);
  if (m2 !== 0) code = 1;
} catch (e) { console.log('caret-check:', e.message); code = 1; } finally { await page.close(); try { server.kill('SIGKILL'); } catch { /* gone */ } process.exit(code); }
