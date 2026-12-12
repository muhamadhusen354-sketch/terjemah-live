// Service worker: simpan kerangka aplikasi (app-shell) agar cepat dibuka.
// Data percakapan, API key, dan lisensi tidak pernah di-cache (tersimpan di localStorage).
const C = 'tl-web-v1.0';
const ASSETS = ['index.html', 'style.css', 'app.js', 'web.js', 'manifest.webmanifest', 'icon-192.png', 'icon-512.png'];

self.addEventListener('install', e => {
  e.waitUntil(
    caches.open(C)
      .then(c => Promise.all(ASSETS.map(a => c.add(a).catch(() => { /* lewati aset yang gagal */ }))))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', e => {
  e.waitUntil(
    caches.keys()
      .then(ks => Promise.all(ks.filter(k => k !== C).map(k => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', e => {
  const r = e.request;
  let u;
  try { u = new URL(r.url); } catch { return; }
  // Hanya tangani GET same-origin; panggilan API lintas-origin dilewatkan langsung.
  if (r.method !== 'GET' || u.origin !== location.origin) return;
  // Strategi jaringan dulu (selalu versi terbaru), cadangan dari cache bila offline.
  e.respondWith(
    fetch(r)
      .then(res => { const cp = res.clone(); caches.open(C).then(c => c.put(r, cp)); return res; })
      .catch(() => caches.match(r))
  );
});
