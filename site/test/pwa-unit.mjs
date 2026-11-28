// The installed app (R15) without a browser: the manifest, its icons, the service worker's routing table (sw.js run in
// node:vm) and the decisions in js/pwa-model.js.
//   node --test site/test/pwa-unit.mjs
// The browser round trip (install, worker, offline, update) is site/test/pwa-browser.mjs; that the worker's precache list
// is the server's versioned files is beatscript-serve's test `sw_script_lists_the_versioned_shell`.

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const read = (f) => fs.readFileSync(path.join(web, f), 'utf8');
const { sharedInput, withoutShare, updateOffer, shouldPersist, SHARE_PARAMS, UPDATE_TEXT, OFFLINE_TEXT, restoreRecord, restoreFrom } = await import(pathToFileURL(path.join(web, 'js', 'pwa-model.js')).href);
const { ICONS } = await import(pathToFileURL(path.join(here, '..', 'scripts', 'pwa-icons.mjs')).href);

const manifest = JSON.parse(read('manifest.webmanifest'));
const pngSize = (f) => { const b = fs.readFileSync(path.join(web, f)); assert.equal(b.toString('latin1', 1, 4), 'PNG', f); return [b.readUInt32BE(16), b.readUInt32BE(20)]; };

test('manifest: the app, its scope and its look are the site’s', () => {
  assert.equal(manifest.name, 'BeatScript');
  assert.equal(manifest.short_name, 'BeatScript');
  assert.equal(manifest.id, '/');
  assert.equal(manifest.start_url, '/');
  assert.equal(manifest.scope, '/');
  assert.equal(manifest.display, 'standalone');
  const css = read('css/beatscript.css');
  const html = read('index.html');
  // the theme is the page's: <meta name=theme-color>, the CSS's --panel; the splash is --bg
  assert.match(html, new RegExp(`<meta name="theme-color" content="${manifest.theme_color}">`));
  assert.match(css, new RegExp(`--panel: ${manifest.theme_color};`));
  assert.match(css, new RegExp(`--bg: ${manifest.background_color};`));
  // no install nag: nothing in the page listens for beforeinstallprompt
  for (const f of fs.readdirSync(path.join(web, 'js'))) assert.doesNotMatch(read(`js/${f}`), /beforeinstallprompt/, f);
});

test('manifest: share_target, launch_handler and links leave the Android app its /p links', () => {
  const st = manifest.share_target;
  assert.equal(st.action, '/');
  assert.equal(st.method, 'GET');
  assert.equal(st.enctype, 'application/x-www-form-urlencoded');
  assert.deepEqual(Object.values(st.params).sort(), [...SHARE_PARAMS].sort());
  assert.deepEqual(manifest.launch_handler.client_mode, ['focus-existing', 'auto']);
  // the native app claims /p and /pair through assetlinks.json: the installed web app does not compete for them
  assert.equal(manifest.handle_links, 'not-preferred');
  assert.equal(manifest.prefer_related_applications, false);
});

test('icons: every one the manifest and index.html name is there, at its size, and pwa-icons.mjs makes it', () => {
  const made = new Map(ICONS.map(([f, , n]) => [`/${f}`, n]));
  let maskable = 0;
  for (const ic of manifest.icons) {
    if (ic.type === 'image/svg+xml') { assert.ok(fs.existsSync(path.join(web, ic.src))); continue; }
    const [w, h] = pngSize(ic.src.slice(1));
    assert.equal(`${w}x${h}`, ic.sizes, ic.src);
    assert.equal(made.get(ic.src), w, `${ic.src} is not made by site/scripts/pwa-icons.mjs`);
    if (ic.purpose === 'maskable') maskable++;
  }
  assert.ok(maskable >= 1);
  assert.ok(manifest.icons.some((i) => i.sizes === '192x192') && manifest.icons.some((i) => i.sizes === '512x512'));
  const html = read('index.html');
  assert.match(html, /<link rel="manifest" href="\/manifest\.webmanifest">/);
  const apple = html.match(/<link rel="apple-touch-icon" href="\/([^"]+)">/);
  assert.ok(apple, 'apple-touch-icon');
  assert.deepEqual(pngSize(apple[1]), [180, 180]);
});

// sw.js is a classic worker script: run it with a `module` and no `self`, take its routing table
const sw = (() => {
  const src = read('sw.js');
  const ctx = { module: { exports: {} }, URL, console };
  vm.runInNewContext(src, ctx, { filename: 'sw.js' });
  return { src, ...ctx.module.exports };
})();

const ORIGIN = 'https://beatscript.app';
const V = 'a'.repeat(24);
const ASSETS = { version: 'test', files: [{ path: '/js/app.js', v: V }, { path: '/wasm/beatscript_bg.wasm', v: 'b'.repeat(24) }, { path: '/css/beatscript.css', v: 'c'.repeat(24) }] };
const req = (url, { method = 'GET', mode = 'cors', auth = null } = {}) => ({ method, url: url.startsWith('http') ? url : ORIGIN + url, mode, headers: { get: (k) => (k.toLowerCase() === 'authorization' ? auth : null) } });
const kind = (r, a = ASSETS) => sw.route(r, ORIGIN, a).kind;

