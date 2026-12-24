#!/usr/bin/env node
// speech-public-browser.mjs: spoken samples are local only (docs/beatscript/ext-say.md), in a real headless Chrome against the
// real beatscript-serve.
//
//   node site/test/speech-public-browser.mjs [--serve target/debug/beatscript-serve] [--local]
//
// The public half: the server runs as the deploy runs it (no -local-speech) and the page is opened by a name that is not this
// machine's (beatscript.test, sent to 127.0.0.1 by the browser). A program that speaks is played. Checked: the browser asks for
// nothing under /speech/ and does not load speech.js; the page says that spoken samples are local only and names the formant voice; the
// rest of the program plays, and is heard. Even with speech files in the folder, the server answers 404 for them.
// With --local, the other half: the same page on localhost, from a server started with -local-speech over a folder that
// scripts/fetch-speech-web.sh has filled, makes the clips and plays them.
// Skips (exit 0) when the wasm, the server or Chrome is missing; SPEECH_BROWSER_REQUIRED=1 makes that a failure.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..', '..');
const web = path.join(root, 'site', 'web');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const serve = path.resolve(arg('serve', path.join(root, 'target', 'debug', 'beatscript-serve')));
const local = process.argv.includes('--local');
for (const [what, p] of [['the built module', path.join(web, 'wasm', 'beatscript_bg.wasm')], ['beatscript-serve', serve], ['Chrome', CHROME], ...(local ? [['the speech files', path.join(web, 'speech', 'NOTICE.md')]] : [])]) {
  if (!fs.existsSync(p)) { console.log(`SKIP speech-public-browser: no ${what} at ${p}`); process.exit(process.env.SPEECH_BROWSER_REQUIRED ? 1 : 0); }
}

let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail !== '' ? `\n         ${detail}` : ''}`); if (!ok) failed++; };
const freePort = () => new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const PROGRAM = fs.readFileSync(path.join(root, 'examples', 'beatscript', 'say-phonon-140.beatscript'), 'utf8');

async function run({ host, flags, chrome, body }) {
  const port = await freePort(), data = fs.mkdtempSync(path.join(os.tmpdir(), 'speech-public-'));
  const base = `http://${host}:${port}`;
  const server = spawn(serve, ['-addr', `127.0.0.1:${port}`, '-public-url', base, '-data', data, '-log-dir', 'off', '-web', web, ...flags], { stdio: 'ignore', cwd: root });
  const kill = () => { try { server.kill('SIGKILL'); } catch { /* gone */ } };
  process.on('exit', kill);
  let page;
  try {
    for (let i = 0; i < 100; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch { /* not yet */ } await sleep(100); }
    page = await launch({ args: chrome(base) });
    const asked = [];
    await page.cdp('Network.enable');
    page.listen((d) => { if (d.method === 'Network.requestWillBeSent') asked.push(d.params.request.url); });
    await page.goto(`${base}/`);
    await page.waitFor('window.__app && __app.wasmOk === true', 60000);
    check(`the page is open at ${host}`, await page.eval('location.hostname') === host);
    const ok = await page.eval(`(__app.setProgram(${JSON.stringify(PROGRAM)}, {}), __app.runCheckNow().ok)`);
    check('the spoken program checks', ok, await page.eval('JSON.stringify(__app.report && __app.report.diagnostics)'));
    await page.eval('__app.ensureAudio() && true');
    await page.waitFor('__app.ctx && __app.ctx.state === "running"');
    await page.eval('(() => { const a = __app.ctx.createAnalyser(); a.fftSize = 2048; __app.master.connect(a); window.__peak = 0; const b = new Float32Array(2048); setInterval(() => { a.getFloatTimeDomainData(b); for (const x of b) window.__peak = Math.max(window.__peak, Math.abs(x)); }, 20); return true; })()');
    await body({ page, asked, base, port });
  } finally {
    if (page) await page.close();
    kill();
    fs.rmSync(data, { recursive: true, force: true });
  }
}
const toasts = (page) => page.eval("document.getElementById('toasts').textContent");
const plays = async (page) => {
  await page.waitFor("__app.driver.last && __app.driver.last.status && __app.driver.last.status.bar >= 2", 60000);
  await sleep(500);
  return page.eval('window.__peak');
};

if (!local) await run({
  host: 'beatscript.test',
  flags: [],
  chrome: (base) => ['--host-resolver-rules=MAP beatscript.test 127.0.0.1', `--unsafely-treat-insecure-origin-as-secure=${base}`],
  body: async ({ page, asked, port }) => {
    await page.click('#btn-play');
    await page.waitFor("/local only/.test(document.getElementById('toasts').textContent)", 60000);
    const said = await toasts(page);
    check('the page says that spoken samples are local only, and names the formant voice', /local only/.test(said) && /sing "hands up" on melody/.test(said), said);
    const peak = await plays(page);
    check('the rest of the program plays, and is heard', peak > 0.01, `peak ${peak}`);
    await sleep(3000);
    const bad = asked.filter((u) => /\/speech\/|\/speech(-worker|-voices)?\.js|phonon/i.test(new URL(u).pathname));
    check(`none of the ${asked.length} requests is for /speech/ or speech.js`, bad.filter((u) => !u.endsWith('/speech-voices.js')).length === 0, bad.join(' '));
    check('the watch works: it saw the page load its own modules', asked.some((u) => u.endsWith('/js/app.js')));
    for (const p of ['/speech/enabled', '/speech/NOTICE.md', '/speech/', '/%73peech/NOTICE.md']) {
      const r = await fetch(`http://127.0.0.1:${port}${p}`);
      check(`GET ${p} is 404`, r.status === 404, String(r.status));
    }
  },
});
else await run({
  host: 'localhost',
  flags: ['-local-speech'],
  chrome: () => [],
  body: async ({ page, asked }) => {
    await page.click('#btn-play');
    await page.waitFor("/generated by Phonon/.test(document.getElementById('toasts').textContent)", 240000);
    check('the clips are made, and the page says what made them', true);
    check('the speech files came from this server', asked.some((u) => /\/speech\/.+/.test(new URL(u).pathname)));
    const peak = await plays(page);
    check('the program plays', peak > 0.01, `peak ${peak}`);
    check('and never says that it cannot speak', !/local only/.test(await toasts(page)), await toasts(page));
  },
});
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
