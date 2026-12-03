// Keeps the app shell available so the installed app opens instantly.
// Always tries the network first; the cache is only a fallback. Live data
// (api/...) is never cached here; app.js keeps the last snapshot itself.
// Paths are relative to this file, so it works at / and under a path such
// as /dashboard/. The origin may be shared with other apps, so only the
// dashboard's own caches are ever deleted.
const CACHE = 'dash-shell-v2';
const SHELL = ['./', 'app.css', 'app.js', 'icon.svg', 'manifest.webmanifest'];
const API = new URL('api/', self.location).pathname;

self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(SHELL)).then(() => self.skipWaiting()));
});
self.addEventListener('activate', (e) => {
  e.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((k) => k.startsWith('dash-shell-') && k !== CACHE).map((k) => caches.delete(k)))));
  self.clients.claim();
});
self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith(API)) return;
  e.respondWith(
    fetch(e.request)
      .then((res) => {
        const copy = res.clone();
        caches.open(CACHE).then((c) => c.put(e.request, copy));
        return res;
      })
      .catch(() => caches.match(e.request))
  );
});
