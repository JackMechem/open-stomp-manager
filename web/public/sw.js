// Adds the two headers that give the Manager's page shared memory (GitHub Pages can't send them). It keeps nothing.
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
      headers.set("Cross-Origin-Embedder-Policy", "credentialless");
      headers.set("Cross-Origin-Resource-Policy", "same-origin");
      const empty = [101, 204, 205, 304].includes(a.status);
      return new Response(empty ? null : a.body, { status: a.status, statusText: a.statusText, headers });
    }),
  );
});
