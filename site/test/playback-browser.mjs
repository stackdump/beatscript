#!/usr/bin/env node
// playback-browser.mjs: what comes out of the page's engine, live, against the beat it was written on.
//
//   node site/test/playback-browser.mjs [--browser chrome|webkit] [--only timing|restart] [--n 24] [--web <another site/web>] [--json]
//
// Plays small programs through js/driver.js and js/engine.js in a real browser (playback.html), records the engine's output and
// reads where each hit begins:
//   timing    a deck that comes in, goes out, or comes in ahead of the deck that kept the count, on the bar line; a section's
//             own tempo from its first beat; a tempo ramp. Each hit within TOL_MS of its place.
//   restart   Stop and Play at once, --n times: both decks sound every time.
// The faults it guards (2026-12-22): a second deck 0.125 s early and gone a bar late, a section's tempo a bar early, a ramp
// not played, and Play right after Stop silent about half the time. --web points the page at another copy of site/web (with
// its wasm), under the same server root, for before and after.
//
// Skips (exit 0) when the wasm is not built or the browser is not there. Chrome: CHROME=, BEATSCRIPT_CHROME_ARGS=--disable-audio-output
// where there is no sound card. WebKit: webdriver.mjs (Linux: under xvfb-run).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import * as cdp from './cdp.mjs';
import * as webdriver from './webdriver.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(here, '..');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const BROWSER = arg('browser', 'chrome');
const ONLY = arg('only', '');
const N = Number(arg('n', 24));
const WEB = arg('web', '');
const TOL_MS = 5; // the detector reads whole milliseconds, a kick takes one or two to rise, a pass of the page is not on a ramp's curve

const deck = (d, steps) => `  deck ${d}: kick ${steps}\n`;
const program = (sections, tempo = 120) => `#! beatscript 2\ntempo ${tempo}\n${sections.map(([name, bars, body]) => `section ${name} ${bars} bars {\n${body}}\n`).join('')}arrange ${sections.map((s) => s[0]).join(' ')}\nend after ${sections[sections.length - 1][0]}\n`;
/** The second (from its start) a ramp a -> b BPM over `beats` beats reaches beat `x`. */
const ramp = (a, b, beats, x) => (60 * beats * Math.log((a + ((b - a) * x) / beats) / a)) / (b - a);
const upto = (n) => Array.from({ length: n }, (_, i) => i);

const TIMING = [
  { name: 'deck B joins for a section and leaves', seconds: 12,
    text: program([['one', 2, deck('A', 'x ~ ~ ~')], ['two', 2, deck('A', 'x ~ ~ ~') + deck('B', '~ ~ x ~')], ['three', 2, deck('A', 'x ~ ~ ~')]]),
    want: [0, 2, 4, 5, 6, 7, 8, 10] },
  { name: 'deck A comes in over a deck B that was playing', seconds: 12,
    text: program([['one', 2, deck('B', 'x ~ ~ ~')], ['two', 2, deck('A', '~ x ~ ~') + deck('B', '~ ~ x ~')], ['three', 2, deck('B', '~ ~ ~ x')]]),
    want: [0, 2, 4.5, 5, 6.5, 7, 9.5, 11.5] },
  { name: 'a section at half the tempo', seconds: 16,
    text: program([['one', 2, `  tempo 120\n${deck('A', 'x x x x')}`], ['two', 2, `  tempo 60\n${deck('A', 'x ~ x ~')}`], ['three', 2, `  tempo 120\n${deck('A', 'x x x x')}`]]),
    want: [...upto(8).map((k) => k / 2), 4, 6, 8, 10, ...upto(8).map((k) => 12 + k / 2)] },
  { name: 'a tempo ramp, then a tempo of its own', seconds: ramp(100, 140, 16, 16) + (8 * 60) / 90,
    text: program([['one', 4, `  tempo 100 -> 140 over 4 bars\n${deck('A', 'x x x x')}`], ['two', 2, `  tempo 90\n${deck('A', 'x x x x')}`]], 100),
    // (a pass of the page behind its own curve: a few ms by the ramp's end)
    tol: 15,
    want: [...upto(16).map((k) => ramp(100, 140, 16, k)), ...upto(8).map((k) => ramp(100, 140, 16, 16) + (k * 60) / 90)] },
];
const RESTART = { name: 'restart', text: program([['one', 8, '  deck A: hihat x x x x\n  deck B: hihat [~ x] [~ x] [~ x] [~ x]\n']]) };

