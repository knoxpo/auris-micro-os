const base = "/";
const name = 'auris-docs-' + "e0fdd832c295";
const keep = ["","os/simulator/index.html","reference.json","manifest.webmanifest","icons/app-192.png","assets/system-layers-ebYSApN3.js","assets/cli-emulator-O-ZE_JVS.js","assets/hello-parts-DCigQANw.js","assets/auris-micro-plus-light-Dswca4F3.svg","assets/__vite-browser-external-Cl_45dpB.js","assets/__vite-browser-external-DfhPLc58.js","assets/lib-D9jrsymL.js","assets/orama-cloud-legacy-DE9yibob.js","assets/index-DvRvx5dE.css","assets/react-DFmRXFOZ.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/rolldown-runtime-BLXQ4ufn.js","assets/auris-nano-dark-DpjrkrWX.svg","assets/preload-helper-DGPA861Y.js","assets/auris-micro-light-CuaWGBrT.svg","assets/profiles-DzHzIC1h.js","assets/orama-static-ak50Zi4H.js","assets/dist-B0xhhnq0.js","assets/status-XZV4wdcZ.js","assets/system-layers-Cqm9ZoMP.js","assets/url-BF81yL4m-Cs729U5G.js","assets/auris-nano-light-CKfDkOWm.svg","assets/fetch-DP8FuI9l.js","assets/x-cEZNEn0w.js","assets/boot-slots-BdFvS6B0.js","assets/esp32-memory-DT9DK3hJ.js","assets/reference-BCjka-jW.js","assets/index-0fd5f3pv.js","assets/who-may-wait-CQysSRTN.js","assets/tour-8yrTOGE8.js","assets/mixedbread-DPsc5_Iv.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/auris-micro-dark-0Bf1bFWW.svg","assets/auris-lite-light-Fiysj7hm.svg","assets/favicon-C7hcYIBf.svg","assets/session-qtIOpwMi.js","assets/profiles-BBntf4iK.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/search-CUEMlKLC.js","assets/orama-cloud-CxI1hWVV.js","assets/steady-pace-DbjH6CCf.js","assets/queue-places-DyEFk-Ek.js","assets/button-events-CBh7IVG7.js","assets/search-default-B9r4G-fL.js","assets/fetch-D7ICDhLn.js","assets/index-ma3gDuie.css","assets/algolia-CnvZ2M2X.js","assets/createLucideIcon-C3r3feP7.js","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/processor-j0QlWlu-.js","assets/index-CczSHVqq.js","assets/react-dom-DW4Kp2Eg.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/kit-FfWbaheE.js","assets/cli-emulator-DE9CR97s.js","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/auris-edge-light-DFRmn04S.svg","assets/jsx-runtime-DsDUoChv.js","assets/priority-inheritance-B0dp2wTS.js","assets/use-search-D6zFh9tE-BFAlrule.js","assets/sun-DsrSi3vC.js","assets/priority-inheritance-BM04ygKl.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/kernel-ready-queue-BwYIqxy_.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/intro-5XklRvZC.js","assets/stack-depth-D-hL5Ux5.js","assets/code-BINusfqg.js","assets/monitor-D9ixePcE.js"];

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
  const page = request.mode === 'navigate' && !/\.[a-z]+$/.test(file);
  if (!page && !keep.includes(file)) return;
  const kept = !page ? file : file.startsWith('os/simulator') ? 'os/simulator/index.html' : '';
  event.respondWith(
    fetch(request).catch(async () => (await caches.match(base + kept, { cacheName: name })) || Response.error()),
  );
});
