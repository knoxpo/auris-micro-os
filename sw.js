const base = "/";
const name = 'auris-docs-' + "5d7788061857";
const keep = ["","reference.json","manifest.webmanifest","icons/app-192.png","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/auris-micro-plus-light-Dswca4F3.svg","assets/kit-FfWbaheE.js","assets/__vite-browser-external-DfhPLc58.js","assets/stack-depth-D-hL5Ux5.js","assets/auris-nano-light-CKfDkOWm.svg","assets/fetch-D7ICDhLn.js","assets/auris-lite-light-Fiysj7hm.svg","assets/status-XZV4wdcZ.js","assets/cli-emulator-DE9CR97s.js","assets/auris-micro-light-CuaWGBrT.svg","assets/__vite-browser-external-Cl_45dpB.js","assets/profiles-DzHzIC1h.js","assets/search-elN_XQz9.js","assets/esp32-memory-DT9DK3hJ.js","assets/steady-pace-DbjH6CCf.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/search-default-DJOrBnxL.js","assets/queue-places-DyEFk-Ek.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/intro-5XklRvZC.js","assets/profiles-BBntf4iK.js","assets/lib-D9jrsymL.js","assets/button-events-CBh7IVG7.js","assets/processor-j0QlWlu-.js","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/url-BF81yL4m-Cs729U5G.js","assets/rolldown-runtime-BLXQ4ufn.js","assets/index-DEBA0pZw.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/kernel-ready-queue-BwYIqxy_.js","assets/system-layers-BrL5J6uo.js","assets/reference-BCjka-jW.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/jsx-runtime-DsDUoChv.js","assets/boot-slots-BdFvS6B0.js","assets/fetch-DP8FuI9l.js","assets/mixedbread-DPsc5_Iv.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/auris-micro-dark-0Bf1bFWW.svg","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/index-BL-yYpe6.css","assets/who-may-wait-CQysSRTN.js","assets/priority-inheritance-B0dp2wTS.js","assets/react-DFmRXFOZ.js","assets/orama-cloud-CxI1hWVV.js","assets/cli-emulator-O-ZE_JVS.js","assets/use-search-D6zFh9tE-CK3qESAj.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/orama-cloud-legacy-DE9yibob.js","assets/orama-static-VcAl3wdl.js","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/algolia-CnvZ2M2X.js","assets/priority-inheritance-BM04ygKl.js","assets/dist-B0xhhnq0.js","assets/auris-edge-light-DFRmn04S.svg","assets/system-layers-C_b1arrd.js","assets/code-BINusfqg.js","assets/auris-nano-dark-DpjrkrWX.svg","assets/hello-parts-DCigQANw.js"];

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
