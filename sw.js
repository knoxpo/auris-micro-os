const base = "/";
const name = 'auris-docs-' + "387a3881af26";
const keep = ["","reference.json","manifest.webmanifest","icons/app-192.png","assets/auris-nano-light-CKfDkOWm.svg","assets/who-may-wait-CQysSRTN.js","assets/auris-lite-light-Fiysj7hm.svg","assets/processor-T-p3K9R0.js","assets/inter-latin-wght-normal-B-_oQOMI.woff2","assets/use-search-D6zFh9tE-DbJS_yFx.js","assets/priority-inheritance-B0dp2wTS.js","assets/url-BF81yL4m-Cs729U5G.js","assets/kernel-ready-queue-BwYIqxy_.js","assets/hello-parts-BLJ_ng7D.js","assets/auris-edge-light-DFRmn04S.svg","assets/auris-micro-light-CuaWGBrT.svg","assets/auris-dark-zsEe9m-Q.svg","assets/lib-D2BixOuJ.js","assets/button-CEHadWTs.js","assets/rolldown-runtime-BLXQ4ufn.js","assets/system-layers-ChNPMUXP.js","assets/index-xrDN0L4B.css","assets/index-BBqnJD_J.js","assets/steady-pace-CQjDhv1n.js","assets/auris-micro-os-light-CyygQ-rG.svg","assets/space-grotesk-latin-wght-normal-BhU9QXUp.woff2","assets/reference-DG52iDiD.js","assets/kit-FfWbaheE.js","assets/search-default-cAIeh2Go.js","assets/fetch-D7ICDhLn.js","assets/auris-light-D2S8MVH8.svg","assets/orama-static-DG9BSbKb.js","assets/__vite-browser-external-DfhPLc58.js","assets/priority-inheritance-BM04ygKl.js","assets/__vite-browser-external-Cl_45dpB.js","assets/profiles-DR43f3g-.js","assets/button-events-DrS8jucr.js","assets/auris-micro-plus-dark-WxH9xUK2.svg","assets/intro-93EUV5Oe.js","assets/cli-emulator-DM5PCKLX.js","assets/use-on-change-B2OVcpEU.js","assets/auris-lite-dark-Bgw8CT-l.svg","assets/remove-undefined-C_sjLeQT-CP3jfHCp.js","assets/auris-micro-dark-0Bf1bFWW.svg","assets/auris-micro-plus-light-Dswca4F3.svg","assets/react-DFmRXFOZ.js","assets/jsx-runtime-DsDUoChv.js","assets/auris-edge-dark-D4uO-XBa.svg","assets/stack-depth-DrQRbBun.js","assets/mixedbread-DPsc5_Iv.js","assets/fetch-DP8FuI9l.js","assets/orama-cloud-legacy-DE9yibob.js","assets/parse-CsgDThRb-DZie7YJW.js","assets/noto-sans-mono-latin-wght-normal-BOJxtwUa.woff2","assets/auris-nano-dark-DpjrkrWX.svg","assets/cli-emulator-XuykVZtH.js","assets/queue-places-DyEFk-Ek.js","assets/orama-cloud-CxI1hWVV.js","assets/boot-slots-BdFvS6B0.js","assets/auris-favicon-16-CD8fLyg9.png","assets/status-XZV4wdcZ.js","assets/algolia-CnvZ2M2X.js","assets/profiles-DNLhh83U.js","assets/auris-color-BnSPro7C.svg","assets/system-layers-CBahY4mb.js","assets/auris-micro-os-dark-CrG7kGbr.svg","assets/code-O6fWGn7J.js","assets/esp32-memory-CYSBqwA-.js"];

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
