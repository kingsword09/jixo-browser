#!/usr/bin/env python3
"""Verify a sandboxed CEF renderer, its page frames and orderly host exit."""

import argparse
import ctypes
import http.server
import pathlib
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time


ATTACHMENT = bytes(range(256)) * 8192


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path in ("/first", "/second", "/popup"):
            self.server.visits.append(self.path)
            if self.path == "/second":
                page = b"""<!doctype html><meta charset=utf-8>
<a style="position:fixed;inset:0" href="/popup" target="_blank">Open tab</a>
<script>
const reloaded = performance.getEntriesByType('navigation')[0].type === 'reload';
let hidden = false;
document.addEventListener('visibilitychange', () => {
  if (document.hidden) hidden = true;
  else if (hidden && reloaded) document.title = 'nav-retained';
});
requestAnimationFrame(() => document.title = reloaded ? 'nav-reloaded' : 'nav-second');
</script>"""
            else:
                title = "nav-first" if self.path == "/first" else "nav-popup"
                page = f"<!doctype html><title>{title}</title><h1>{title}</h1>".encode()
            if self.path == "/first":
                page += b'<a style="position:fixed;inset:0" href="/attachment" download>Save attachment</a>'
            self.respond(200, "text/html", page)
        elif self.path in ("/attachment", "/cancel-attachment", "/dialog-attachment"):
            self.send_response(200)
            self.send_header("Content-Disposition", 'attachment; filename="test-file.bin"')
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(ATTACHMENT)))
            self.end_headers()
            try:
                for offset in range(0, len(ATTACHMENT), 16384):
                    self.wfile.write(ATTACHMENT[offset:offset + 16384])
                    time.sleep(0.027)
            except (BrokenPipeError, ConnectionResetError):
                pass
        elif self.path == "/":
            self.server.page_requested.set()
            page = b"""<!doctype html><meta charset=utf-8><title>Fde2e acceptance</title>
<h1>Fde2e browser acceptance</h1>
<script>
const bytes = new Uint8Array([19, 23]);
if (bytes[0] + bytes[1] === 42) {
  requestAnimationFrame(() => requestAnimationFrame(async () => {
    const response = await fetch('/verified');
    if (response.ok && await response.text() === 'ok') {
      document.title = 'fde2e-renderer-ready';
    }
  }));
}
</script>"""
            self.respond(200, "text/html", page)
        elif self.path == "/verified":
            # Keep the renderer alive long enough for the host process check.
            self.server.renderer_ready.set()
            if self.server.renderer_observed.wait(5):
                self.respond(200, "text/plain", b"ok")
            else:
                self.respond(500, "text/plain", b"renderer not observed")
        else:
            self.respond(404, "text/plain", b"")

    def respond(self, status, media_type, content):
        self.send_response(status)
        self.send_header("Content-Type", media_type)
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *_):
        pass


def observe_renderer(browser_pid):
    sandbox = ctypes.CDLL("/usr/lib/libsandbox.1.dylib")
    processes = subprocess.check_output(["ps", "-axww", "-o", "pid=,ppid=,command="], text=True)
    for line in processes.splitlines():
        fields = line.split(None, 2)
        if len(fields) != 3:
            continue
        pid, parent, command = fields
        if (
            parent == str(browser_pid)
            and "Fde2e Browser Helper (Renderer)" in command
            and "--type=renderer" in command
            and "--no-sandbox" not in command
            and sandbox.sandbox_check(int(pid), None, 0) == 1
        ):
            return True
    return False


