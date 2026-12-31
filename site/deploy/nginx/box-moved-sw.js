// The last service worker of a box's old address (site/BOXES.md, "Moving a box from its old address"), served there as /sw.js.
// It deletes what the old one saved and removes itself, so the next visit goes to the network and follows the redirect.
// It has no fetch listener: while it lives, every request goes to the network. Prepared, not installed.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil((async () => {
  for (const k of await caches.keys()) await caches.delete(k);
  await self.registration.unregister();
})()));
