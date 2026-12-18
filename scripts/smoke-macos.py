#!/usr/bin/env python3
"""Verify a sandboxed CEF renderer, its page frames and orderly host exit."""

import argparse
import base64
import hashlib
import ctypes
import http.server
import pathlib
import sqlite3
import platform
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlencode, urlsplit


ATTACHMENT = bytes(range(256)) * 8192


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/modules":
            self.server.visits.append(self.path)
            self.respond(200, "text/html", b"""<!doctype html><meta charset=utf-8>
<script>
fetch("https://dns.std.dweb/query?app_id=web.browser.dweb")
  .then(() => document.title = "module-origin-leaked",
        () => document.title = "module-origin-blocked");
</script>""")
        elif self.path.startswith("/routes/"):
            self.server.visits.append(self.path)
            path = urlsplit(self.path).path
            if path == "/routes/start":
                page = b"""<!doctype html><meta charset=utf-8>
<a id="open" style="position:fixed;inset:0">Open in DWeb Browser</a>
<script>
const openLink = suffix => "dweb://openinbrowser?url=" + encodeURIComponent(location.origin + "/routes/" + suffix);
document.getElementById('open').href = openLink("second?arg=a%2Bb&value=42#keep");
const attempt = document.createElement("a");
attempt.href = openLink("blocked");
attempt.click();
setTimeout(() => document.title = "route-start", 120);
</script>"""
            elif path == "/routes/private":
                page = b"""<!doctype html><title>route-private</title>
<a id="private" style="position:fixed;inset:0">Private link</a>
<script>
localStorage.setItem("private-route", "same-context");
document.getElementById("private").href = "dweb://openinbrowser?url=" +
    encodeURIComponent(location.origin + "/routes/inherited");
</script>"""
            elif path == "/routes/inherited":
                page = b"""<!doctype html><script>
document.title = localStorage.getItem("private-route") === "same-context" ? "route-inherited" : "wrong-profile";
</script>"""
            elif path in ("/routes/second", "/routes/third", "/routes/fourth"):
                page = ("<!doctype html><title>route-" + path.split("/")[-1] + "</title>").encode()
            else:
                return self.respond(404, "text/plain", b"Unexpected browser route")
            self.respond(200, "text/html", page)
        elif self.path in ("/javascript/first", "/javascript/second"):
            self.server.visits.append(self.path)
            self.respond(200, "text/html", """<!doctype html><meta charset=utf-8>
<script>
const initialized = window.initCount === 1 && window.hostSeed === 40;
document.title = initialized ? "init-" + location.pathname.split("/").pop() : "init-failed-" + window.initCount + "-" + window.hostSeed;
let peer;
window.addEventListener("message", event => {
    if (event.source !== window || event.origin !== location.origin) return;
    if (event.data === "通道 A 🦀" && event.ports.length === 1) {
        peer = event.ports[0];
        const nested = new MessageChannel();
        nested.port1.onmessage = ({data}) => {
            if (!(data instanceof Uint8Array) || data.length !== 65539 ||
                !data.every((value, index) => value === index % 256)) {
                nested.port1.postMessage("Bad binary data");
                return;
            }
            const padded = new Uint8Array(data.length + 6);
            padded.set(data, 3);
            nested.port1.postMessage(padded.subarray(3, padded.length - 3));
            const buffer = new Uint8Array([0,255,42]).buffer;
            nested.port1.postMessage(buffer, [buffer]);
        };
        peer.postMessage("来自页面 🌐", [nested.port2]);
        peer.postMessage("second");
    } else if (event.data instanceof Uint8Array && event.data.join() === "0,128,255") {
        peer.postMessage("window bytes ok");
    }
});
</script>
<iframe srcdoc="<p>Subframe</p>"></iframe>""".encode())
        elif self.path.startswith("/scope/"):
            self.server.visits.append(self.path)
            self.respond(200, "text/html", b"""<!doctype html><meta charset=utf-8>
<a style="position:fixed;inset:0" href="/scope/popup" target="_blank">Open popup</a>
<script>
const name = location.pathname.split("/").pop();
const cookie = () => document.cookie.split("; ").find(c => c.startsWith("scope="))?.slice(6) || "";
const stored = () => localStorage.getItem("scope") || "";
const expected = name === "popup" ? "a" : name.startsWith("read-") ? name.slice(5) : "";
let valid = cookie() === expected && stored() === expected;
if (valid && !expected) {
  document.cookie = "scope=" + name + "; Max-Age=3600; Path=/; SameSite=Lax";
  localStorage.setItem("scope", name);
  valid = cookie() === name && stored() === name;
}
requestAnimationFrame(() => requestAnimationFrame(() => {
  document.title = (valid ? "scope-" : "storage-failed-") + name;
}));
</script>""")
        elif self.path in ("/first", "/second", "/popup"):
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


