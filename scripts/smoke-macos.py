#!/usr/bin/env python3
"""Verify a sandboxed CEF renderer, its page frames and orderly host exit."""

import ctypes
import http.server
import pathlib
import subprocess
import sys
import tempfile
import threading
import time


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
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


def main():
    app = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "dist/Fde2e Browser.app").resolve()
    executable = app / "Contents/MacOS/Fde2e Browser"
    with tempfile.TemporaryDirectory(prefix="fde2e-smoke-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    ) as server:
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
                        f"--url=http://127.0.0.1:{server.server_port}/",
                        f"--data-dir={temp}/profile",
                        "--smoke-test",
                    ],
                    stdout=output,
                    stderr=subprocess.STDOUT,
                )
                try:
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
    print("macOS x64 acceptance passed: renderer, JavaScript, animation and clean shutdown.")


if __name__ == "__main__":
    main()
