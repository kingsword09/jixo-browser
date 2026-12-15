export async function checkFrames() {
  const url = new URL("/frame.html", location.href);
  const policy = (await fetch(url)).headers.get("Content-Security-Policy");
  const child = document.createElement("iframe");
  const opaque = document.createElement("iframe");
  opaque.sandbox = "allow-scripts";
  const result = {policy, sameOrigin: false, control: false, blocked: false};
  let timer, receive;
  try {
    await new Promise((resolve, reject) => {
      timer = setTimeout(() => reject(Error("unfinished frames " + JSON.stringify(result))), 3500);
      receive = event => {
        if (event.source === child.contentWindow && event.origin === location.origin &&
            event.data?.type === "app-child" && event.data.marker === "42") {
          result.sameOrigin = true;
        }
        if (event.source === opaque.contentWindow && event.origin === "null" &&
            event.data?.type === "frame-result") {
          result.control = event.data.control;
          result.blocked = !event.data.embedded;
          if (!result.control || !result.blocked) return reject(Error("sandbox " + JSON.stringify(result)));
        }
        if (result.sameOrigin && result.control && result.blocked) resolve();
      };
      window.addEventListener("message", receive);
      child.src = url;
      opaque.srcdoc = `<!doctype html><body><script>
        const control = document.createElement("iframe");
        const target = document.createElement("iframe");
        let executed = false;
        addEventListener("message", event => {
          if (event.source === target.contentWindow && event.data?.type === "app-child") executed = true;
          if (event.source === control.contentWindow && event.data === "pong") {
            parent.postMessage({type:"frame-result", control:true, embedded:executed}, "*");
          }
        });
        // Run a separate child's script after both load events. Its round trip
        // lets any message sent by the target during parsing arrive first.
        window.onload = () => control.contentWindow.postMessage("ping", "*");
        control.srcdoc = "<script>onmessage = () => parent.postMessage('pong', '*')<" + "/script>";
        target.src = ${JSON.stringify(url.href)};
        document.body.append(control, target);
      </script>`;
      document.body.append(child, opaque);
    });
    return result;
  } finally {
    clearTimeout(timer);
    window.removeEventListener("message", receive);
    child.remove();
    opaque.remove();
  }
}
