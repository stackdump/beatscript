#!/usr/bin/env node
// The installed app's round trip in headless Chrome (R15), against the real beatscript-serve, which writes the
// service worker's precache list (site.rs Static::sw_script):
//
//   1. install: the manifest parses, Chrome reports no installability error, the worker controls the page
//   2. precache = the server's list: every /<path>?v=<ETag> sw.js names is in the shell cache, and nothing else is
//   3. never kept: signed-in, private, paired, sealed and /p/<cid> responses are in no cache after the page asked for them
//   4. offline: with the server stopped and the network off, a reload opens the app from the cache, the engine loads,
//      an example opens and checks, and the offline notice shows
//   5. update: a changed file is a changed worker; it waits, the offer does not show while a program plays in this or
//      another window, shows once all have stopped, and Reload brings every window to the new version (new cache, the
//      old one gone) with the editor's text kept
//   6. share: /?share_text=<a program> puts that program in the editor and takes the share out of the address
//
//   node site/test/pwa-browser.mjs --bin target/release/beatscript-serve [--wasm site/web/wasm]
//   CHROME=/usr/bin/google-chrome (cdp.mjs's default is the Mac's)
//
// The site is copied to a temp directory (so step 5 can change a file), with the built wasm from --wasm (default
// site/web/wasm, else ../beatscript/site/web/wasm). Exit 1 if a check failed or the page logged an error.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import net from 'node:net';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.join(here, '..', '..');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const BIN = arg('bin', process.env.BEATSCRIPT_SERVE || path.join(repo, 'target', 'release', 'beatscript-serve'));
const WASM = arg('wasm', [path.join(repo, 'site', 'web', 'wasm'), path.join(repo, '..', 'beatscript', 'site', 'web', 'wasm')].find((d) => fs.existsSync(path.join(d, 'beatscript_bg.wasm'))));

const results = [];
const check = (name, ok, detail = '') => { results.push({ name, ok }); console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); };

const freePort = () => new Promise((res, rej) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); s.on('error', rej); });

// the site, copied, with the wasm
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'beatscript-pwa-'));
const web = path.join(tmp, 'web');
fs.cpSync(path.join(repo, 'site', 'web'), web, { recursive: true });
if (!WASM) { console.error('no built wasm: pass --wasm <dir with beatscript_bg.wasm>'); process.exit(2); }
fs.rmSync(path.join(web, 'wasm'), { recursive: true, force: true });
fs.cpSync(WASM, path.join(web, 'wasm'), { recursive: true });
const data = path.join(tmp, 'data');
fs.mkdirSync(data);

const port = await freePort();
const ORIGIN = `http://127.0.0.1:${port}`;
let server = null;
async function startServer() {
  server = spawn(BIN, ['-addr', `127.0.0.1:${port}`, '-data', data, '-web', web, '-examples', path.join(repo, 'site', 'examples'), '-log-dir', 'off', '-card-meta', 'true', '-public-url', ORIGIN], { stdio: ['ignore', 'ignore', 'pipe'] });
  let err = '';
  server.stderr.on('data', (d) => { err += d; });
  for (let i = 0; i < 200; i++) {
    try { const r = await fetch(`${ORIGIN}/api/info`); if (r.ok) return; } catch { /* not yet */ }
    await sleep(100);
  }
  throw new Error(`beatscript-serve did not come up: ${err.slice(-2000)}`);
}
async function stopServer() {
  if (!server) return;
  const s = server;
  server = null;
  const gone = new Promise((r) => s.once('exit', r));
  s.kill('SIGTERM');
  await Promise.race([gone, sleep(3000)]);
}
const assetsOf = (src) => { const m = src.match(/const ASSETS = (\{.*?\});\n/s); return m ? JSON.parse(m[1]) : null; };

await startServer();
const page = await launch({ width: 1280, height: 800 });
const done = async (code) => { try { await page.close(); } catch { /* gone */ } await stopServer(); fs.rmSync(tmp, { recursive: true, force: true }); process.exit(code); };
process.on('unhandledRejection', async (e) => { console.error(e); await done(1); });

