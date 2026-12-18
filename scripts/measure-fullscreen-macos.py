#!/usr/bin/env python3
"""Observe WindowServer frame timestamps across the native fullscreen tests."""

import argparse
import hashlib
import http.server
import json
import math
from pathlib import Path
import platform
import plistlib
import re
import runpy
import statistics
import subprocess
import tempfile
import threading

BASE = Path(__file__).resolve().parent
windows = runpy.run_path(str(BASE / "test-windows-macos.py"))
TRANSITION = re.compile(r"Native transition (\S+) fullscreen=(true|false) elapsed_ms=([.\d]+) end_ns=(\d+)")


def summarize(log, data):
    result = []
    for name, full, elapsed, end in TRANSITION.findall(log):
        duration, stop = float(elapsed), int(end)
        start = stop - round(duration * 1e6)
        offsets = [round((t-start) / 1e6, 3) for t in data["timestamps_ns"] if start <= t <= stop]
        gaps = [b - a for a, b in zip(offsets, offsets[1:])]
        if len(gaps) < 2:
            raise RuntimeError("Insufficient WindowServer updates during the transition")
        result.append({
            "window": name, "enter": full == "true", "duration_ms": duration,
            "updates": len(offsets), "offsets_ms": offsets,
            "median_ms": round(statistics.median(gaps), 3),
            "p95_ms": round(sorted(gaps)[math.ceil(.95 * len(gaps))-1], 3),
            "max_ms": round(max(gaps), 3),
            "over_25ms": sum(t > 25 for t in gaps),
            "over_50ms": sum(t > 50 for t in gaps),
        })
    expected = [(name, enter) for name in ("alpha.demo.dweb", "web.browser.dweb") for enter in (True, False)]
    if [(r["window"], r["enter"]) for r in result] != expected:
        raise RuntimeError("Incomplete fullscreen transition sequence")
    return result


def observe(command, helper, *, reference=False):
    ready = "AppKit control ready" if reference else "Desktop grid, bundled icons"
    done = "AppKit control completed" if reference else "CEF shutdown completed"
    log = []
    observer = None
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as host:
        timer = threading.Timer(55, host.kill)
        timer.start()
        try:
            for line in host.stdout:
                log.append(line)
                if line.startswith(ready):
                    observer = subprocess.Popen([helper, str(host.pid)], stdin=subprocess.PIPE,
                                                stdout=subprocess.PIPE, text=True)
                    if observer.stdout.readline().strip() != "ready":
                        raise RuntimeError("WindowServer observer did not start")
            output = "".join(log)
            if (host.wait() or done not in output or not observer or
                    (not reference and "Rapid fullscreen reversal completed twice" not in output)):
                raise RuntimeError("Window flow failed\n" + output[-1200:])
            observed, _ = observer.communicate("\n", timeout=8)
            if observer.returncode:
                raise RuntimeError("WindowServer observer interrupted")
            return summarize(output, json.loads(observed))
        finally:
            timer.cancel()
            for process in [observer, host]:
                if process and process.poll() is None:
                    process.kill()
                    process.wait()


def run(exe, helper):
    with tempfile.TemporaryDirectory(prefix="fde2e-fullscreen-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), windows["Start"])
    ) as server:
        root = Path(temp).resolve()
        windows["fixtures"](exe, root)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            return observe([exe, f"--data-dir={root / 'profile'}", f"--windows-test={root / 'catalogue'}",
                            f"--url=http://127.0.0.1:{server.server_port}/"], helper)
        finally:
            server.shutdown()


def control(root, source):
    app = root / "Control.app"
    exe = app / "Contents/MacOS/Control"
    exe.parent.mkdir(parents=True)
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
        "CFBundleExecutable": "Control", "CFBundleIdentifier": "org.fde2e.motion-control",
        "CFBundleName": "AppKit Motion Control", "CFBundlePackageType": "APPL",
    }))
    subprocess.run(["swiftc", source, "-o", exe], timeout=60, check=True)
    subprocess.run(["codesign", "--sign", "-", app], check=True)
    return exe



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, default=Path("dist/Fde2e Browser.app"))
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, default=Path("dist/fullscreen.json"))
    args = parser.parse_args()
    if platform.machine() not in ("x86_64", "arm64") or platform.system() != "Darwin" or args.rounds < 1:
        parser.error("Choose a positive round count on macOS (x86_64 or arm64)")
    app = args.app.resolve()
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    exe = app / "Contents/MacOS/Fde2e Browser"
    source = BASE / "sample-window-frames-macos.swift"
    native = BASE / "reference-fullscreen-macos.swift"
    evidence = {"control_runs": [], "control_sha256": hashlib.sha256(native.read_bytes()).hexdigest(),
                "macos": platform.mac_ver()[0], "arch": platform.machine(), "runs": [],
                "host_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
                "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                "helper_sha256": hashlib.sha256(source.read_bytes()).hexdigest()}
    with tempfile.TemporaryDirectory() as temp:
        helper = Path(temp) / "frames"
        subprocess.run(["swiftc", "-parse-as-library", source, "-o", helper], timeout=60, check=True)
        control_exe = control(Path(temp), native)
        for index in range(args.rounds):
            for reference in ([True, False] if index % 2 == 0 else [False, True]):
                entries = observe([control_exe], helper, reference=True) if reference else run(exe, helper)
                key = "control_runs" if reference else "runs"
                for entry in entries:
                    print(key, {k: v for k, v in entry.items() if k != "offsets_ms"}, flush=True)
                evidence[key].append(entries)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=args.out.parent, delete=False) as output:
        json.dump(evidence, output, indent=2)
        output.write("\n")
    Path(output.name).replace(args.out)


if __name__ == "__main__":
    main()
