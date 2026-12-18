#!/usr/bin/env python3
"""Compare foreground CEF frame cadence during deterministic native resizes."""

import argparse
import hashlib
import http.server
import json
from math import ceil
from pathlib import Path
import platform
import re
import runpy
import statistics
import subprocess
import tempfile
import threading
import time
from uuid import uuid4

METRICS = runpy.run_path(str(Path(__file__).with_name("measure-macos.py")))

PAGE = b"""<!doctype html><meta charset=utf-8><title>Fde2e motion fixture</title>
<style>body{font:24px system-ui;color:#284a7b;background:#d9f1ff;margin:6%}
progress{width:100%}</style><p>Fde2e Browser</p><progress max=240></progress>
<script>
if (new URL(location.href).searchParams.get("tab")==="10") {
  const frames=[], sizes=[], progress=document.querySelector("progress");
  let recording=false;
  onresize=()=>{if(recording)sizes.push([performance.now(),innerWidth])};
  function tick(t) {
    if(!recording)return;
    frames.push([t,performance.now()]);
    progress.value=frames.length;
    requestAnimationFrame(tick);
  }
  (async()=>{
    await fetch("start");
    recording=true;
    requestAnimationFrame(tick);
    await fetch("end");
    recording=false;
    const response=await fetch("result",{method:"POST",body:JSON.stringify({
      frames,sizes,final:innerWidth,visible:document.visibilityState
    })});
    if(response.ok) document.title="fde2e-renderer-ready";
  })();
}
</script>"""


class Fixture(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        route = self.path.split("?", 1)[0]
        if route == self.server.path:
            data = PAGE
        elif route == self.server.path + "start":
            self.server.ready.set()
            if not self.server.start.wait(15):
                return self.send_error(408)
            data = b""
        elif route == self.server.path + "end":
            self.server.recording.set()
            if not self.server.stop.wait(15):
                return self.send_error(408)
            data = b""
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        if self.path != self.server.path + "result" or not 0 < length < 100000:
            return self.send_error(400)
        self.server.result = json.loads(self.rfile.read(length))
        self.send_response(200)
        self.end_headers()


def summarize(result):
    frames, sizes = result["frames"], result["sizes"]
    if (result["visible"] != "visible" or len(sizes) < 90 or result["final"] != 1100
            or min(w for _, w in sizes) > 715 or max(w for _, w in sizes) < 1085):
        raise ValueError(f"Incomplete resize sweep, {len(sizes)} events, final width {result['final']}")
    # Use actual callback wall times, clipped to the viewport changes. Exclude
    # helper startup and shutdown intervals. Retain each callback interval.
    active = [now for _, now in frames if sizes[0][0] <= now <= sizes[-1][0]]
    gaps = [b-a for a, b in zip(active, active[1:])]
    if len(gaps) < 30 or sum(gaps) < 3200 or min(gaps) < 0:
        raise ValueError("Incomplete foreground frame series")
    return {
        "resizes": len(sizes), "intervals": len(gaps), "duration_ms": round(sum(gaps), 2),
        "fps": round(1000*len(gaps)/sum(gaps), 2),
        "median_ms": round(statistics.median(gaps), 2),
        "p95_ms": round(sorted(gaps)[ceil(len(gaps)*0.95)-1], 2),
        "max_ms": round(max(gaps), 2), "over_25ms": sum(x > 25 for x in gaps),
        "over_50ms": sum(x > 50 for x in gaps),
        "intervals_ms": [round(x, 2) for x in gaps],
    }


def run(executable, helper):
    with tempfile.TemporaryDirectory(prefix="fde2e-motion-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    ) as server:
        server.path = "/motion/" + uuid4().hex + "/"
        server.ready, server.start, server.recording, server.stop = [threading.Event() for _ in range(4)]
        server.result = None
        threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True).start()
        args = [executable, f"--data-dir={temp}/profile", "--benchmark-tabs=10",
                f"--url=http://127.0.0.1:{server.server_port}{server.path}"]
        with (Path(temp) / "log").open("w+") as log, subprocess.Popen(args, stdout=log, stderr=log) as host:
            try:
                if not server.ready.wait(15):
                    raise RuntimeError("No foreground fixture")
                time.sleep(1)
                server.start.set()
                if not server.recording.wait(4):
                    raise RuntimeError("Renderer never started sampling")
                before = METRICS["sample"](host.pid, set(), True)
                late = int(subprocess.check_output([helper, str(host.pid)], text=True, timeout=9))
                after = METRICS["sample"](host.pid, set(), True)
                phase = METRICS["summarize"]([before, after])
                time.sleep(0.35)
                server.stop.set()
                if host.wait(12) != 0 or not server.result:
                    raise RuntimeError("Missing renderer evidence or clean exit")
                log.seek(0)
                events = log.read()
                if "CEF shutdown completed" not in events:
                    raise RuntimeError("No clean shutdown")
                strip = re.search(r"Browser resize rebuilds=(\d+) visible_tabs=(\d+)", events)
                if strip and int(strip[2]) != 5:
                    raise RuntimeError("Incorrect number of visible tabs after resizing")
                return {**summarize(server.result), "late_resize_requests": late,
                        "resize_rebuilds": int(strip[1]) if strip else None,
                        "final_visible_tabs": int(strip[2]) if strip else None,
                        "cpu_elapsed_s": phase["elapsed_s"], "processes": phase["processes"],
                        "host_cpu_ms": phase["by_role"]["host"]["cpu_ms"],
                        "total_cpu_ms": phase["cpu_ms"]}
            finally:
                server.start.set()
                server.stop.set()
                if host.poll() is None:
                    host.terminate()
                    try:
                        host.wait(5)
                    except subprocess.TimeoutExpired:
                        host.kill()
                        host.wait()
                server.shutdown()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, default=Path("dist/Fde2e Browser.app"))
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, default=Path("dist/motion.json"))
    args = parser.parse_args()
    if platform.machine() not in ("x86_64", "arm64") or platform.system() != "Darwin" or args.rounds < 1:
        parser.error("Choose a positive round count on macOS (x86_64 or arm64)")
    apps = {"revised": args.app.resolve()}
    if args.baseline:
        apps["before"] = args.baseline.resolve()
    binaries = {}
    for key, app in apps.items():
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        binaries[key] = app / "Contents/MacOS/Fde2e Browser"
    source = Path(__file__).with_name("resize-window-macos.swift")
    data = {"macos": platform.mac_ver()[0], "arch": platform.machine(),
            "host_sha256": {k: hashlib.sha256(f.read_bytes()).hexdigest() for k, f in binaries.items()},
            "metrics_sha256": hashlib.sha256(Path(__file__).with_name("measure-macos.py").read_bytes()).hexdigest(),
            "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            "helper_sha256": hashlib.sha256(source.read_bytes()).hexdigest(), "runs": []}
    with tempfile.TemporaryDirectory() as temp:
        helper = Path(temp)/"resize"
        subprocess.run(["swiftc", source, "-o", helper], timeout=60, check=True)
        for index in range(args.rounds):
            order = list(binaries)
            for key in (order if index % 2 else order[::-1]):
                record = run(binaries[key], helper)
                print(key, {k: v for k, v in record.items() if k != "intervals_ms"}, flush=True)
                data["runs"].append({"build": key, **record})
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=args.out.parent, delete=False) as output:
        json.dump(data, output, indent=2)
        output.write("\n")
    Path(output.name).replace(args.out)


if __name__ == "__main__":
    main()
