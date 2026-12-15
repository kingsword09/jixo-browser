export async function ranges() {
  const size = 262147;
  const checks = [
    ["bytes=65531-196615", 206, 65531, 196616],
    ["bytes=262141-", 206, 262141, size],
    ["bytes=-4", 206, size - 4, size],
    ["bytes=262145-800000", 206, 262145, size],
    ["bytes=262147-", 416, 0, 0],
    ["bytes=262147-262156", 416, 0, 0],
    ["bytes=2-1", 200, 0, size],
    ["bytes=1-2,5-6", 200, 0, size],
    ["bytes=1-3", 200, 0, size, "HEAD"],
    ["bytes=1-3", 200, 0, size, "GET", '"unknown"'],
  ];
  return Promise.all(checks.map(async ([range, status, begin, end, method = "GET", validator]) => {
    const headers = {Range: range};
    if (validator) headers["If-Range"] = validator;
    const response = await fetch("/block.bin", {headers, method}).catch(error => {
      throw Error(method + " " + range + " fetch " + error);
    });
    const bytes = new Uint8Array(await response.arrayBuffer().catch(error => {
      throw Error(method + " " + range + " read " + response.status + " " + error);
    }));
    const expectedRange = status === 416 ? "bytes */" + size
      : status === 206 ? ("bytes " + begin + "-" + (end - 1) + "/" + size) : null;
    if (response.status !== status || response.headers.get("Content-Range") !== expectedRange ||
        response.headers.get("Accept-Ranges") !== "bytes" || response.headers.get("Content-Length") !== String(end - begin) ||
        bytes.length !== (method === "HEAD" ? 0 : end - begin) ||
        !bytes.every((byte, i) => byte === (i + begin) % 251)) {
      throw Error(JSON.stringify({range, method, status: response.status, length: bytes.length,
        headers: Object.fromEntries(response.headers.entries())}));
    }
    return [response.status, bytes.length];
  }));
}

export async function seek() {
  const video = document.createElement("video");
  video.preload = "auto";
  video.muted = true;
  document.body.appendChild(video);
  const waitFor = name => new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error("video " + name + " timeout")), 3500);
    video.addEventListener(name, () => { clearTimeout(timer); resolve(); }, {once:true});
    video.addEventListener("error", () => reject(Error(video.error?.message || "media error")), {once:true});
  });
  const frame = document.createElement("canvas");
  frame.width = 96;
  frame.height = 64;
  const ctx = frame.getContext("2d", {willReadFrequently:true});
  function pixels() {
    ctx.drawImage(video, 0, 0);
    return ctx.getImageData(0, 0, 96, 64).data;
  }
  try {
    const ready = waitFor("loadeddata");
    video.src = "/sample.webm";
    await ready;
    const first = pixels();
    const done = waitFor("seeked");
    video.currentTime = 0.75;
    await done;
    const after = pixels();
    const changed = after.reduce((n, value, i) => n + (value !== first[i]), 0);
    return {width:video.videoWidth, height:video.videoHeight, duration:video.duration,
      currentTime:video.currentTime, changed};
  } finally {
    video.removeAttribute("src");
    video.load();
    video.remove();
  }
}
