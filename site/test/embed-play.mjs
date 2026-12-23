#!/usr/bin/env node
// embed-play.mjs: the embed's Play and Stop (js/embed-player.js), in headless Chrome, by what comes out of it.
//
//   node site/test/embed-play.mjs [--web <another site/web>]
//
// Play sounds, Stop is silent, Play again sounds, and so does Play right after Stop. (Until 2026-12-23 Stop left the decks playing.)
// Skips (exit 0) without Chrome or a built module. CHROME=, BEATSCRIPT_CHROME_ARGS=--disable-audio-output where there is no sound card.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const at = process.argv.indexOf('--web');
const web = path.resolve(at < 0 ? path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'web') : process.argv[at + 1]);
const wasm = path.join(web, 'wasm', 'beatscript_bg.wasm');
if (!fs.existsSync(wasm)) { console.log('SKIP embed-play: no built module in site/web/wasm'); process.exit(0); }
if (!CHROME || !fs.existsSync(CHROME)) { console.log('SKIP embed-play: no Chrome here'); process.exit(0); }

const lang = await import(pathToFileURL(path.join(web, 'wasm', 'beatscript.js')).href);
lang.initSync({ module: await WebAssembly.compile(fs.readFileSync(wasm)) });
const program = JSON.parse(lang.beatscript_fmt('tempo 120\ndeck A: kick x x x x\n'));
const ld = JSON.stringify({ '@context': 'https://schema.org', '@type': 'Program', '@id': program.cid, text: program.canonical, name: 'four kicks' });
// what an embed's page holds for the player, and a tap on what reaches the speakers
const html = `<!doctype html><beatscript-view data-editor><script type="application/ld+json">${ld}</script></beatscript-view>
<button id="bsp-play"></button><i id="bsp-sec"></i><i id="bsp-bar"></i><i id="bsp-state"></i>
<script>
const connect = AudioNode.prototype.connect;
AudioNode.prototype.connect = function (to, ...rest) {
  if (to !== this.context.destination) return connect.call(this, to, ...rest);
  window.tap = this.context.createAnalyser();
  connect.call(this, tap);
  return connect.call(tap, to);
};
window.level = () => { if (!window.tap) return 0; const b = new Float32Array(2048); tap.getFloatTimeDomainData(b); return Math.max(...b.map(Math.abs)); };
</script><script type="module" src="/js/embed-player.js"></script>`;

const TYPES = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json', '.css': 'text/css' };
const server = http.createServer((req, res) => {
  const p = decodeURI(req.url.split('?')[0]);
  if (p === '/') { res.setHeader('content-type', 'text/html'); return res.end(html); }
  const file = path.join(web, path.normalize(p));
  if (!file.startsWith(web + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) { res.statusCode = 404; return res.end(); }
  res.setHeader('content-type', TYPES[path.extname(file)] || 'application/octet-stream');
  return res.end(fs.readFileSync(file));
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

let failed = 0;
const page = await launch({ width: 500, height: 300 });
const press = () => page.eval("document.getElementById('bsp-play').click()");
async function peak(ms) {
  let most = 0;
  for (const t = Date.now(); Date.now() - t < ms; await sleep(30)) most = Math.max(most, await page.eval('level()'));
  return most;
}
async function check(name, sounds) {
  await sleep(1200); // (the last hit's tail, or the first pass)
  const p = await peak(1200);
  const ok = sounds ? p > 0.05 : p < 0.001;
  console.log(`${ok ? '  ok  ' : ' FAIL '} ${name} (peak ${p.toFixed(3)})`);
  if (!ok) failed++;
}
try {
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitFor("!document.getElementById('bsp-play').disabled", 15000);
  await press();
  await page.waitFor('window.__bsp.playing', 15000);
  await check('Play sounds', true);
  await press();
  await check('Stop is silent', false);
  await press();
  await check('Play again sounds', true);
  await page.eval("(document.getElementById('bsp-play').click(), document.getElementById('bsp-play').click())");
  await check('Stop and Play at once sounds', true);
} catch (e) {
  failed++;
  console.log(` FAIL  embed-play (${e.message})`);
} finally {
  await page.close();
  server.close();
}
console.log(failed ? `embed-play: ${failed} FAILED` : 'embed-play: all ok');
process.exit(failed ? 1 : 0);