const pwa = () => page.eval('JSON.stringify(window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || null)').then((s) => JSON.parse(s));
/** A second window of the same browser (same profile, so the same worker): {eval, waitFor, close}. */
async function openTab(url) {
  const t = await (await fetch(`http://127.0.0.1:${page.port}/json/new?${url}`, { method: 'PUT' })).json();
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('tab socket')); });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && pending.has(d.id)) { const { res, rej } = pending.get(d.id); pending.delete(d.id); if (d.error) rej(new Error(d.error.message)); else res(d.result); } };
  const cdp = (method, params = {}) => new Promise((res, rej) => { const i = ++id; pending.set(i, { res, rej }); ws.send(JSON.stringify({ id: i, method, params })); });
  const tab = {
    async eval(expression, awaitPromise = false) { const r = await cdp('Runtime.evaluate', { expression, awaitPromise, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.text); return r.result.value; },
    async waitFor(expr, ms = 15000) { const t0 = Date.now(); for (;;) { let v; try { v = await tab.eval(expr); } catch { v = false; } if (v) return v; if (Date.now() - t0 > ms) throw new Error(`tab: timeout waiting for ${expr}`); await sleep(100); } },
    async close() { try { await fetch(`http://127.0.0.1:${page.port}/json/close/${t.id}`); } catch { /* gone */ } try { ws.close(); } catch { /* closed */ } },
  };
  return tab;
}
const ready = (ms = 30000) => page.waitFor('!!(window.__app && window.__app.beatscript && window.__app.editor && window.__app.editor.text.length > 0)', ms);

