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
// plays in any of the app's windows; the worker takes over when the page says so ({type: 'skip-waiting'}), never by
// itself, and every window then reloads to the new version (keeping the text in its editor) before the next sound.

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
 * Pure: {method, url, mode, headers: {get(name)}}, the worker's origin, ASSETS and the path of the window that asked
 * (null for a worker, or when it is not known). Exported for site/test/pwa-unit.mjs.
 */
function route(req, origin, assets, clientPath) {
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
  // a page that is not the shell (/radio, /embed/…, the docs) is the server's newest: so are its modules, never the
  // precached ones, which may be an older version (clientPath: the requesting window's path; null for a worker or unknown)
  if (clientPath != null && !SHELL_PAGES.includes(clientPath)) return { kind: 'pass', why: 'other-page' };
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

/**
 * Is a precache response the version it is filed under? beatscript-serve answers `/<path>?v=<v>` `immutable` only when v
 * is the ETag of the bytes it sends (site.rs `CACHE_PINNED`); a stale or newer v gets the current bytes, `no-cache`.
 * (The ETag itself will not do: the wasm's precompressed sidecar carries its own.)
 */
function sameVersion(res) {
  return !!res && /\bimmutable\b/i.test(res.headers.get('cache-control') || '');
}

/** The wasm `/` preloads (`data-beatscript-wasm`), as its v, or null. */
function preloadedWasm(html) {
  const m = /<link[^>]*data-beatscript-wasm[^>]*>/.exec(html || '');
  const v = m && /[?&]v=([0-9a-f]+)/.exec(m[0]);
  return v ? v[1] : null;
}

const shellCache = () => `${SHELL_PREFIX}${ASSETS ? ASSETS.version : 'none'}`;

if (typeof self !== 'undefined' && typeof self.addEventListener === 'function' && self.registration) {
  self.addEventListener('install', (event) => {
    if (!ASSETS) return;
    event.waitUntil((async () => {
      const name = shellCache();
      const cache = await caches.open(name);
      try {
        // all or nothing, and all one version: a file whose bytes are not the ones listed (a deploy half done: a stale or
        // newer v is answered with the current bytes) fails the install, and the browser tries again on a later visit
        await Promise.all(ASSETS.files.map(async (f) => {
          const url = `${f.path}?v=${f.v}`;
          const res = await fetch(url);
          if (!res.ok) throw new Error(`precache ${url}: ${res.status}`);
          if (!sameVersion(res)) throw new Error(`precache ${url}: the server has other bytes now`);
          await cache.put(url, res);
        }));
        const page = await fetch('/', { cache: 'no-cache' });
        if (!page.ok) throw new Error(`precache /: ${page.status}`);
        const wasm = ASSETS.files.find((f) => f.path === '/wasm/beatscript_bg.wasm');
        const pre = preloadedWasm(await page.clone().text());
        if (wasm && pre !== wasm.v) throw new Error(`precache /: it preloads wasm ${pre}, the list has ${wasm.v}`);
        await cache.put('/', page);
      } catch (e) {
        await caches.delete(name);
        throw e;
      }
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
        // which page asked: a window that is not the shell gets the network (route's clientPath)
        let clientPath = null;
        if (event.clientId) {
          try {
            const c = await self.clients.get(event.clientId);
            if (c && c.type === 'window') clientPath = new URL(c.url).pathname;
          } catch { /* unknown: the shell's */ }
        }
        if (clientPath != null && route(event.request, self.location.origin, ASSETS, clientPath).kind === 'pass') return fetch(event.request);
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
if (typeof module !== 'undefined' && module) module.exports = { route, keepable, sameVersion, preloadedWasm, ASSETS, SHELL_PAGES, DATA_EXACT };
