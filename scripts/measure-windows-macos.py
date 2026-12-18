#!/usr/bin/env python3
"""Measure the signed Intel Mac browser while running the desktop acceptance flow."""

import argparse
import datetime
import hashlib
import http.server
import json
from pathlib import Path
import platform
import plistlib
import runpy
import subprocess
import tempfile
import threading
import time

BASE = Path(__file__).resolve().parent
measure = runpy.run_path(str(BASE / "measure-macos.py"))
windows = runpy.run_path(str(BASE / "test-windows-macos.py"))
check = measure["check"]
STATES = (("desk", 1), ("browser", 2), ("all", 5), ("minimized", 5), ("closed", 3))


def validate(markers, output, returncode):
    check(returncode == 0, f"Window acceptance failed ({returncode})")
    check(tuple(markers) == STATES, f"Unexpected desktop transitions {markers}")
    for event in ["Five distinct live native windows confirmed", "Native minimize confirmed",
                  "Live document and unsaved draft retained", "Taskbar restored the app",
                  "Desk reopened and reused the existing browser tab", "CEF shutdown completed"]:
        check(event in output, f"Missing window evidence {event}")


def one(executable):
    with tempfile.TemporaryDirectory(prefix="fde2e-wperf-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), windows["Start"])
    ) as server:
        root = Path(temp).resolve()
        windows["fixtures"](executable, root)
        profile = root / "profile"
        args = [executable, f"--data-dir={profile}", f"--benchmark-windows={root / 'catalogue'}",
                f"--url=http://127.0.0.1:{server.server_port}/"]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        lines, states, checkpoints = [], {}, []
        try:
            start = time.monotonic()
            with subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as host:
                timer = threading.Timer(80, host.kill)
                timer.start()
                try:
                    for line in host.stdout:
                        lines.append(line)
                        if not line.startswith("WINDOW_SAMPLE "):
                            continue
                        _, phase, count = line.split()
                        checkpoints.append((phase, int(count)))
                        check(tuple(checkpoints) == STATES[:len(checkpoints)], "Unexpected phase or window count")
                        received = time.monotonic()
                        # Allow front-window transitions to settle. Hold duration
                        # in the Rust driver is 5 s, leaving at least 1 s margin.
                        time.sleep(1.05)
                        samples = []
                        for index in range(11):
                            if index:
                                time.sleep(0.24)
                            samples.append(measure["sample"](host.pid, set(), True))
                        check(time.monotonic() - received < 4.6, "Measurement overran its checkpoint")
                        phase_data = measure["summarize"](samples)
                        states[phase] = {"windows": int(count), **phase_data}
                        print(f"{phase:10s}  {phase_data['processes']} processes  "
                              f"{phase_data['footprint_mib']} MiB  {phase_data['cpu_pct_one_core']}% CPU",
                              flush=True)
                    code = host.wait()
                finally:
                    timer.cancel()
                    if host.poll() is None:
                        host.kill()
                        host.wait()
            output = "".join(lines)
            validate(checkpoints, output, code)
            return {"phases": states, "profile_bytes_after_exit": measure["bytes_used"](profile),
                    "elapsed_seconds": round(time.monotonic() - start, 3), "exit_code": code,
                    "minimize": next(line.strip() for line in lines if line.startswith("Native minimize confirmed"))}
        except Exception:
            print("".join(lines)[-1800:])
            raise
        finally:
            server.shutdown()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Fde2e Browser.app"))
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, default=Path("dist/desktop-performance.json"))
    args = parser.parse_args()
    check(platform.system() == "Darwin" and platform.machine() in ("x86_64", "arm64") and args.rounds > 0,
          "Use a positive round count on macOS (x86_64 or arm64)")
    app = args.app.resolve()
    subprocess.run(["codesign", "--verify", "--strict", "--deep", app], check=True)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
    framework = app / "Contents/Frameworks/Chromium Embedded Framework.framework"
    cef = plistlib.loads((framework / "Resources/Info.plist").read_bytes())

    def digest(path):
        with path.open("rb") as file:
            return hashlib.file_digest(file, "sha256").hexdigest()

    result = {
        "schema": 1, "macos": platform.mac_ver()[0], "arch": platform.machine(),
        "hardware": {key: subprocess.check_output(["sysctl", "-n", key], text=True).strip()
                     for key in ["hw.model", "machdep.cpu.brand_string", "hw.memsize", "hw.logicalcpu"]},
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "host_sha256": digest(executable), "framework_version": cef["CFBundleShortVersionString"],
        "framework_sha256": digest(framework / "Chromium Embedded Framework"),
        "scripts_sha256": {p.name: digest(p) for p in [Path(__file__), BASE / "measure-macos.py",
                                                      BASE / "test-windows-macos.py"]},
        **measure["distribution"](app, executable, framework),
        "runs": [one(executable) for _ in range(args.rounds)],
    }
    with tempfile.TemporaryDirectory() as folder:
        archive = Path(folder) / "app.zip"
        subprocess.run(["ditto", "-c", "-k", "--keepParent", app, archive], check=True)
        result["zip_bytes"] = archive.stat().st_size
    check(digest(executable) == result["host_sha256"], "Host replaced during measurement")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=args.out.parent, delete=False) as file:
        json.dump(result, file, ensure_ascii=False, indent=2)
        file.write("\n")
    Path(file.name).replace(args.out)
    print(f"Saved {len(result['runs'])} complete desktop runs to {args.out}")


if __name__ == "__main__":
    main()
