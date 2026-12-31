const base = "/";
const name = 'auris-docs-' + "d444edb34721";
const keep = ["","reference.json","manifest.webmanifest","icons/app-192.png","assets/auris-micro-plus-light-Dswca4F3.svg","assets/__vite-browser-external-Cl_45dpB.js","assets/__vite-browser-external-DfhPLc58.js","assets/orama-cloud-legacy-DE9yibob.js","assets/react-DFmRXFOZ.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/rolldown-runtime-BLXQ4ufn.js","assets/auris-nano-dark-DpjrkrWX.svg","assets/i18n-indONHgr.js","assets/auris-micro-light-CuaWGBrT.svg","assets/profiles-DzHzIC1h.js","assets/code-O6fWGn7J.js","assets/orama-static-DG9BSbKb.js","assets/status-XZV4wdcZ.js","assets/index-Dr0zj8oR.js","assets/url-BF81yL4m-Cs729U5G.js","assets/auris-nano-light-CKfDkOWm.svg","assets/fetch-DP8FuI9l.js","assets/boot-slots-BdFvS6B0.js","assets/esp32-memory-DT9DK3hJ.js","assets/reference-BCjka-jW.js","assets/who-may-wait-CQysSRTN.js","assets/mixedbread-DPsc5_Iv.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/auris-micro-dark-0Bf1bFWW.svg","assets/lib-D2BixOuJ.js","assets/auris-lite-light-Fiysj7hm.svg","assets/profiles-BBntf4iK.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/orama-cloud-CxI1hWVV.js","assets/use-search-D6zFh9tE-DbJS_yFx.js","assets/steady-pace-DbjH6CCf.js","assets/queue-places-DyEFk-Ek.js","assets/system-layers-C9SOh3Bv.js","assets/button-events-CBh7IVG7.js","assets/fetch-D7ICDhLn.js","assets/algolia-CnvZ2M2X.js","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/index-a7Cn4CWy.css","assets/cli-emulator-ngD7wryN.js","assets/processor-j0QlWlu-.js","assets/hello-parts-CDZfiJFn.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/kit-FfWbaheE.js","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/auris-edge-light-DFRmn04S.svg","assets/search-default-B8DdCwca.js","assets/jsx-runtime-DsDUoChv.js","assets/cli-emulator-Cn8kCDqP.js","assets/priority-inheritance-B0dp2wTS.js","assets/priority-inheritance-BM04ygKl.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/button-CEHadWTs.js","assets/kernel-ready-queue-BwYIqxy_.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/intro-5XklRvZC.js","assets/stack-depth-D-hL5Ux5.js","assets/system-layers-CwMhn4uw.js"];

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