test('sw.js: the server fills in the asset list; served by anything else it keeps nothing', () => {
  assert.equal(sw.src.split('/*beatscript:assets*/null').length, 2, 'exactly one marker');
  assert.equal(sw.ASSETS, null);
  assert.equal(kind(req('/', { mode: 'navigate' }), null), 'pass');
  assert.equal(kind(req('/js/app.js'), null), 'pass');
});

test('sw.js: never keeps private, sealed, paired, signed-in or /p/<cid> responses', () => {
  const cid = 'z' + '2'.repeat(40);
  const never = [
    '/api/auth/me', '/api/auth/token', '/api/auth/challenge', '/api/auth/clients', '/api/private/x', '/api/programs/' + cid,
    '/api/shares/' + cid, '/api/share', '/api/pair', '/api/pair/abc', '/api/devices', '/api/devices/abc/push', '/api/session',
    '/api/session/abc/queue', '/api/render/' + cid + '.opus', '/api/compose', '/api/generate', '/api/lineage/' + cid, '/api/station',
    '/api/beta/status', '/api/qr', '/api/open', '/api/check', '/api/fmt',
    '/p/' + cid, '/p/' + cid + '.beatscript', '/p/' + cid + '/tree', '/c/' + cid, '/.well-known/assetlinks.json',
    '/.well-known/beatscript-site', '/docs/cheatsheet', '/grammar', '/radio', '/privacy', '/sw.js', '/examples/x.beatscript?raw=1',
  ];
  for (const p of never) {
    assert.equal(kind(req(p)), 'pass', p);
    assert.equal(kind(req(p, { mode: 'navigate' })), 'pass', `${p} (navigate)`);
  }
  // credentials, other methods and other origins are the network's whatever the path
  assert.equal(kind(req('/api/info', { auth: 'Bearer x' })), 'pass');
  assert.equal(kind(req('/js/app.js', { auth: 'Bearer x' })), 'pass');
  for (const m of ['POST', 'PUT', 'DELETE', 'HEAD']) assert.equal(kind(req('/api/examples', { method: m })), 'pass', m);
  assert.equal(kind(req('https://cdn.example/js/app.js')), 'pass');
});

test('sw.js: the shell is precached and versioned; the public catalogue is network first', () => {
  for (const p of ['/', '/index.html', '/p', '/?cid=zabc', '/p#zabc.packed', '/?share_url=x']) assert.equal(kind(req(p, { mode: 'navigate' })), 'page', p);
  assert.deepEqual({ ...sw.route(req('/js/app.js'), ORIGIN, ASSETS) }, { kind: 'shell', key: `/js/app.js?v=${V}` });
  assert.equal(kind(req(`/wasm/beatscript_bg.wasm?v=${'b'.repeat(24)}`)), 'shell');
  // a URL for other bytes (a newer server than the precache) is the network's
  assert.equal(kind(req(`/wasm/beatscript_bg.wasm?v=${'0'.repeat(24)}`)), 'pass');
  for (const p of ['/api/info', '/api/examples', '/api/instruments', '/examples/first-beat.beatscript']) assert.equal(kind(req(p)), 'data', p);
  assert.equal(kind(req('/api/examples?q=1')), 'pass');
});

test('sw.js: a page that is not the shell gets the network for its modules too', () => {
  // /radio, /embed/<cid>, the docs: their HTML is the server's newest, so their modules must not be the precache's
  for (const page of ['/radio', '/radio/', '/embed/zabc', '/docs/cheatsheet', '/engine-test.html']) {
    assert.equal(sw.route(req('/js/app.js'), ORIGIN, ASSETS, page).kind, 'pass', page);
  }
  for (const page of ['/', '/p', '/index.html']) assert.equal(sw.route(req('/js/app.js'), ORIGIN, ASSETS, page).kind, 'shell', page);
  // a worker (the engine's composer, the render worker) or an unknown client: the shell's
  assert.equal(sw.route(req('/js/app.js'), ORIGIN, ASSETS, null).kind, 'shell');
});

test('sw.js: the install keeps only the listed version, and a page that preloads that wasm', () => {
  const res = (cc) => ({ headers: { get: (k) => (k === 'cache-control' ? cc : null) } });
  assert.equal(sw.sameVersion(res('public, max-age=31536000, immutable')), true);
  assert.equal(sw.sameVersion(res('no-cache')), false);
  assert.equal(sw.sameVersion(null), false);
  const v = 'f'.repeat(24);
  assert.equal(sw.preloadedWasm(`<head><link rel="preload" href="/wasm/beatscript_bg.wasm?v=${v}" as="fetch" type="application/wasm" crossorigin data-beatscript-wasm>\n</head>`), v);
  assert.equal(sw.preloadedWasm('<head></head>'), null);
});

