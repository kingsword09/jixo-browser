#!/usr/bin/env python3
"""Use native mouse events to drag only a foreground, disposable notes fixture."""

import argparse
import http.server
from pathlib import Path
import runpy
import platform
import subprocess
import tempfile
import threading
import time

BASE = Path(__file__).resolve().parent
windows = runpy.run_path(str(BASE / "test-windows-macos.py"))
benchmark = runpy.run_path(str(BASE / "measure-windows-macos.py"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Fde2e Browser.app"))
    app = parser.parse_args().app.resolve()
    executable = app / "Contents/MacOS/Fde2e Browser"
    subprocess.run(["codesign", "--verify", "--strict", "--deep", app], check=True)
    with tempfile.TemporaryDirectory(prefix="fde2e-drag-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), windows["Start"])
    ) as server:
        root = Path(temp).resolve()
        helper = root / "drag"
        subprocess.run(["swiftc", BASE / "drag-window-macos.swift", "-o", helper], timeout=60, check=True)
        windows["fixtures"](executable, root)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        command = [executable, f"--data-dir={root / 'profile'}", f"--benchmark-windows={root / 'catalogue'}",
                   f"--url=http://127.0.0.1:{server.server_port}/"]
        markers, lines = [], []
        dragged = False
        try:
            with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as host:
                timer = threading.Timer(75, host.kill)
                timer.start()
                try:
                    for line in host.stdout:
                        lines.append(line)
                        if line.startswith("WINDOW_SAMPLE "):
                            _, key, count = line.split()
                            markers.append((key, int(count)))
                            if key == "all" and count == "5" and not dragged:
                                time.sleep(0.65)
                                subprocess.run([helper, str(host.pid)], check=True, timeout=5)
                                dragged = True
                    code = host.wait()
                finally:
                    timer.cancel()
                    if host.poll() is None:
                        host.terminate()
                        try:
                            host.wait(5)
                        except subprocess.TimeoutExpired:
                            host.kill()
                            host.wait()
            benchmark["validate"](markers, "".join(lines), code)
            if not dragged:
                raise RuntimeError("No native drag ran")
            print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: native titlebar drag, unchanged siblings, retained draft and clean exit.")
        except Exception:
            print("".join(lines)[-1400:])
            raise
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
