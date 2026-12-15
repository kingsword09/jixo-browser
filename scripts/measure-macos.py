#!/usr/bin/env python3
"""Measure an Intel macOS product bundle with live, same-origin tabs."""

import argparse
import ctypes as ct
import datetime
import hashlib
import http.server
import json
import math
from pathlib import Path
import platform
import plistlib
from statistics import median
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlsplit
from uuid import uuid4

WORKLOAD = (Path(__file__).parent / "performance/workload.html").read_bytes()
MIB = 1024 * 1024
OS = ct.CDLL(None)


class Usage(ct.Structure):
    # sys/resource.h, rusage_info_v2. On Intel macOS user and system ticks are ns.
    _fields_ = [("uuid", ct.c_uint8 * 16)] + [(name, ct.c_uint64) for name in (
        "user", "system", "pkg_idle_wakeups", "interrupt_wakeups", "pageins",
        "wired", "rss", "footprint", "start", "exit", "child_user", "child_system",
        "child_pkg_idle_wakeups", "child_interrupt_wakeups", "child_pageins",
        "child_elapsed", "bytes_read", "bytes_written",
    )]


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def processes():
    rows = subprocess.check_output(["ps", "-x", "-o", "pid=,ppid=,comm="], text=True)
    return {int(pid): (int(ppid), name) for pid, ppid, name in
            (row.split(None, 2) for row in rows.splitlines() if row.strip())}


def sample(pid, before, cef):
    live = processes()
    family = {pid}
    while added := {p for p, (parent, _) in live.items() if parent in family} - family:
        family.update(added)
    if not cef:
        # WebKit services may be children of launchd. Limit attribution to newly
        # started WebKit services with this host's process responsibility.
        responsible = OS.responsibility_get_pid_responsible_for_pid
        owner = responsible(pid)
        check(owner > 0, "No host responsibility information")
        family.update(p for p, (_, name) in live.items() if p not in before and
                      "/XPCServices/com.apple.WebKit." in name and responsible(p) == owner)
    now = time.monotonic()
    data = {}
    for p in family:
        usage = Usage()
        check(OS.proc_pid_rusage(p, 2, ct.byref(usage)) == 0, "Process census changed during measurement")
        data[(p, usage.start)] = (usage.user + usage.system, usage.footprint, usage.rss)
    check(len(data) > 1 and data[(pid, next(start for p, start in data if p == pid))][1] > 0,
          "Missing host or child resource counters")
    if cef:
        check(any("Helper (Renderer)" in live[p][1] for p in family), "No CEF renderer")
    else:
        check(any("WebContent" in live[p][1] for p in family), "No attributed WebKit renderer")
    return now, data


def summarize(samples, pid):
    def series(index):
        return [sum(values[index] for values in group.values()) / MIB for _, group in samples]
    footprint, rss = series(1), series(2)
    host = [next(row[1] for (p, _), row in group.items() if p == pid) / MIB for _, group in samples]
    delta_ns = 0
    for (_, previous), (_, current) in zip(samples, samples[1:]):
        check(current.keys() == previous.keys(), "Process mix changed within a timed phase")
        delta_ns += sum(row[0] - previous[k][0] for k, row in current.items())
    duration = samples[-1][0] - samples[0][0]
    check(duration > 0 and delta_ns >= 0, "Invalid CPU interval")
    return {
        "elapsed_s": round(duration, 4), "samples": len(samples),
        "processes": len(samples[-1][1]),
        "cpu_pct_one_core": round(100 * delta_ns / 1e9 / duration, 3),
        "cpu_ms": round(delta_ns / 1e6, 3),
        "host_footprint_mib": round(median(host), 3),
        "footprint_mib": round(median(footprint), 3),
        "peak_footprint_mib": round(max(footprint), 3),
        "rss_mib": round(median(rss), 3),
    }


class Page(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if urlsplit(self.path).path != self.server.path:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(WORKLOAD)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(WORKLOAD)

    def do_POST(self):
        s = self.server
        now = time.monotonic()
        if self.headers.get("Origin") != s.origin or self.path not in (s.path + "/ready", s.path + "/result"):
            return self.send_error(403)
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length < 16384:
            return self.send_error(400)
        payload = json.loads(self.rfile.read(length))
        tab = payload["tab"]
        if tab not in range(1, s.tabs + 1):
            return self.send_error(400)
        if self.path.endswith("/ready"):
            with s.lock:
                if tab in s.pages:
                    return self.send_error(409)
                s.pages[tab] = (now, payload)
                if len(s.pages) == s.tabs:
                    s.ready.set()
            if tab == s.tabs and not s.go.wait(35):
                return self.send_error(504)
        else:
            if tab != s.tabs or not s.go.is_set():
                return self.send_error(409)
            s.result = payload
            s.done.set()
            if not s.release.wait(15):
                return self.send_error(504)
        self.send_response(204)
        self.end_headers()


def bytes_used(path):
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file() and not p.is_symlink())


