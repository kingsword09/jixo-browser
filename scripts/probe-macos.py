#!/usr/bin/env python3
"""Run the same offline product compatibility suite on each macOS bundle."""

import argparse
import base64
from email.parser import BytesParser
from email.policy import default
import hashlib
import http.server
import json
import mimetypes
import pathlib
import re
import secrets
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlencode, urlsplit

from engine_probes import LEGACY, MEDIA, PAGE, ROOT, SCRIPTS, publish, start_record, validate


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def handle(self):
        # AbortController and canceled media range requests intentionally tear down sockets.
        try:
            super().handle()
        except (ConnectionResetError, BrokenPipeError):
            pass

    def log_message(self, *args):
        pass

    def reply(self, status, data=b"", mime="text/plain; charset=utf-8", headers=()):
        self.send_response(status)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        for key, value in headers:
            self.send_header(key, value)
        self.end_headers()
        if data:
            try:
                self.wfile.write(data)
            except (BrokenPipeError, ConnectionResetError):
                pass

    def range_data(self, data, mime):
        header = self.headers.get("Range", "")
        request = re.fullmatch(r"bytes=(\d*)-(\d*)", header)
        if not request:
            return self.reply(200, data, mime, [("Accept-Ranges", "bytes")])
        low, high = request.groups()
        if low:
            start = int(low)
            end = min(int(high), len(data) - 1) if high else len(data) - 1
        else:
            start = max(0, len(data) - int(high or "0"))
            end = len(data) - 1
        if end < start:
            return self.reply(416, headers=[("Content-Range", f"bytes */{len(data)}")])
        return self.reply(206, data[start:end + 1], mime, [
            ("Accept-Ranges", "bytes"),
            ("Content-Range", f"bytes {start}-{end}/{len(data)}"),
        ])

    def websocket(self):
        key = self.headers.get("Sec-WebSocket-Key")
        if not key or self.headers.get("Origin") != self.server.allowed_origin:
            return self.reply(403)
        token = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(token).decode())
        self.end_headers()
        self.close_connection = True
        self.connection.settimeout(4)
        try:
            flags = self.rfile.read(2)
            if len(flags) != 2 or flags[0] != 0x81 or not flags[1] & 0x80:
                return
            size = flags[1] & 127
            if size > 100:
                return
            mask = self.rfile.read(4)
            text = bytes(part ^ mask[index % 4] for index, part in enumerate(self.rfile.read(size)))
            payload = b"echo:" + text
            self.wfile.write(bytes([0x81, len(payload)]) + payload + bytes([0x88, 0]))
        except (OSError, TimeoutError):
            pass

    def do_GET(self):
        path = urlsplit(self.path).path
        if self.server.cors_only and path not in {"/allow", "/block"}:
            return self.reply(404)
        if path in {"/allow", "/block"}:
            headers = [("Access-Control-Allow-Origin", self.server.allowed_origin)] if path == "/allow" else []
            return self.reply(200, b"cors-42", headers=headers)
        if path.startswith("/media/"):
            name = path.removeprefix("/media/")
            if name in MEDIA:
                media = ROOT / "media" / name
                kind = {".m4a": "audio/mp4", ".ogg": "audio/ogg", ".wav": "audio/wav"}.get(media.suffix)
                return self.range_data(media.read_bytes(), kind or mimetypes.guess_type(name)[0])
            return self.reply(404)
        if path.startswith(("/scripts/", "/assets/")):
            repo = ROOT / "html5test"
            asset = (repo / path.lstrip("/")).resolve()
            if asset.is_relative_to(repo.resolve()) and asset.is_file():
                return self.reply(200, asset.read_bytes(), mimetypes.guess_type(path)[0] or "application/octet-stream")
            return self.reply(404)
        parts = path.split("/")
        if len(parts) != 4 or parts[1:3] != ["compat", self.server.token]:
            return self.reply(404)
        endpoint = parts[3]
        if not endpoint:
            return self.reply(200, PAGE, "text/html; charset=utf-8")
        if endpoint == "gpu":
            return self.reply(200, (ROOT / "webgpu-probe.html").read_bytes(), "text/html; charset=utf-8")
        if endpoint == "legacy":
            legacy = LEGACY.replace(b"__RESULT_URL__", f"/compat/{parts[2]}/results".encode())
            return self.reply(200, legacy, "text/html; charset=utf-8")
        if endpoint in SCRIPTS:
            return self.reply(200, SCRIPTS[endpoint].encode(), "text/javascript; charset=utf-8")
        if endpoint == "range":
            return self.range_data(b"0123456789", "text/plain")
        if endpoint == "events":
            return self.reply(200, b"data: event-42\n\n", "text/event-stream")
        if endpoint == "sw-ping":
            return self.reply(200, b"network-fallback")
        if endpoint == "socket":
            return self.websocket()
        if endpoint == "slow":
            time.sleep(1)
            return self.reply(200, b"should be canceled")
        if endpoint == "continue-stream":
            self.server.resume_stream.set()
            return self.reply(204)
        if endpoint == "stream":
            event = self.server.resume_stream
            left = b"A" * 24576
            tail_size = 24576
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Content-Length", str(len(left) + tail_size))
            self.end_headers()
            try:
                self.wfile.write(left)
                self.wfile.flush()
                released = event.wait(2.5)
                self.wfile.write((b"B" if released else b"C") * tail_size)
            except (BrokenPipeError, ConnectionResetError):
                pass
            return
        return self.reply(404)

    def do_POST(self):
        path = urlsplit(self.path).path.split("/")
        if self.server.cors_only or len(path) != 4 or path[1:3] != ["compat", self.server.token]:
            return self.reply(404)
        if self.headers.get("Origin") != self.server.allowed_origin:
            return self.reply(403)
        if path[3] not in ("echo", "multipart", "results"):
            return self.reply(404)
        try:
            size = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            return self.reply(400)
        if size < 1 or size > 128 * 1024:
            return self.reply(400)
        content = self.rfile.read(size)
        if path[3] == "echo":
            return self.reply(200, content, "application/octet-stream")
        if path[3] == "multipart":
            header = f"Content-Type: {self.headers['Content-Type']}\r\n\r\n".encode()
            multipart = BytesParser(policy=default).parsebytes(header + content)
            for part in multipart.iter_parts():
                if part.get_filename():
                    return self.reply(200, part.get_filename().encode() + b":" + part.get_payload(decode=True))
            return self.reply(400)
        if path[3] == "results":
            try:
                report = json.loads(content)
            except (UnicodeError, ValueError):
                return self.reply(400)
            if self.server.result is not None or not isinstance(report, dict):
                return self.reply(409)
            self.server.result = report
            return self.reply(204)
        return self.reply(404)