def verify_routes(profile, port, visits):
    expected = ["/routes/start", "/routes/second?arg=a%2Bb&value=42", "/routes/third", "/routes/fourth"]
    # Back may hit the in-memory page cache or issue one more request.
    assert visits[-2:] == ["/routes/private", "/routes/inherited"], visits
    assert visits[:-2] in (expected, expected + ["/routes/third"]), visits
    db = sqlite3.connect((profile / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True)
    try:
        urls = [entry[0] for entry in db.execute("SELECT url FROM visits")]
        origin = f"http://127.0.0.1:{port}"
        assert len(urls) == 4 and all(url.startswith(origin + "/routes/") for url in urls), urls
        assert set(url.split("#")[0] for url in urls) == {origin + path for path in expected}, urls
    finally:
        db.close()


def verify_profiles(profile, port, visits):
    origin = f"http://127.0.0.1:{port}/scope/"
    assert visits == ["/scope/" + path for path in (
        "normal", "named", "a", "read-a", "popup", "b", "reset", "read-named", "read-normal"
    )], visits
    key = b"web.browser.dweb/" + base64.urlsafe_b64encode("工作 / Mac".encode())
    named = profile / ("Profile-" + hashlib.sha256(key).hexdigest())
    databases = list(profile.rglob("browser-library.sqlite3"))
    assert len(databases) == 2, databases
    for directory, name in ((profile, "normal"), (named, "named")):
        db = sqlite3.connect((directory / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True)
        try:
            history = set(db.execute("SELECT url FROM visits"))
            assert history == {(origin + name,), (origin + "read-" + name,)}, history
            bookmarks = db.execute("SELECT url FROM bookmarks").fetchall()
            assert bookmarks == [(origin + name,)], bookmarks
        finally:
            db.close()
    print("Two persistent libraries verified. No private visits or private bookmarks found.")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", nargs="?", type=pathlib.Path, default=pathlib.Path("dist/Fde2e Browser.app"))
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--navigation", action="store_true")
    group.add_argument("--profiles", action="store_true")
    group.add_argument("--javascript", action="store_true")
    group.add_argument("--routes", action="store_true")
    group.add_argument("--modules", action="store_true")
    args = parser.parse_args()
    page, mode = "", "--smoke-test"
    if args.navigation:
        page, mode = "first", "--navigation-test"
    elif args.profiles:
        page, mode = "scope/normal", "--profiles-test"
    elif args.javascript:
        page, mode = "javascript/first", "--javascript-test"
    elif args.routes:
        page, mode = "routes/start", "--routes-test"
    elif args.modules:
        page, mode = "modules", "--modules-test"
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
        address = f"http://127.0.0.1:{server.server_port}/{page}"
        if args.routes:
            address = "dweb://openinbrowser?" + urlencode({"url": address})
        log = pathlib.Path(temp) / "host.log"
        try:
            with log.open("w") as output:
                browser = subprocess.Popen(
                    [
                        str(executable),
                        f"--url={address}",
                        f"--data-dir={temp}/profile",
                        mode,
                    ],
                    stdout=output,
                    stderr=subprocess.STDOUT,
                )
                try:
                    if args.modules:
                        assert browser.wait(timeout=35) == 0, "Module acceptance failed."
                        assert server.visits == ["/modules"], server.visits
                        db_path = pathlib.Path(temp) / "profile/browser-library.sqlite3"
                        with sqlite3.connect(db_path.as_uri() + "?mode=ro", uri=True) as db:
                            history = db.execute("SELECT url FROM visits").fetchall()
                            assert history == [(address,)], history
                    elif args.routes:
                        assert browser.wait(timeout=35) == 0, "DWeb link acceptance failed."
                        verify_routes(pathlib.Path(temp) / "profile", server.server_port, server.visits)
                    elif args.javascript:
                        assert browser.wait(timeout=35) == 0, "JavaScript acceptance failed."
                        assert server.visits == ["/javascript/first", "/javascript/second"], server.visits
                    elif args.profiles:
                        assert browser.wait(timeout=45) == 0, "Profile acceptance failed."
                        verify_profiles(pathlib.Path(temp) / "profile", server.server_port, server.visits)
                    elif args.navigation:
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
            if args.modules:
                assert "CEF module queries, owner, category, errors and origin isolation confirmed" in trace, trace
                assert "CEF module open and private directory confirmed" in trace, trace
                print(trace.strip())
            elif args.routes:
                assert "CEF DWeb link launch, click, search, module alias and tab targets confirmed" in trace, trace
                assert "DWeb link inherited the private session and its same-origin marker" in trace, trace
                assert "NSWorkspace found a browser for the system target" in trace, trace
                print(trace.strip())
            elif args.javascript:
                assert "CEF initialization before both documents, main-frame scope confirmed" in trace, trace
                assert "CEF awaited JS values, out-of-order completion" in trace, trace
                assert "CEF nested MessagePort transfer, ordered text, 65539-byte subarray" in trace, trace
                assert "CEF old message port rejected after navigation" in trace, trace
                assert "CEF pending expression canceled on view closure" in trace, trace
                print(trace.strip())
            elif args.profiles:
                assert "Observers can only be added once" not in trace, trace
                assert "CEF profile contexts, private session reset and popup inheritance confirmed" in trace, trace
                print(trace.strip())
            elif args.navigation:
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
    if args.modules:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: DWeb module lookup, origin isolation and launch.")
    elif args.routes:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: DWeb browser deep links, tab selection and history.")
    elif args.javascript:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: document-start scripts, awaited JS, message ports and view disposal.")
    elif args.profiles:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: cookies, localStorage, named and private sessions, tabs and popup.")
    elif args.navigation:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: navigation, tabs, popup, home, bookmarks, history and provider.")
    else:
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: renderer, JavaScript, animation and clean shutdown.")


if __name__ == "__main__":
    main()