def one(executable, tabs, cef):
    with tempfile.TemporaryDirectory(prefix="fde2e-timing-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
    ) as server:
        root = Path(temp) / "profile"
        server.tabs = tabs
        server.path = "/measure/" + uuid4().hex
        server.origin = f"http://127.0.0.1:{server.server_port}"
        server.pages = {}
        server.lock = threading.Lock()
        server.ready, server.go, server.done, server.release = (threading.Event() for _ in range(4))
        threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True).start()
        args = [str(executable), f"--data-dir={root}", f"--benchmark-tabs={tabs}",
                f"--url={server.origin}{server.path}?count={tabs}"]
        before = set(processes())
        log = Path(temp) / "host.log"
        with log.open("w") as output:
            start = time.monotonic()
            browser = subprocess.Popen(args, stdout=output, stderr=subprocess.STDOUT)
            try:
                check(server.ready.wait(25), "Missing ready pages or animation frames")
                ready = max(value[0] for value in server.pages.values())
                visible, payload = server.pages[tabs]
                check(payload["visibility"] == "visible", "Foreground page hidden")
                check(all(row[1]["visibility"] == "hidden" for i, row in server.pages.items() if i != tabs),
                      "A background tab was visible")
                time.sleep(1)
                idle = [sample(browser.pid, before, cef)]
                while time.monotonic() - idle[0][0] < 2:
                    time.sleep(0.20)
                    idle.append(sample(browser.pid, before, cef))
                active = [idle[-1]]
                server.go.set()
                while not server.done.wait(0.20):
                    check(time.monotonic() - active[0][0] < 15, "Animation timed out")
                    active.append(sample(browser.pid, before, cef))
                active.append(sample(browser.pid, before, cef))
                server.release.set()
                check(browser.wait(15) == 0, "Browser did not shut down normally")
                result = server.result
                check(result["checksum"] == 2754900501 and result["visibility"] == "visible",
                      "Invalid script result or page hidden")
                frames = result["frames"]
                check(len(frames) == 90 and all(0 < n < 10000 for n in frames), "Invalid frame samples")
                return {
                    "tabs": tabs, "foreground_ms": round((visible - start) * 1000, 2),
                    "all_ready_ms": round((ready - start) * 1000, 2),
                    "js_ms": round(result["jsMs"], 3), "viewport": result["viewport"],
                    "fps": round(1000 * len(frames) / sum(frames), 3),
                    "p95_interval_ms": round(sorted(frames)[math.ceil(0.95 * len(frames)) - 1], 3),
                    "over_25ms": sum(n > 25 for n in frames),
                    "intervals_ms": [round(n, 3) for n in frames],
                    "idle": summarize(idle, browser.pid), "active": summarize(active, browser.pid),
                    "profile_bytes_after_exit": bytes_used(root),
                    "exit_code": browser.returncode,
                }
            except Exception:
                print(log.read_text()[-2500:])
                raise
            finally:
                server.go.set()
                server.release.set()
                if browser.poll() is None:
                    browser.terminate()
                    try:
                        browser.wait(5)
                    except subprocess.TimeoutExpired:
                        browser.kill()
                        browser.wait()
                server.shutdown()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Fde2e Browser.app"))
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, default=Path("dist/performance.json"))
    args = parser.parse_args()
    check(platform.system() == "Darwin" and platform.machine() == "x86_64" and args.rounds >= 1,
          "Use a positive round count on Intel macOS")
    app = args.app.resolve()
    subprocess.run(["codesign", "--verify", "--strict", "--deep", str(app)], check=True)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
    framework = app / "Contents/Frameworks/Chromium Embedded Framework.framework"
    hardware = {key: subprocess.check_output(["sysctl", "-n", key], text=True).strip() for key in
                ["hw.model", "machdep.cpu.brand_string", "hw.memsize", "hw.logicalcpu"]}
    data = {
        "schema": 1, "bundle": info["CFBundleIdentifier"], "macos": platform.mac_ver()[0],
        "hardware": hardware, "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "host_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
        "runner_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "workload_sha256": hashlib.sha256(WORKLOAD).hexdigest(),
        "app_bytes": bytes_used(app), "embedded_cef_bytes": bytes_used(framework),
        "executable_bytes": executable.stat().st_size, "runs": [],
    }
    for i in range(args.rounds):
        counts = [1, 5, 10]
        offset = i % len(counts)
        for count in counts[offset:] + counts[:offset]:
            run = one(executable, count, framework.is_dir())
            print(f"{count:2} tabs  {run['all_ready_ms']} ms  {run['fps']} fps  "
                  f"idle {run['idle']['footprint_mib']} MiB  active {run['active']['cpu_pct_one_core']}% CPU",
                  flush=True)
            data["runs"].append(run)
    check(len({tuple(run["viewport"]) for run in data["runs"]}) == 1, "Viewport changed between runs")
    with tempfile.TemporaryDirectory() as output:
        archive = Path(output) / "application.zip"
        subprocess.run(["ditto", "-c", "-k", "--keepParent", str(app), str(archive)], check=True)
        data["zip_bytes"] = archive.stat().st_size
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=args.out.parent, delete=False) as output:
        json.dump(data, output, ensure_ascii=False, indent=2)
        output.write("\n")
    Path(output.name).replace(args.out)
    print(f"Saved {len(data['runs'])} runs to {args.out}")


if __name__ == "__main__":
    main()
