/**
 * The service worker of the built site. Pages and data come from the network when there is one, so
 * nobody reads an old page while online. Files under assets/ have their content in their name, so
 * the kept copy is always right.
 */
export const worker = (base: string, version: string, keep: string[]) => `
const base = ${JSON.stringify(base)};
const name = 'auris-docs-' + ${JSON.stringify(version)};
const keep = ${JSON.stringify(keep)};

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(name).then((cache) => cache.addAll(keep.map((file) => new Request(base + file, { cache: 'no-cache' })))));
});

// This runs when no page uses the old version any more. Other sites on this host keep their caches.
self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys().then((all) => Promise.all(all.filter((one) => one.startsWith('auris-docs-') && one !== name).map((one) => caches.delete(one)))),
  );
});

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin || !url.pathname.startsWith(base)) return;
  const file = url.pathname.slice(base.length);
  if (file.startsWith('assets/')) {
    event.respondWith(caches.match(request).then((kept) => kept || fetch(request)));
    return;
  }
  // Every address of the site is the same app, which finds its page in reference.json. Only the simulation of Auris OS is another one.
  const page = request.mode === 'navigate' && !/\\.[a-z]+$/.test(file);
  if (!page && !keep.includes(file)) return;
  const kept = !page ? file : file.startsWith('os/simulator') ? 'os/simulator/index.html' : '';
  event.respondWith(
    fetch(request).catch(async () => (await caches.match(base + kept, { cacheName: name })) || Response.error()),
  );
});
`.trimStart();
