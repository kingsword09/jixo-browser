self.addEventListener("install", event => event.waitUntil(self.skipWaiting()));
self.addEventListener("activate", event => event.waitUntil(self.clients.claim()));
self.addEventListener("fetch", event => {
  const path = new URL(event.request.url).pathname;
  if (path === "/probe-range") {
    event.respondWith(fetch("/block.bin", {headers: {Range: "bytes=249-252"}}));
  }
  if (path === "/probe-response") {
    event.respondWith(new Response("worker-intercepted"));
  }
});