def verify_library(profile, port):
    origin = f"http://127.0.0.1:{port}"
    db = sqlite3.connect((profile / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True)
    try:
        bookmarks = db.execute("SELECT title,url FROM bookmarks").fetchall()
        assert bookmarks == [("nav-first", origin + "/first")], bookmarks
        history = db.execute("SELECT url FROM visits ORDER BY url").fetchall()
        assert history == [(origin + path,) for path in ("/first", "/popup", "/second")], history
        provider = db.execute("SELECT value FROM settings WHERE key='provider'").fetchone()
        assert provider == ("https://www.baidu.com/s",), provider
        rows = db.execute("SELECT status,received,total,path FROM downloads ORDER BY id").fetchall()
        assert [row[0] for row in rows] == ["complete", "canceled", "canceled"], rows
        assert rows[0][1:3] == (len(ATTACHMENT), len(ATTACHMENT)), rows
        assert pathlib.Path(rows[0][3]).resolve() == (profile / "fixture.bin").resolve(), rows
        assert (profile / "fixture.bin").read_bytes() == ATTACHMENT
        assert not (profile / "cancel.bin").exists()
        assert not (profile / "fde2e-dialog-fixture.bin").exists()
        print(f"Download verified, {len(ATTACHMENT)} bytes match, second transfer canceled.")
    finally:
        db.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", nargs="?", type=pathlib.Path, default=pathlib.Path("dist/Fde2e Browser.app"))
    parser.add_argument("--navigation", action="store_true")
    args = parser.parse_args()
    app = args.app.resolve()
    executable = app / "Contents/MacOS/Fde2e Browser"
    with tempfile.TemporaryDirectory(prefix="fde2e-smoke-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    ) as server:
        server.visits = []
        server.page_requested = threading.Event()
        server.renderer_ready = threading.Event()
        server.renderer_observed = threading.Event()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        log = pathlib.Path(temp) / "host.log"
        try:
            with log.open("w") as output:
                browser = subprocess.Popen(
                    [
                        str(executable),
                        f"--url=http://127.0.0.1:{server.server_port}/" + ("first" if args.navigation else ""),
                        f"--data-dir={temp}/profile",
                        "--navigation-test" if args.navigation else "--smoke-test",
                    ],
                    stdout=output,
                    stderr=subprocess.STDOUT,
                )
                try:
                    if args.navigation:
                        assert browser.wait(timeout=45) == 0, "Navigation acceptance failed."
                        assert server.visits[0] == server.visits[-1] == "/first", server.visits
                        assert "/popup" in server.visits, server.visits
                        verify_library(pathlib.Path(temp) / "profile", server.server_port)
                        assert server.visits.count("/second") >= 2, server.visits
                    else:
                        deadline = time.monotonic() + 65
                        while browser.poll() is None and time.monotonic() < deadline:
                            if server.renderer_ready.wait(0.1):
                                if observe_renderer(browser.pid):
                                    server.renderer_observed.set()
                                    break
                        assert server.page_requested.is_set(), "The page was not requested."
                        assert server.renderer_ready.is_set(), "The page did not report two animation frames."
                        assert server.renderer_observed.is_set(), "Sandboxed renderer was not observed."
                        assert browser.wait(timeout=10) == 0, "The browser had a nonzero exit code."
                finally:
                    if browser.poll() is None:
                        browser.terminate()
                        try:
                            browser.wait(5)
                        except subprocess.TimeoutExpired:
                            browser.kill()
                            browser.wait()
            trace = log.read_text()
            if args.navigation:
                assert "Native macOS save panel confirmed" in trace, trace
                assert "Mac window controls, resize and restore confirmed" in trace, trace
                assert "CEF download paused" in trace and "CEF download resumed" in trace, trace
                assert "CEF attachment completion and cancellation confirmed" in trace, trace
                assert "CEF navigation and tab lifetime confirmed" in trace, trace
                print(trace.strip())
            else:
                assert "CEF renderer confirmed JavaScript and animation frames" in trace, trace
            assert "CEF shutdown completed" in trace, trace
        except Exception:
            print(log.read_text(), file=sys.stderr)
            cef_log = pathlib.Path(temp) / "profile/chrome_debug.log"
            if cef_log.exists():
                print(cef_log.read_text()[-3000:], file=sys.stderr)
            raise
        finally:
            server.shutdown()
    if args.navigation:
        print("macOS x64 acceptance passed: navigation, tabs, popup, home, bookmarks, history and provider.")
    else:
        print("macOS x64 acceptance passed: renderer, JavaScript, animation and clean shutdown.")


if __name__ == "__main__":
    main()
