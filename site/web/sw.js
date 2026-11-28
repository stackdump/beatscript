// beatscript.app's service worker (R15): the installed app opens, edits and plays with no network, and never keeps
// anything that is not the site's own public shell.
//
// What it keeps:
// - the app shell, precached at install: `/`, and every file the server lists in ASSETS (js/, css/, icons/, the wasm and
//   its glue), each fetched at its versioned URL `/<path>?v=<ETag>` (R8: that URL names those bytes, immutable). The list
//   is not kept here: beatscript-serve writes it into this file as it serves it (site.rs `Static::sw_script`, from the
//   same `file_tag` that versions the URLs), so there is one source, and a changed file is a changed sw.js, which is how
//   the browser finds an update. Served by anything else, ASSETS stays null and this worker keeps nothing.
// - a copy of the public catalogue (/api/info, /api/examples, /api/instruments, /examples/<name>.beatscript), refreshed
//   from the network each time and read only when the network is gone.
//
// What it never keeps (route() answers 'pass' and the browser goes to the network as if there were no worker):
// anything not GET, other origins, a request carrying Authorization, the rest of /api/ (auth, devices, pair, session,
// programs, shares, render, compose, generate, private), /p/<cid> and its HTML, /.well-known/ (App Links, site doc),
// the docs, the radio, and every page but the shell. A response marked private or no-store is not kept either.
//
// Updates: a new worker installs in the background and waits. The page (js/pwa.js) offers a reload only while nothing
// plays; the worker takes over when the page says so ({type: 'skip-waiting'}), never by itself.

'use strict';

// Set by beatscript-serve: {version, files: [{path, v}]}. Keep the marker and the null after it as they are: the server
// replaces the two together, and site/test/pwa-unit.mjs checks there is exactly one.
const ASSETS = /*beatscript:assets*/null;

const SHELL_PREFIX = 'beatscript-shell-';
const DATA_CACHE = 'beatscript-public-data';
/** The pages that are the app itself (with any query or fragment): a navigation to one gets the precached `/`. */
const SHELL_PAGES = ['/', '/index.html', '/p'];
/** Public, CC0 catalogue the app reads at start: kept for offline, network first. */
const DATA_EXACT = ['/api/info', '/api/examples', '/api/instruments'];
const DATA_PREFIX = ['/examples/'];

/**
 * What to do with a request: 'shell' (the precached copy, cache first), 'page' (a shell page: the precached `/`, the
 * network when there is none), 'data' (network first, a public copy offline) or 'pass' (not handled: the network as usual).
 * Pure: {method, url, mode, headers: {get(name)}}, the worker's origin and ASSETS. Exported for site/test/pwa-unit.mjs.
 */
function route(req, origin, assets) {
  if (req.method !== 'GET') return { kind: 'pass', why: 'method' };
  let u;
  try { u = new URL(req.url); } catch { return { kind: 'pass', why: 'url' }; }
  if (u.origin !== origin) return { kind: 'pass', why: 'origin' };
  const auth = req.headers && typeof req.headers.get === 'function' ? req.headers.get('authorization') : null;
  if (auth) return { kind: 'pass', why: 'credentials' };
  const p = u.pathname;
  if (p.startsWith('/.well-known/')) return { kind: 'pass', why: 'well-known' };
  if (req.mode === 'navigate') {
    if (SHELL_PAGES.includes(p) && assets) return { kind: 'page' };
    return { kind: 'pass', why: 'page' };
  }
  if (assets) {
    const f = assets.files.find((a) => a.path === p);
    if (f) {
      // a versioned URL for other bytes than the precached ones (a newer server, an older page) is the network's
      const v = u.searchParams.get('v');
      if (v && v !== f.v) return { kind: 'pass', why: 'other-version' };
      return { kind: 'shell', key: `${f.path}?v=${f.v}` };
    }
  }
  if ((DATA_EXACT.includes(p) || DATA_PREFIX.some((d) => p.startsWith(d) && p.endsWith('.beatscript'))) && !u.search) return { kind: 'data' };
  return { kind: 'pass', why: 'not-kept' };
}

/** May this response be kept? Only a whole, plain, public 200 from this origin. */
function keepable(res) {
  if (!res || res.status !== 200 || res.type !== 'basic') return false;
  const cc = (res.headers.get('cache-control') || '').toLowerCase();
  return !/\b(private|no-store)\b/.test(cc);
}

const shellCache = () => `${SHELL_PREFIX}${ASSETS ? ASSETS.version : 'none'}`;

if (typeof self !== 'undefined' && typeof self.addEventListener === 'function' && self.registration) {
  self.addEventListener('install', (event) => {
    if (!ASSETS) return;
    event.waitUntil((async () => {
      const cache = await caches.open(shellCache());
      // all or nothing: a half-filled shell would play a page whose modules are missing offline
      const urls = ['/', ...ASSETS.files.map((f) => `${f.path}?v=${f.v}`)];
      await Promise.all(urls.map(async (url) => {
        const res = await fetch(url, { cache: url === '/' ? 'no-cache' : 'default' });
        if (!res.ok) throw new Error(`precache ${url}: ${res.status}`);
        await cache.put(url, res);
      }));
    })());
  });

  self.addEventListener('activate', (event) => {
    event.waitUntil((async () => {
      const keep = shellCache();
      for (const k of await caches.keys()) if (k.startsWith(SHELL_PREFIX) && k !== keep) await caches.delete(k);
      await self.clients.claim();
    })());
  });

  self.addEventListener('message', (event) => {
    if (event.data && event.data.type === 'skip-waiting') self.skipWaiting();
  });

  self.addEventListener('fetch', (event) => {
    const r = route(event.request, self.location.origin, ASSETS);
    if (r.kind === 'pass') return;
    if (r.kind === 'shell') {
      event.respondWith((async () => {
        const hit = await caches.match(r.key, { cacheName: shellCache(), ignoreVary: true });
        return hit || fetch(event.request);
      })());
      return;
    }
    if (r.kind === 'page') {
      // the precached `/`, not the network's: the page, its modules and the wasm it preloads are one version, so a newer
      // server never pairs a new wasm with old glue. A newer version arrives as a new worker (the update offer).
      event.respondWith((async () => {
        const hit = await caches.match('/', { cacheName: shellCache(), ignoreVary: true });
        return hit || fetch(event.request);
      })());
      return;
    }
    if (r.kind === 'data') {
      event.respondWith((async () => {
        try {
          const res = await fetch(event.request);
          if (keepable(res)) {
            const copy = res.clone();
            event.waitUntil(caches.open(DATA_CACHE).then((c) => c.put(event.request, copy)));
          }
          return res;
        } catch (e) {
          const hit = await caches.match(event.request, { cacheName: DATA_CACHE, ignoreVary: true });
          if (hit) return hit;
          throw e;
        }
      })());
    }
  });
}

// for the unit test (node:vm), which gives this file a `module`
if (typeof module !== 'undefined' && module) module.exports = { route, keepable, ASSETS, SHELL_PAGES, DATA_EXACT };
