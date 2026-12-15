import { checkFrames } from "./frames.js";
import { ranges, seek } from "./media.js";
const report = { origin: location.origin, secure: isSecureContext };
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
async function workerTest() {
  const worker = new Worker("./worker.js");
  const {port1, port2} = new MessageChannel();
  const input = new Uint8Array([41, 127, 255]);
  try {
    const result = new Promise((resolve, reject) => {
      port1.onmessage = event => resolve(Array.from(new Uint8Array(event.data)));
      worker.onerror = event => reject(new Error(event.message));
    });
    worker.postMessage({port: port2, data: input.buffer}, [port2, input.buffer]);
    report.detached = input.byteLength === 0;
    return await result;
  } finally {
    worker.terminate();
    port1.close();
  }
}
async function serviceWorkerTest() {
  const registration = await navigator.serviceWorker.register("/sw.js");
  try {
    await navigator.serviceWorker.ready;
    for (let retry = 0; retry < 30 && !navigator.serviceWorker.controller; retry++) await delay(50);
    const slice = await fetch("/probe-range");
    report.workerRange = [slice.status, slice.headers.get("Content-Range"),
      ...new Uint8Array(await slice.arrayBuffer())];
    return await (await fetch("/probe-response")).text();
  } finally {
    await registration.unregister();
  }
}
try {
  report.empty = !localStorage.getItem("test") && !document.cookie;
  localStorage.setItem("test", "42");
  document.cookie = "local=ok; Secure; SameSite=Strict; Path=/";
  const binary = await fetch("/%E6%B5%8B%E8%AF%95%20data.bin?revision=2");
  report.bytes = Array.from(new Uint8Array(await binary.arrayBuffer()));
  report.mime = binary.headers.get("Content-Type");
  report.serverPath = (await fetch("/usr/server/plaoc.server.js")).status;
  report.missing = (await fetch("/missing")).status;
  report.write = (await fetch("/index.html", {method:"POST", body:"no"})).status;
  report.frames = await checkFrames();
  report.ranges = await ranges();
  report.seek = await seek();
  report.worker = await workerTest();
  report.serviceWorker = await Promise.race([
    serviceWorkerTest().catch(error => error.toString()), delay(5000).then(() => "timeout")
  ]);
  window.bundleReport = report;
  document.title = "bundle-ready";
} catch (error) {
  document.title = "bundle-error " + error.toString();
}
