#!/usr/bin/env python3
import argparse
import hashlib
import http.server
import json
from pathlib import Path
import platform
import subprocess
import tempfile
import threading
import zipfile


class Start(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<!doctype html><title>Window fixture</title>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def install(app, root, name, title, content, background, icon):
    archive = root / (name + ".zip")
    html = f"""<!doctype html><meta charset=utf-8><title>{title}</title>
    <style>body{{font:18px system-ui;color:#243551;background:{background};margin:8%}}
    h1{{font-size:30px}}textarea{{border:0;outline:none;border-radius:16px;padding:20px;
    font:inherit;color:inherit;width:90%;height:45vh}}strong{{font:300 100px system-ui}}</style>
    <main><h1>{title}</h1>{content}</main>"""
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
        out.writestr("usr/www/index.html", html)
        out.writestr(f"usr/www/{name}.svg", f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">{icon}</svg>')
    metadata = {"id": name + ".demo.dweb", "name": title, "short_name": title,
                "version": "1.0.0", "bundle_url": "./" + archive.name,
                "icons": [{"src": name + ".svg", "type": "image/svg+xml", "sizes": "32x32"}],
                "bundle_size": archive.stat().st_size,
                "bundle_hash": "sha256:" + hashlib.sha256(archive.read_bytes()).hexdigest()}
    manifest = root / (name + ".json")
    manifest.write_text(json.dumps(metadata))
    subprocess.run([app, f"--data-dir={root / 'catalogue'}", f"--install-manifest={manifest}"],
                   timeout=15, check=True)


def fixtures(app, root):
    notes = ('<rect width="32" height="32" rx="7" fill="#3946b0"/>'
             '<path d="M7 6H21L25 10V26H7Z" fill="#fff"/>'
             '<path d="M10 12H21V15H10ZM10 18H18V21H10Z" fill="#008272"/>')
    weather = ('<rect width="32" height="32" rx="7" fill="#1477c3"/>'
               '<circle cx="21" cy="11" r="7" fill="#ffca28"/>'
               '<path d="M9 25a5 5 0 0 1-1-10a7 7 0 0 1 13 1a4.5 4.5 0 1 1 1 9Z" fill="#fff"/>')
    install(app, root, "alpha", "拾光笔记", '<textarea placeholder="记点什么…"></textarea>', "#f8f5eb", notes)
    install(app, root, "beta", "晴雨", "<strong>26°</strong><p>晴朗，微风</p>", "#d5ebff", weather)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Jixo Browser.app"))
    app = parser.parse_args().app.resolve() / "Contents/MacOS/Jixo Browser"
    with tempfile.TemporaryDirectory(prefix="jixo-windows-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Start)
    ) as server:
        root = Path(temp).resolve()
        fixtures(app, root)
        command = [str(app), f"--data-dir={root / 'profile'}", f"--windows-test={root / 'catalogue'}",
                   f"--url=http://127.0.0.1:{server.server_port}/"]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=55)
        finally:
            server.shutdown()
        print(result.stdout.strip())
        assert result.returncode == 0, (result.returncode, result.stderr)
        for event in ["Five distinct live native windows", "Desktop grid, bundled icons and local search",
                      "Taskbar restored the app and retired both closed windows", "Native move and resize isolated",
                      "Native minimize confirmed", "Restored the existing window",
                      "Native fullscreen entry confirmed via green titlebar button", "Native fullscreen exit", "Live document and unsaved draft",
                      "Closing app and browser preserved", "Desk reopened and reused the existing browser tab",
                      "Reduced ordering motion verified", "Width change reused the browser controls",
                      "Immediate restore survived deferred minimize", "In-flight restore survived deferred minimize",
                      "Rapid fullscreen reversal completed twice",
                      "Reduced motion suppressed Desk icon animations",
                      "Floating taskbar linked four independent applications", "Show desktop kept four live windows",
                      "Native titlebar geometry, spacing, order, and trailing settings accessories confirmed",
                      "Full-color built-in and packaged settings images confirmed on transparent titlebars",
                      "Workspace restored the front browser", "Native taskbar restored the earlier minimized document",
                      "Taskbar close retired the hidden window", "Native grip dragged and snapped",
                      "Taskbar folded and expanded without taking keyboard focus",
                      "Closing Desk restored the remaining workspace", "CEF shutdown completed"]:
            assert event in result.stdout, result.stdout
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: desktop, search, taskbar, independent native app windows, bounds, minimize, restore, fullscreen and close.")


if __name__ == "__main__":
    main()