const { launch } = BROWSER === 'webkit' ? webdriver : cdp;
const there = BROWSER === 'webkit' ? webdriver.WEBDRIVER : cdp.CHROME;
if (!fs.existsSync(path.join(site, 'web', 'wasm', 'beatscript_bg.wasm'))) { console.log('SKIP playback-browser: no built module in site/web/wasm'); process.exit(0); }
if (!there || !fs.existsSync(there)) { console.log(`SKIP playback-browser: no ${BROWSER} here`); process.exit(0); }

// (the folder both copies are in, when there are two)
let root = site;
while (WEB && path.relative(root, path.resolve(WEB)).startsWith('..')) root = path.dirname(root);
const url = (p) => `http://127.0.0.1:${port}${encodeURI(path.posix.join('/', path.relative(root, p)))}`;
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn('python3', ['-m', 'http.server', String(port), '--bind', '127.0.0.1', '--directory', root], { stdio: 'ignore' });
process.on('exit', () => { try { server.kill('SIGKILL'); } catch { /* gone */ } });
for (let i = 0; i < 50; i++) { try { await fetch(url(path.join(here, 'playback.html'))); break; } catch { await cdp.sleep(100); } }

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${detail ? ` (${detail})` : ''}`); if (!ok) failed++; };

async function play(what, programs, seconds) {
  const page = await launch({ width: 600, height: 400 });
  try {
    await page.goto(`${url(path.join(here, 'playback.html'))}?what=${what}&n=${N}${WEB ? `&web=${encodeURIComponent(`${url(path.resolve(WEB))}/`)}` : ''}`);
    await page.waitFor('window.__ready', 30000);
    await page.eval(`(window.PROGRAMS = ${JSON.stringify(programs)}, true)`);
    await page.click('#go');
    await page.waitFor("window.__playback.phase === 'done' || window.__playback.phase === 'error'", (seconds + 60) * 1000);
    const r = JSON.parse(await page.eval('JSON.stringify(window.__playback)'));
    if (r.starved) console.log('  note: the audio clock fell behind the wall clock (a busy machine): these numbers mean little');
    check(`${what}: the page finished`, r.phase === 'done' && !r.error, r.error || '');
    return r.runs;
  } finally {
    await page.close();
  }
}

/** Each wanted hit's distance to the nearest one heard, and the hits no wanted one explains. */
function against(want, got) {
  const t = got.map((x) => x - got[0]);
  const off = want.map((w) => (t.length ? t.reduce((b, x) => (Math.abs(x - w) < Math.abs(b) ? x - w : b), Infinity) * 1000 : Infinity));
  return { off, extra: t.filter((x) => !want.some((w) => Math.abs(x - w) < 0.03)) };
}

async function timing() {
  const runs = await play('timing', TIMING.map(({ name, text, seconds }) => ({ name, text, seconds })), TIMING.reduce((a, p) => a + p.seconds + 1.1, 0));
  for (const p of TIMING) {
    const r = runs.find((x) => x.name === p.name) || { onsets: [] };
    // (what comes after the program's end is not this test's)
    const { off, extra } = against(p.want, r.onsets.filter((x) => x - r.onsets[0] < p.seconds - 0.05));
    const worst = off.reduce((a, b) => (Math.abs(b) > Math.abs(a) ? b : a), 0);
    check(p.name, Math.abs(worst) <= (p.tol || TOL_MS) && !extra.length, `worst ${worst.toFixed(1)} ms${extra.length ? `; not written: ${extra.map((x) => x.toFixed(3)).join(' ')} s` : ''}`);
    if (process.argv.includes('--json')) console.log(JSON.stringify({ name: p.name, want: p.want, got: r.onsets.map((x) => +(x - r.onsets[0]).toFixed(3)) }));
  }
}

async function restart() {
  const runs = await play('restart', [RESTART], 2 + N * 1.6);
  if (process.argv.includes('--json')) for (const r of runs) console.log(JSON.stringify(r));
  // a second of a hit every quarter second: three to five of them with both decks, two or so with one missing
  const heard = runs.map((r) => r.onsets.length);
  const good = runs.filter((r) => r.onsets.length >= 3 && r.onsets.every((x, i) => i === 0 || Math.abs(x - r.onsets[i - 1] - 0.25) < 0.02)).length;
  check('Play right after Stop: both decks sound', good === N, `${good} of ${N}; silent ${heard.filter((n) => n === 0).length}; hits each time ${heard.join(' ')}`);
}

try {
  if (ONLY !== 'restart') await timing();
  if (ONLY !== 'timing') await restart();
} catch (e) {
  check(`playback-browser (${BROWSER})`, false, e.message);
}
console.log(failed ? `playback-browser (${BROWSER}): ${failed} FAILED` : `playback-browser (${BROWSER}): all ok`);
process.exit(failed ? 1 : 0);
