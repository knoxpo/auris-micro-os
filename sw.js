const base = "/";
const name = 'auris-docs-' + "55830760bfc0";
const keep = ["","reference.json","manifest.webmanifest","icons/app-192.png","assets/index-CPbrAaRV.css","assets/auris-nano-light-CKfDkOWm.svg","assets/index-jclUf-wW.js","assets/auris-lite-light-Fiysj7hm.svg","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/use-search-D6zFh9tE-DbJS_yFx.js","assets/system-layers-BZOGXYIl.js","assets/priority-inheritance-B0dp2wTS.js","assets/url-BF81yL4m-Cs729U5G.js","assets/auris-edge-light-DFRmn04S.svg","assets/profiles-PWbpfsNn.js","assets/auris-micro-light-CuaWGBrT.svg","assets/rolldown-runtime-BLXQ4ufn.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/fetch-D7ICDhLn.js","assets/profiles-B9F3MzkM.js","assets/orama-static-DG9BSbKb.js","assets/__vite-browser-external-DfhPLc58.js","assets/priority-inheritance-BM04ygKl.js","assets/kit-D3S_JseQ.js","assets/__vite-browser-external-Cl_45dpB.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/esp32-memory-CSoa6wlM.js","assets/cli-emulator-DM5PCKLX.js","assets/boot-slots-CPktV71W.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/auris-micro-dark-0Bf1bFWW.svg","assets/auris-micro-plus-light-Dswca4F3.svg","assets/search-default-uuPnCfqd.js","assets/react-DFmRXFOZ.js","assets/jsx-runtime-DsDUoChv.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/mixedbread-DPsc5_Iv.js","assets/use-on-change-mR_vw-o9.js","assets/fetch-DP8FuI9l.js","assets/orama-cloud-legacy-DE9yibob.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/auris-nano-dark-DpjrkrWX.svg","assets/cli-emulator-XuykVZtH.js","assets/orama-cloud-CxI1hWVV.js","assets/system-layers-BK7R8APG.js","assets/auris-favicon-16-CD8fLyg9.png","assets/algolia-CnvZ2M2X.js","assets/auris-color-BnSPro7C.svg","assets/kernel-ready-queue-DMstky71.js","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/processor-C0uTVgCF.js"];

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
  // Every address of the site is the same app, which finds its page in reference.json.
  const page = request.mode === 'navigate' && !/\.[a-z]+$/.test(file);
  if (!page && !keep.includes(file)) return;
  event.respondWith(
    fetch(request).catch(async () => (await caches.match(page ? base : base + file, { cacheName: name })) || Response.error()),
  );
});
