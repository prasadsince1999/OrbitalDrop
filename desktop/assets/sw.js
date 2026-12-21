self.addEventListener('install', (event) => {
  self.skipWaiting();
});
self.addEventListener('activate', (event) => {
  event.waitUntil(self.clients.claim());
});
self.addEventListener('fetch', (event) => {
  // Always hit LAN server directly; never serve stale dynamic API data
  event.respondWith(fetch(event.request));
});
