// Garde une copie de la page et du moteur de jeu : le site s'ouvre et se joue même sans connexion.
// @VERSION@ change à chaque mise à jour du jeu, ce qui fait recharger la copie.
const CACHE = 'perm-@VERSION@';
const COPIES = ['/', '/perm.wasm', '/api/figures', '/api/enigmes', '/api/decks'];
self.addEventListener('install', e => e.waitUntil(caches.open(CACHE).then(c => c.addAll(COPIES.map(u => new Request(u, {cache: 'reload'})))).then(() => self.skipWaiting())));
self.addEventListener('activate', e => e.waitUntil(caches.keys().then(l => Promise.all(l.filter(n => n.startsWith('perm-') && n != CACHE).map(n => caches.delete(n)))).then(() => self.clients.claim())));
self.addEventListener('fetch', e => {
  const u = new URL(e.request.url);
  if (e.request.method != 'GET' || u.origin != location.origin || !COPIES.includes(u.pathname)) return;
  const copie = () => caches.match(u.pathname, {ignoreSearch: true});
  e.respondWith(new Promise((ok, non) => {
    let fini = false;
    const secours = () => { if (!fini) copie().then(r => { if (r && !fini) { fini = true; ok(r); } }); };
    setTimeout(secours, 3500); // le serveur gratuit met parfois longtemps à se réveiller
    fetch(e.request).then(r => {
      if (r.ok) { const d = r.clone(); caches.open(CACHE).then(c => c.put(u.pathname, d)); if (!fini) { fini = true; ok(r); } }
      else copie().then(c => { if (!fini) { fini = true; ok(c || r); } });
    }, x => copie().then(c => { if (!fini) { fini = true; c ? ok(c) : non(x); } }));
  }));
});