try {
  // ---- 1. install ----
  await page.goto(`${ORIGIN}/`);
  await ready();
  await page.waitFor('!!navigator.serviceWorker.controller', 30000);
  const manifest = await page.cdp('Page.getAppManifest');
  check('1. the manifest parses with no error', manifest.errors.length === 0 && /BeatScript/.test(manifest.data || ''), JSON.stringify(manifest.errors));
  const inst = await page.cdp('Page.getInstallabilityErrors');
  check('1. Chrome finds the app installable', inst.installabilityErrors.length === 0, JSON.stringify(inst.installabilityErrors));
  const st1 = await pwa();
  check('1. the worker is registered and controls the page', st1 && st1.registered && st1.controlled, JSON.stringify(st1));
  check('1. no update is offered on a first install', st1 && !st1.offered && !st1.waiting, JSON.stringify(st1));

  // ---- 2. precache = the server's list ----
  const swSrc = await (await fetch(`${ORIGIN}/sw.js`)).text();
  const assets = assetsOf(swSrc);
  check('2. the server wrote the list into sw.js', !!(assets && assets.files.length > 40), swSrc.slice(0, 200));
  const keys = JSON.parse(await page.eval(`(async () => { const out = {}; for (const k of await caches.keys()) { const c = await caches.open(k); out[k] = (await c.keys()).map((r) => { const u = new URL(r.url); return u.pathname + u.search; }); } return JSON.stringify(out); })()`, true));
  const shellName = `beatscript-shell-${assets.version}`;
  const want = ['/', ...assets.files.map((f) => `${f.path}?v=${f.v}`)].sort();
  const got = (keys[shellName] || []).slice().sort();
  check('2. the shell cache holds exactly the list, at its versioned URLs', JSON.stringify(got) === JSON.stringify(want), `missing ${want.filter((u) => !got.includes(u)).slice(0, 5)} extra ${got.filter((u) => !want.includes(u)).slice(0, 5)}`);
  const wasmV = assets.files.find((f) => f.path === '/wasm/beatscript_bg.wasm');
  const html = await (await fetch(`${ORIGIN}/`)).text();
  check('2. the page preloads the wasm the worker precached', !!wasmV && html.includes(`/wasm/beatscript_bg.wasm?v=${wasmV.v}`));

  // ---- 3. never kept ----
  await page.eval(`(async () => {
    const paths = ['/api/auth/me', '/api/auth/clients', '/api/devices', '/api/pair', '/api/session', '/api/private/x', '/api/programs/zNotACid', '/.well-known/assetlinks.json', '/docs/cheatsheet', '/api/info', '/api/examples'];
    for (const p of paths) { try { await fetch(p); } catch {} }
    try { await fetch('/api/info', { headers: { Authorization: 'Bearer test' } }); } catch {}
    try { await fetch('/api/check', { method: 'POST', body: '{}' }); } catch {}
  })()`, true);
  await sleep(500);
  const keys2 = JSON.parse(await page.eval(`(async () => { const out = {}; for (const k of await caches.keys()) { const c = await caches.open(k); out[k] = (await c.keys()).map((r) => new URL(r.url).pathname); } return JSON.stringify(out); })()`, true));
  const all = Object.values(keys2).flat();
  const bad = all.filter((p) => /^\/api\/(auth|devices|pair|session|private|programs|shares|render|compose|generate|check)|^\/\.well-known\/|^\/p\/|^\/docs\//.test(p));
  check('3. no signed-in, private, paired, sealed or /p/<cid> response is in any cache', bad.length === 0, bad.join(' '));
  check('3. the public catalogue is kept for offline', (keys2['beatscript-public-data'] || []).includes('/api/info') && (keys2['beatscript-public-data'] || []).includes('/api/examples'), JSON.stringify(keys2['beatscript-public-data']));
  check('3. only the shell and the public catalogue caches exist', Object.keys(keys2).every((k) => k === shellName || k === 'beatscript-public-data'), Object.keys(keys2).join(' '));

  // open an example while online, so its text is kept too
  const exName = await page.eval(`(async () => { const a = window.__app; const ex = a.examples[0]; await a.loadExample(ex.name, { quiet: true }); return ex.name; })()`, true);

  // ---- 4. offline ----
  await stopServer();
  await page.cdp('Network.enable');
  await page.cdp('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await page.goto(`${ORIGIN}/`);
  let offlineOk = true;
  try { await ready(30000); } catch { offlineOk = false; }
  check('4. offline, the app opens from the cache and the engine module loads', offlineOk);
  const off = JSON.parse(await page.eval(`(async () => { const a = window.__app; let opened = false, err = ''; try { await a.loadExample(${JSON.stringify(exName)}, { quiet: true }); opened = !!(a.report && a.report.ok); } catch (e) { err = String(e && e.message || e); } return JSON.stringify({ opened, err, banner: document.getElementById('banner').textContent, cls: document.getElementById('banner').className, examples: a.examples.length }); })()`, true));
  check('4. offline, an example opened online opens again and checks', off.opened, JSON.stringify(off));
  check('4. offline, the examples list is there', off.examples > 0, JSON.stringify(off));
  check('4. the offline notice shows', /^Offline\./.test(off.banner) && /offline/.test(off.cls), JSON.stringify(off));
  await page.cdp('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await startServer();
  await page.goto(`${ORIGIN}/`);
  await ready();

  // ---- 5. update, across two windows of the app ----
  const v1 = assets.version;
  const tabB = await openTab(`${ORIGIN}/`);
  await tabB.waitFor('!!(window.__app && window.__app.beatscript && window.__app.editor && window.__app.editor.text.length > 0) && !!navigator.serviceWorker.controller', 30000);
  // A's editor carries an edit that must outlive the update's reload
  await page.eval(`window.__app.editor.setText(window.__app.editor.text + '\\n# edited before the update\\n')`);
  fs.appendFileSync(path.join(web, 'js', 'pwa-model.js'), `\n// update round trip ${Date.now()}\n`);
  const assets2 = assetsOf(await (await fetch(`${ORIGIN}/sw.js`)).text());
  check('5. a changed file is a changed worker', assets2.version !== v1);
  const playIn = (t) => t.eval(`(async () => { const a = window.__app; try { await a.play('eval'); } catch {} for (let i = 0; i < 50 && !a.isPlaying(); i++) await new Promise((r) => setTimeout(r, 100)); return a.isPlaying(); })()`, true);
  const offered = () => page.eval(`(window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || {}).offered === true`);
  // A plays, then B plays: the offer must wait for both to stop
  const aPlays = await playIn(page);
  const bPlays = await playIn(tabB);
  await page.eval(`navigator.serviceWorker.getRegistration().then((r) => r.update())`, true);
  await page.waitFor(`(window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || {}).waiting === true`, 30000).catch(() => {});
  const during = await pwa();
  if (aPlays && bPlays) {
    check('5. while this window plays, the update waits and is not offered', during.waiting && !during.offered, JSON.stringify(during));
    await page.eval(`window.__app.stop()`);
    await sleep(1500);
    check('5. while another window still plays, it is not offered either', !(await offered()), JSON.stringify(await pwa()));
    await tabB.eval(`window.__app.stop()`);
  } else {
    check('5. (no audio here: the playing cases were not exercised)', true, `${aPlays} ${bPlays}`);
    await page.eval(`window.__app.stop()`);
  }
  await page.waitFor(`(window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || {}).offered === true`, 10000).catch(() => {});
  const after = await pwa();
  const bannerTxt = await page.eval(`document.getElementById('banner').className + ' ' + document.getElementById('banner').textContent`);
  check('5. once every window has stopped, the update is offered', after.offered && /update/.test(bannerTxt) && /new version/.test(bannerTxt), `${JSON.stringify(after)} ${bannerTxt}`);
  await tabB.eval(`window.__beforeUpdate = 1`);
  const reloaded = new Promise((res) => { const stop = page.listen((d) => { if (d.method === 'Page.loadEventFired') { stop(); res(true); } }); setTimeout(() => res(false), 20000); });
  await page.eval(`[...document.querySelectorAll('#banner button')].find((b) => b.textContent === 'Reload').click()`);
  check('5. Reload reloads the page', await reloaded);
  await ready();
  await page.waitFor('!!navigator.serviceWorker.controller', 30000);
  const names = JSON.parse(await page.eval(`caches.keys().then((k) => JSON.stringify(k))`, true));
  check('5. the new version is the cache, the old one is gone', names.includes(`beatscript-shell-${assets2.version}`) && !names.includes(`beatscript-shell-${v1}`), names.join(' '));
  const pwaJs = await page.eval(`fetch('/js/pwa-model.js').then((r) => r.text())`, true);
  check('5. the page now runs the new files', /update round trip/.test(pwaJs));
  const kept = JSON.parse(await page.eval(`JSON.stringify({ edited: window.__app.editor.text.includes('# edited before the update'), restored: (window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || {}).restored })`));
  check('5. the edit in the editor outlived the reload', kept.edited && kept.restored, JSON.stringify(kept));
  let bReloaded = false;
  for (let i = 0; i < 100 && !bReloaded; i++) { try { bReloaded = (await tabB.eval('window.__beforeUpdate === undefined && !!(window.__app && window.__app.beatscript)')) === true; } catch { /* navigating */ } if (!bReloaded) await sleep(200); }
  check('5. the other window reloaded to the new version too', bReloaded);
  await tabB.close();

  // ---- 6. share ----
  const prog = '#! beatscript 2\n# shared into the app\n' + (await (await fetch(`${ORIGIN}/examples/${exName}.beatscript`)).text()).replace(/^#![^\n]*\n/, '');
  await page.goto(`${ORIGIN}/?share_title=x&share_text=${encodeURIComponent(prog)}`);
  await ready();
  const shared = JSON.parse(await page.eval(`JSON.stringify({ text: window.__app.editor.text, search: location.search, st: (window.__beatscript && window.__beatscript.pwa || window.__beatscriptPwa || {}).shared })`));
  check('6. a shared program is in the editor', shared.text.includes('# shared into the app') && shared.st === 'program', JSON.stringify({ ...shared, text: shared.text.slice(0, 80) }));
  check('6. the share is out of the address', shared.search === '', shared.search);

  const errs = page.logs.filter((l) => (l.type === 'error' || l.type === 'exception' || l.type === 'log.error') && !/ERR_INTERNET_DISCONNECTED|Failed to fetch|net::ERR_|status of 404|status of 401/.test(l.text));
  check('no console error or CSP violation', errs.length === 0, errs.slice(0, 5).map((l) => l.text).join(' | '));
} catch (e) {
  check('the run finished', false, String(e && e.stack || e));
}
const failed = results.filter((r) => !r.ok).length;
console.log(`\n${results.length - failed}/${results.length} ok`);
await done(failed ? 1 : 0);
