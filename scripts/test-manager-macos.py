#!/usr/bin/env python3
"""Exercise native manifest selection and the entire in-window application lifecycle."""

import argparse
import hashlib
import http.server
import json
from pathlib import Path
import sqlite3
import platform
import subprocess
import tempfile
import threading
import time
import zipfile


def fixture(folder, name, version, title):
    archive = folder / (name + ".zip")
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
        out.writestr("usr/www/index.html", f"<!doctype html><title>{title}</title><h1>{version}</h1>")
    metadata = {"id": "window.demo.dweb", "name": "Window demo", "short_name": "Window demo " + version, "version": version,
                "bundle_url": "./" + archive.name, "bundle_size": archive.stat().st_size,
                "bundle_hash": "sha256:" + hashlib.sha256(archive.read_bytes()).hexdigest()}
    (folder / (name + ".json")).write_text(json.dumps(metadata))


class Start(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<!doctype html><title>Ordinary profile</title>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def native_run(command, root):
    helper = root / "select-manifest"
    source = Path(__file__).with_name("select-manifest-macos.swift")
    subprocess.run(["swiftc", source, "-o", helper], timeout=60, check=True)
    lines = []
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as process:
        deadline = threading.Timer(60, process.kill)
        deadline.start()
        try:
            for line in process.stdout:
                lines.append(line)
                if line.startswith("Native manifest panel "):
                    index = int(line.split()[3])
                    if index > 1:
                        assert index in (2, 3, 4)
                        time.sleep(0.9)
                        subprocess.run([helper, str(process.pid), root.name, "initial" if index < 4 else "update"],
                                       timeout=10, check=True)
            code = process.wait()
        finally:
            deadline.cancel()
            if process.poll() is None:
                process.terminate()
                process.wait(5)
    output = "".join(lines)
    return subprocess.CompletedProcess(command, code, output, output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Fde2e Browser.app"))
    parser.add_argument("--native", action="store_true", help="select real files through macOS Accessibility")
    args = parser.parse_args()
    app = args.app.resolve() / "Contents/MacOS/Fde2e Browser"
    options = {"dir": Path.home(), "prefix": "fde2e-native-"} if args.native else {"prefix": "fde2e-manager-"}
    with tempfile.TemporaryDirectory(**options) as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Start)
    ) as server:
        root = Path(temp).resolve()
        prefix = root.name + "-" if args.native else ""
        fixture(root, prefix + "initial", "1.0.0", "installed-1")
        fixture(root, prefix + "update", "1.1.0", "installed-2")
        profile = root / "profile"
        mode = "--native-manager-test" if args.native else "--manager-test"
        command = [str(app), f"--data-dir={profile}", f"{mode}={root}",
                   f"--url=http://127.0.0.1:{server.server_port}/"]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            result = native_run(command, root) if args.native else subprocess.run(
                command, capture_output=True, text=True, timeout=40)
        finally:
            server.shutdown()
        print(result.stdout.strip())
        assert result.returncode == 0, (result.returncode, result.stderr)
        evidence = "Native CEF selection verified" if args.native else "Fixture selection delivered through CEF callback"
        assert result.stdout.count(f"{evidence}: initial.json") == 2
        assert result.stdout.count(f"{evidence}: update.json") == 1
        if args.native:
            assert "Fixture selection delivered" not in result.stdout
            assert result.stdout.count("Native manifest panel ") == 4
        for event in ["Desktop received the new application", "Desktop reflected update and removal",
                      "Native macOS application manifest picker cancelled", "In-window install and DNS launch",
                      "In-window update and replacement frontend", "In-window removal and private manager",
                      "CEF shutdown completed"]:
            assert event in result.stdout, result.stdout
        with sqlite3.connect((profile / "local-apps.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            assert db.execute("SELECT count(*) FROM applications").fetchone() == (0,)
        with sqlite3.connect((profile / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            assert not db.execute("SELECT url FROM visits WHERE url LIKE 'https://%.dweb/%'").fetchall()
        assert len(list(profile.glob("Profile-*/browser-library.sqlite3"))) == 2
        picker = "native file selection" if args.native else "fixture callback"
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: {picker}, review, cancellation, live install, update and removal.")


if __name__ == "__main__":
    main()