def run_probe(executable, probe, turn_port):
    with (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as main,
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as cross,
        tempfile.TemporaryDirectory(prefix="fde2e-compat-") as temp,
    ):
        origin = f"http://127.0.0.1:{main.server_port}"
        main.token = secrets.token_hex(16)
        main.resume_stream = threading.Event()
        main.result = None
        for server in (main, cross):
            server.cors_only = server is cross
            server.allowed_origin = origin
            threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True).start()
        try:
            query = {"cross": f"http://127.0.0.1:{cross.server_port}"}
            if probe == "turn":
                query["turn"] = f"127.0.0.1:{turn_port}"
            endpoint = probe if probe in ("legacy", "gpu") else ""
            url = f"{origin}/compat/{main.token}/{endpoint}?{urlencode(query)}"
            command = [str(executable), "--smoke-test", f"--data-dir={temp}/profile", f"--url={url}"]
            process = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     text=True, timeout=60)
            if process.returncode != 0 or main.result is None:
                raise RuntimeError(f"{probe} exit {process.returncode}\n{process.stdout[-3000:]}")
            summary = validate(probe, main.result)
            print(f"{probe}  {summary}", flush=True)
            if probe in ("functional", "turn"):
                for _, name, state, detail in main.result["results"]:
                    if state != "PASS":
                        print(f"  {name}  {state}  {detail}", flush=True)
            return {"summary": summary, "report": main.result, "exit_code": process.returncode}
        finally:
            main.shutdown()
            cross.shutdown()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=pathlib.Path, default=pathlib.Path("dist/Fde2e Browser.app"))
    parser.add_argument("--rounds", type=int, default=2)
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("dist/compatibility.json"))
    parser.add_argument("--turn-port", type=int, help="Optional authenticated test TURN service on loopback UDP")
    args = parser.parse_args()
    if args.rounds < 1 or (args.turn_port is not None and not 1 <= args.turn_port <= 65535):
        parser.error("Expected positive rounds and a valid loopback port")
    executable, record = start_record(args.app, pathlib.Path(__file__))
    probes = ["functional", "legacy", "gpu"] + (["turn"] if args.turn_port else [])
    for number in range(1, args.rounds + 1):
        print(f"Round {number} of {args.rounds}", flush=True)
        record["runs"].append({name: run_probe(executable, name, args.turn_port) for name in probes})
    publish(record, args.out)


if __name__ == "__main__":
    main()
