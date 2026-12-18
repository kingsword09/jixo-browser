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
from typing import NamedTuple
import platform
import plistlib
import re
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


class Timebase(ct.Structure):
    _fields_ = [("numer", ct.c_uint32), ("denom", ct.c_uint32)]


TIMEBASE = Timebase(1, 1)
if platform.system() == "Darwin":
    OS.mach_timebase_info(ct.byref(TIMEBASE))


def mach_ticks_to_ns(ticks):
    return (ticks * TIMEBASE.numer) // max(TIMEBASE.denom, 1)


class Usage(ct.Structure):
    # sys/resource.h, rusage_info_v2. user and system are Mach absolute time ticks.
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


def cef_role(command):
    # The macOS CEF build runs GPU, storage and network services under the
    # same Helper executable. The basename alone cannot distinguish them.
    kind = re.search(r"(?:^|\s)--type=([^\s]+)", command)
    check(kind is not None, "Missing CEF process type")
    if kind[1] == "utility":
        subtype = re.search(r"(?:^|\s)--utility-sub-type=([^\s]+)", command)
        return {"network.mojom.NetworkService": "network",
                "storage.mojom.StorageService": "storage"}.get(subtype[1] if subtype else "", "utility")
    return {"renderer": "renderer", "gpu-process": "gpu"}.get(kind[1], "other")


def process_roles(pid, family, live, cef):
    children = family - {pid}
    check(children, "No child processes")
    if cef:
        # Only query this run's children. Do not persist arguments, paths or PIDs.
        rows = subprocess.check_output(["ps", "-ww", "-p", ",".join(map(str, sorted(children))),
                                        "-o", "pid=,args="], text=True)
        roles = {int(child): cef_role(command) for child, command in
                 (row.split(None, 1) for row in rows.splitlines() if row.strip())}
        check(set(roles) == children, "CEF process census changed")
    else:
        roles = {}
        for child in children:
            name = Path(live[child][1]).name
            roles[child] = next((role for token, role in (("WebContent", "renderer"), ("WebKit.GPU", "gpu"),
                                                          ("WebKit.Networking", "network")) if token in name), "other")
    roles[pid] = "host"
    return roles


class Counters(NamedTuple):
    role: str
    user: int
    system: int
    footprint: int
    rss: int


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
    roles = process_roles(pid, family, live, cef)
    now = time.monotonic()
    data = {}
    for p in family:
        usage = Usage()
        check(OS.proc_pid_rusage(p, 2, ct.byref(usage)) == 0, "Process census changed during measurement")
        data[(p, usage.start)] = Counters(roles[p],
                                          mach_ticks_to_ns(usage.user), mach_ticks_to_ns(usage.system),
                                          usage.footprint, usage.rss)
    check(len(data) > 1 and any(row.role == "host" and row.footprint > 0 for row in data.values()),
          "Missing host or child resource counters")
    if cef:
        check("renderer" in roles.values(), "No CEF renderer")
    else:
        check(any("WebContent" in live[p][1] for p in family), "No attributed WebKit renderer")
    return now, data


def summarize(samples):
    """Use the same time window for the complete process family and each role."""
    duration = samples[-1][0] - samples[0][0]
    check(duration > 0, "Invalid interval")
    membership = {key: row.role for key, row in samples[0][1].items()}
    check(list(membership.values()).count("host") == 1, "Expected one host")
    groups = {name: {key for key, role in membership.items() if role == name}
              for name in sorted(set(membership.values()))}
    totals, grouped = [], {name: [] for name in groups}

    def aggregate(rows):
        return tuple(map(sum, zip(*(row[1:] for row in rows), strict=True)))

    for _, current in samples:
        check({key: row.role for key, row in current.items()} == membership,
              "Process mix changed within a timed phase")
        totals.append(aggregate(current.values()))
        for name, keys in groups.items():
            grouped[name].append(aggregate(current[key] for key in keys))
        check(totals[-1] == tuple(map(sum, zip(*(rows[-1] for rows in grouped.values()), strict=True))),
              "Process accounting mismatch")

    def metrics(series, size):
        for previous, current in zip(series, series[1:]):
            check(current[0] >= previous[0] and current[1] >= previous[1], "CPU counter decreased")
        user = series[-1][0] - series[0][0]
        system = series[-1][1] - series[0][1]
        footprint = [row[2] / MIB for row in series]
        return {
            "processes": size,
            "cpu_pct_one_core": round(100 * (user + system) / 1e9 / duration, 3),
            "cpu_ms": round((user + system) / 1e6, 3),
            "user_ms": round(user / 1e6, 3),
            "system_ms": round(system / 1e6, 3),
            "footprint_mib": round(median(footprint), 3),
            "peak_footprint_mib": round(max(footprint), 3),
            "rss_mib": round(median(row[3] / MIB for row in series), 3),
        }

    by_role = {name: metrics(rows, len(groups[name])) for name, rows in grouped.items()}
    return {
        "elapsed_s": round(duration, 4), "samples": len(samples),
        **metrics(totals, len(membership)),
        "host_footprint_mib": by_role["host"]["footprint_mib"],
        "by_role": by_role,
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


def distribution(app, executable, framework):
    helpers = {path.name: bytes_used(path) for path in sorted(framework.parent.glob("*.app"))}
    framework_size = bytes_used(framework)
    host = executable.stat().st_size
    total = bytes_used(app)
    other = sum(p.stat().st_size for p in app.rglob("*")
                if p.is_file() and not p.is_symlink() and p != executable
                and not p.is_relative_to(framework)
                and not any(p.is_relative_to(framework.parent / name) for name in helpers))
    check(host + framework_size + sum(helpers.values()) + other == total, "Package accounting mismatch")
    return {"app_bytes": total, "embedded_cef_bytes": framework_size, "executable_bytes": host,
            "helpers_bytes": helpers, "other_bytes": other}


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
                    "idle": summarize(idle), "active": summarize(active),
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
    check(platform.system() == "Darwin" and platform.machine() in ("x86_64", "arm64") and args.rounds >= 1,
          "Use a positive round count on macOS (x86_64 or arm64)")
    app = args.app.resolve()
    subprocess.run(["codesign", "--verify", "--strict", "--deep", str(app)], check=True)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
    framework = app / "Contents/Frameworks/Chromium Embedded Framework.framework"
    hardware = {key: subprocess.check_output(["sysctl", "-n", key], text=True).strip() for key in
                ["hw.model", "machdep.cpu.brand_string", "hw.memsize", "hw.logicalcpu"]}
    data = {
        "schema": 2, "arch": platform.machine(), "bundle": info["CFBundleIdentifier"], "macos": platform.mac_ver()[0],
        "hardware": hardware, "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "host_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
        "runner_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "workload_sha256": hashlib.sha256(WORKLOAD).hexdigest(),
        **distribution(app, executable, framework), "runs": [],
    }
    if framework.is_dir():
        with (framework / "Chromium Embedded Framework").open("rb") as binary:
            data["framework_sha256"] = hashlib.file_digest(binary, "sha256").hexdigest()
        metadata = plistlib.loads((framework / "Resources/Info.plist").read_bytes())
        data["framework_version"] = metadata.get("CFBundleShortVersionString")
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
