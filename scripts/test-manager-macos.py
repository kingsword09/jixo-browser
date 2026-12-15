#!/usr/bin/env python3
"""Exercise native manifest selection and the entire in-window application lifecycle."""

import argparse
import hashlib
import http.server
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading
import zipfile


def fixture(folder, name, version, title):
    archive = folder / (name + ".zip")
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
        out.writestr("usr/www/index.html", f"<!doctype html><title>{title}</title><h1>{version}</h1>")
    metadata = {"id": "window.demo.dweb", "name": "Window demo", "version": version,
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Fde2e Browser.app"))
    app = parser.parse_args().app.resolve() / "Contents/MacOS/Fde2e Browser"
    with tempfile.TemporaryDirectory(prefix="fde2e-manager-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Start)
    ) as server:
        root = Path(temp)
        fixture(root, "initial", "1.0.0", "installed-1")
        fixture(root, "update", "1.1.0", "installed-2")
        profile = root / "profile"
        command = [str(app), f"--data-dir={profile}", f"--manager-test={root}",
                   f"--url=http://127.0.0.1:{server.server_port}/"]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=40)
        finally:
            server.shutdown()
        print(result.stdout.strip())
        assert result.returncode == 0, (result.returncode, result.stderr)
        assert result.stdout.count("Fixture selection delivered through CEF callback: initial.json") == 2
        assert result.stdout.count("Fixture selection delivered through CEF callback: update.json") == 1
        for event in ["Native macOS application manifest picker cancelled", "In-window install and DNS launch",
                      "In-window update and replacement frontend", "In-window removal and private manager",
                      "CEF shutdown completed"]:
            assert event in result.stdout, result.stdout
        with sqlite3.connect((profile / "local-apps.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            assert db.execute("SELECT count(*) FROM applications").fetchone() == (0,)
        with sqlite3.connect((profile / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            assert not db.execute("SELECT url FROM visits WHERE url LIKE 'https://%.dweb/%'").fetchall()
        assert len(list(profile.glob("Profile-*/browser-library.sqlite3"))) == 2
        print("macOS x64 acceptance passed: picker, review, cancellation, live install, update and removal.")


if __name__ == "__main__":
    main()