test('restore: the editor’s text across the update’s reload, for two minutes', () => {
  const t0 = 1_000_000;
  const rec = restoreRecord({ text: '#! beatscript 2\nbpm 120', name: 'mine', cid: 'zabc' }, t0);
  assert.deepEqual(restoreFrom(rec, t0 + 1000), { text: '#! beatscript 2\nbpm 120', name: 'mine', cid: 'zabc' });
  assert.equal(restoreFrom(rec, t0 + 121000), null);
  assert.equal(restoreFrom(rec, t0 - 1), null);
  assert.equal(restoreFrom(restoreRecord({ text: '' }, t0), t0), null);
  assert.equal(restoreFrom('{nope', t0), null);
  assert.equal(restoreFrom(null, t0), null);
  assert.deepEqual(restoreFrom(restoreRecord({ text: 'x' }, t0), t0), { text: 'x', name: '', cid: null });
});

test('sw.js: keeps only a whole, public, same-origin 200', () => {
  const res = (status, cc = '', type = 'basic') => ({ status, type, headers: { get: (k) => (k === 'cache-control' ? cc : null) } });
  assert.equal(sw.keepable(res(200)), true);
  assert.equal(sw.keepable(res(200, 'no-cache')), true);
  assert.equal(sw.keepable(res(200, 'private, max-age=60')), false);
  assert.equal(sw.keepable(res(200, 'no-store')), false);
  assert.equal(sw.keepable(res(206)), false);
  assert.equal(sw.keepable(res(304)), false);
  assert.equal(sw.keepable(res(200, '', 'opaque')), false);
  assert.equal(sw.keepable(null), false);
});

test('sharedInput: a link, a /p/<CID>, a bare CID or a program’s text', () => {
  const q = (o) => new URLSearchParams(o);
  const cid = 'z' + 'Q'.repeat(46);
  assert.equal(sharedInput(q({})), null);
  assert.equal(sharedInput(q({ share_title: 'hello' })), null);
  assert.deepEqual(sharedInput(q({ share_url: `https://beatscript.app/p#${cid}.eJx` })), { kind: 'link', value: `https://beatscript.app/p#${cid}.eJx` });
  assert.deepEqual(sharedInput(q({ share_text: `listen to this: https://beatscript.app/p#${cid}.eJx.` })), { kind: 'link', value: `https://beatscript.app/p#${cid}.eJx` });
  assert.deepEqual(sharedInput(q({ share_url: `https://beatscript.app/p/${cid}` })), { kind: 'link', value: cid });
  assert.deepEqual(sharedInput(q({ share_url: `https://beatscript.app/p/${cid}.beatscript` })), { kind: 'link', value: cid });
  assert.deepEqual(sharedInput(q({ share_text: `cid ${cid}` })), { kind: 'link', value: cid });
  const prog = '#! beatscript 2\nbpm 120\n';
  assert.deepEqual(sharedInput(q({ share_text: prog, share_title: 'mine' })), { kind: 'program', text: prog.trim() });
  // the url field wins over a title
  assert.deepEqual(sharedInput(q({ share_title: 'x', share_url: `https://beatscript.app/p/${cid}` })), { kind: 'link', value: cid });
  assert.equal(sharedInput(null), null);
});

test('withoutShare: the address keeps everything but the share', () => {
  assert.equal(withoutShare('?share_url=x&share_text=y&share_title=z'), '');
  assert.equal(withoutShare('?mock=1&share_text=y'), '?mock=1');
  assert.equal(withoutShare(''), '');
});

test('updateOffer: never while it plays, never twice once declined', () => {
  assert.equal(updateOffer({ waiting: false, playing: false }), 'none');
  assert.equal(updateOffer({ waiting: true, playing: false, bannerBusy: false }), 'offer');
  assert.equal(updateOffer({ waiting: true, playing: true, bannerBusy: false }), 'wait');
  assert.equal(updateOffer({ waiting: true, playing: false, bannerBusy: true }), 'wait');
  assert.equal(updateOffer({ waiting: true, playing: false, declined: true }), 'none');
  assert.match(UPDATE_TEXT, /reload/);
  assert.match(OFFLINE_TEXT, /^Offline\./);
});

test('shouldPersist: once, and only when installed or signed in', () => {
  const base = { supported: true, persisted: false, asked: false, standalone: false, signedIn: false };
  assert.equal(shouldPersist(base), false);
  assert.equal(shouldPersist({ ...base, standalone: true }), true);
  assert.equal(shouldPersist({ ...base, signedIn: true }), true);
  assert.equal(shouldPersist({ ...base, signedIn: true, asked: true }), false);
  assert.equal(shouldPersist({ ...base, signedIn: true, persisted: true }), false);
  assert.equal(shouldPersist({ ...base, signedIn: true, supported: false }), false);
});
