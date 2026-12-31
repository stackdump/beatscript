// The service worker of a box, shared by all of them. A box's own sw.js says NAME, V and FILES, then imports this.
//
// It keeps the box working with no network: the fresh copy when there is one, the saved copy when not. V is a hash of the files
// (site/scripts/boxes-stamp.mjs writes it), so a deploy that changes one is a new worker with a new cache. It answers for its own
// page and its own FILES and nothing else: BeatScript's worker (/sw.js, scope /) and its caches, and the other boxes', are not its
// business. A box that needs the network (the radio) says OFFLINE too: the one page to show when its own cannot be had; then its
// page is never saved. The menu on every box shows the other boxes' faces: with no network, a box that was visited has its own saved. Its caches start with "box-<name>-" and it deletes no others.
const PREFIX = `box-${NAME}-`;
const CACHE = PREFIX + V;
const HOME = new URL("./", self.location).pathname;
const FACE = /^\/boxes\/[a-z]+\/icons\/icon-192\.png$/;
const SAVED = FILES.map((f) => new URL(f, self.location).pathname);

// Only a plain 200 from this site may be saved: never a redirect (a hotel network's sign-in page) or an error.
const good = (r) => r.status === 200 && r.type === "basic" && !r.redirected;

self.addEventListener("install", (e) => {
  self.skipWaiting();
  // All or nothing: if one file cannot be had the install fails, and the previous worker and its cache stay.
  e.waitUntil((async () => {
    const got = await Promise.all(SAVED.map(async (u) => {
      const r = await fetch(u, { cache: "no-cache", redirect: "manual" });
      if (!good(r)) throw new Error("not saved: " + u);
      return [u, r];
    }));
    const c = await caches.open(CACHE);
    await Promise.all(got.map(([u, r]) => c.put(u, r)));
  })());
});

self.addEventListener("activate", (e) => e.waitUntil((async () => {
  for (const k of await caches.keys()) if (k.startsWith(PREFIX) && k !== CACHE) await caches.delete(k);
  await self.clients.claim();
})()));

self.addEventListener("fetch", (e) => {
  const q = e.request, u = new URL(q.url);
  if (q.mode === "navigate" && u.pathname === HOME && typeof OFFLINE === "string") {
    e.respondWith(fetch(q).catch(async (err) => { const r = await (await caches.open(CACHE)).match(new URL(OFFLINE, self.location).pathname); if (r) return r; throw err; }));
    return;
  }
  if (q.method === "GET" && u.origin === self.location.origin && FACE.test(u.pathname) && !SAVED.includes(u.pathname)) {
    e.respondWith(fetch(q).catch(async (err) => { const r = await caches.match(u.pathname); if (r) return r; throw err; }));
    return;
  }
  if (q.method !== "GET" || u.origin !== self.location.origin || !SAVED.includes(u.pathname)) return;
  if (q.mode === "navigate" && u.pathname !== HOME) return;
  e.respondWith(fetch(q).then((r) => {
    if (good(r)) { const k = r.clone(); e.waitUntil(caches.open(CACHE).then((c) => c.put(u.pathname, k))); }
    return r;
  }, async (err) => { const r = await (await caches.open(CACHE)).match(u.pathname); if (r) return r; throw err; }));
});
