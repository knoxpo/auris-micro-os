const base = "/auris-micro-os/";
const name = 'auris-docs-' + "480bfd68812d";
const keep = ["","reference.json","manifest.webmanifest","icons/app-192.png","assets/url-BF81yL4m-INTeTilP.js","assets/auris-nano-light-CKfDkOWm.svg","assets/auris-lite-light-Fiysj7hm.svg","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/cli-emulator-CJCBYffZ.js","assets/auris-edge-light-DFRmn04S.svg","assets/cli-emulator-CTbBzclf.js","assets/index-CRxXQvbf.css","assets/auris-micro-light-CuaWGBrT.svg","assets/search-default-ClRNEtsy.js","assets/bluetooth-C_N9twL7.svg","assets/profiles-B8m96A7h.js","assets/rolldown-runtime-BLXQ4ufn.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/use-on-change-C0cxgo3D.js","assets/profiles-D87eBpE5.js","assets/fetch-GJOCr_xd.js","assets/__vite-browser-external-DfhPLc58.js","assets/kit-D3S_JseQ.js","assets/__vite-browser-external-Cl_45dpB.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/esp32-memory-CSoa6wlM.js","assets/orama-static-iAJHL9BU.js","assets/use-search-D6zFh9tE-CrSyx_rw.js","assets/system-layers-VJvCvErQ.js","assets/boot-slots-CPktV71W.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/auris-micro-dark-0Bf1bFWW.svg","assets/auris-micro-plus-light-Dswca4F3.svg","assets/react-DFmRXFOZ.js","assets/jsx-runtime-DsDUoChv.js","assets/fetch-qAFyXV_-.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/mixedbread-DPsc5_Iv.js","assets/orama-cloud-legacy-DE9yibob.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/auris-nano-dark-DpjrkrWX.svg","assets/orama-cloud-CxI1hWVV.js","assets/index-pDyzkpMc.js","assets/auris-favicon-16-CD8fLyg9.png","assets/algolia-CnvZ2M2X.js","assets/auris-color-BnSPro7C.svg","assets/kernel-ready-queue-DMstky71.js","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/processor-C0uTVgCF.js","assets/system-layers-D1PPb12W.js"];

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
