// Adds the two headers that give the Manager's page shared memory (GitHub Pages can't send them). It keeps nothing.
// (Apple's engine doesn't know "credentialless": it needs "require-corp", with which other sites' pictures don't load.
// Chrome's and Firefox's names on an iPhone or iPad, CriOS and FxiOS, are Apple's engine too)
const EMBEDDER = /Chrom(e|ium)\/|Firefox\//.test(self.navigator.userAgent) ? "credentialless" : "require-corp";
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => {
  const r = e.request;
  if (new URL(r.url).origin !== location.origin || (r.cache === "only-if-cached" && r.mode !== "same-origin")) return;
  e.respondWith(
    fetch(r).then((a) => {
      if (a.status === 0) return a;
      const headers = new Headers(a.headers);
      headers.set("Cross-Origin-Opener-Policy", "same-origin");
      headers.set("Cross-Origin-Embedder-Policy", EMBEDDER);
      headers.set("Cross-Origin-Resource-Policy", "same-origin");
      const empty = [101, 204, 205, 304].includes(a.status);
      return new Response(empty ? null : a.body, { status: a.status, statusText: a.statusText, headers });
    }),
  );
});
