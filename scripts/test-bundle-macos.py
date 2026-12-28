#!/usr/bin/env python3
import argparse
import hashlib
import http.server
import json
from pathlib import Path
import shutil
import sqlite3
import platform
import subprocess
import tempfile
import threading
import zipfile

from engine_probes import application_files, publish, start_record, validate_application


FIXTURE = Path(__file__).parent / "plaoc-fixture"
APP_ID = "local.demo.dweb"
EXTRA_ASSETS = {
    "测试 data.bin": bytes([0, 42, 255, 128]),
    "block.bin": bytes(i % 251 for i in range(262147)),
    "sample.webm": (Path(__file__).parent / "probes/media/vp8.webm").read_bytes(),
}


def pack(folder, extra=None, assets=EXTRA_ASSETS):
    archive = folder / "demo.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as output:
        for path in sorted(FIXTURE.rglob("*")):
            if (path.is_file() and path.name != ".DS_Store"
                    and path.relative_to(FIXTURE).as_posix().removeprefix("usr/www/") not in assets):
                output.writestr(str(path.relative_to(FIXTURE)), path.read_bytes())
        for name, data in assets.items():
            output.writestr("usr/www/" + name, data)
        if extra == "traversal":
            output.writestr("usr/www/../server/private", b"private")
        elif extra == "symlink":
            link = zipfile.ZipInfo("usr/www/link")
            link.create_system = 3
            link.external_attr = 0o120777 << 16
            output.writestr(link, "../server/plaoc.server.js")
    return {
        "id": APP_ID, "name": "Local demo", "version": "1.0.0",
        "short_name": "Demo", "categories": ["application"],
        "server": {"root": "/usr", "entry": "/server/plaoc.server.js"},
        "minTarget": 3, "maxTarget": 3,
        "bundle_url": "./demo.zip",
        "bundle_hash": "sha256:" + hashlib.sha256(archive.read_bytes()).hexdigest(),
        "bundle_size": archive.stat().st_size,
    }


def pack_with_cli(folder, assets):
    web = folder / "web"
    shutil.copytree(FIXTURE / "usr/www", web)
    for name, data in assets.items():
        (web / name).parent.mkdir(parents=True, exist_ok=True)
        (web / name).write_bytes(data)
    (folder / "manifest.json").write_text(json.dumps({
        "id": APP_ID, "name": "Local demo", "short_name": "Demo",
        "version": "1.0.0", "categories": ["application"],
    }))
    subprocess.run(["plaoc", "--version"], cwd=folder, check=True, timeout=30)
    subprocess.run(["plaoc", "bundle", "./web", "--out", "./packed"], cwd=folder,
                   check=True, timeout=60, stdout=subprocess.DEVNULL)
    return folder / "packed/metadata.json"


class Installation:

    def __init__(self, binary, root):
        self.binary = binary
        self.directory = root / "installed"
        self.db = self.directory / "local-apps.sqlite3"

    def run(self, *args, reject=None):
        result = subprocess.run([self.binary, f"--data-dir={self.directory}", *args],
                                text=True, capture_output=True, timeout=12)
        if reject is None:
            assert result.returncode == 0, (result.stderr, args)
        else:
            assert result.returncode != 0 and reject in result.stderr, (result.stderr, args)
        return result.stdout.strip()

    def versions(self, *args):
        return {item["id"]: item["version"] for item in json.loads(self.run("--list-apps", *args))}

    def snapshot(self):
        with sqlite3.connect(self.db.as_uri() + "?mode=ro", uri=True) as db:
            return db.execute("""SELECT a.active_revision,r.metadata,r.package_digest,r.package_size,
                (SELECT count(*) FROM revision_files f WHERE f.app_id=a.app_id AND f.revision=a.active_revision),
                (SELECT count(*) FROM file_chunks c WHERE c.app_id=a.app_id AND c.revision=a.active_revision)
                FROM apps a JOIN app_revisions r ON r.app_id=a.app_id AND r.revision=a.active_revision
                WHERE a.app_id=? AND a.state='active'""", (APP_ID,)).fetchone()

    def prepare(self, source):
        root = self.directory.parent
        old = root / "old.zip"
        with zipfile.ZipFile(old, "w", zipfile.ZIP_DEFLATED) as output:
            output.writestr("usr/www/index.html", "<title>old-version</title>")
        valid = json.loads(source.read_text())
        archive = source.parent / valid["bundle_url"]
        legacy = valid | {"version": "0.9.9", "bundle_url": "./old.zip", "bundle_size": old.stat().st_size,
                          "bundle_hash": "sha256:" + hashlib.sha256(old.read_bytes()).hexdigest()}
        old_manifest = root / "previous.json"
        install = f"--install-manifest={old_manifest}"
        update = f"--update-manifest={source}"
        old_manifest.write_text(json.dumps(legacy))
        assert self.versions() == {} and not self.directory.exists()
        self.run(update, reject="not installed")
        self.run(install)
        self.run(install, reject="already installed")
        self.run(f"--update-manifest={old_manifest}", reject="newer application version")
        assert self.versions("--profile=工作") == {}
        self.run(install, "--profile=工作")
        self.other = "second.demo.dweb"
        old_manifest.write_text(json.dumps(legacy | {"id": self.other}))
        self.run(install)
        assert self.versions() == {APP_ID: "0.9.9", self.other: "0.9.9"}
        previous = self.snapshot()
        old_manifest.write_text(json.dumps(legacy | {"version": "0.9.1"}))
        self.run(f"--update-manifest={old_manifest}", reject="newer application version")
        old_manifest.write_text(json.dumps(legacy | {"version": "2.0", "bundle_hash": "sha256:" + "0" * 64}))
        self.run(f"--update-manifest={old_manifest}", reject="bundle_hash mismatch")
        assert self.snapshot() == previous
        with sqlite3.connect(self.db) as db:
            db.execute("CREATE TRIGGER reject_write BEFORE INSERT ON app_revisions "
                       "BEGIN SELECT RAISE(ABORT, 'fixture write failure'); END")
        self.run(update, reject="fixture write failure")
        assert self.snapshot() == previous
        with sqlite3.connect(self.db) as db:
            db.execute("DROP TRIGGER reject_write")
        self.run(update)
        current = self.snapshot()
        assert current[0] != previous[0] and current[2] == valid["bundle_hash"].removeprefix("sha256:")
        assert current[3] == valid["bundle_size"] and current[4] > 1 and current[5] >= current[4]
        for path in [source, archive, old, old_manifest]:
            path.unlink()
        assert self.versions() == {APP_ID: "1.0.0", self.other: "0.9.9"}
        assert self.versions("--profile=工作") == {APP_ID: "0.9.9"}
        print("Two installed apps, isolated profiles, rollback and upgrade confirmed after source removal.", flush=True)

    def finish(self, launch):
        with sqlite3.connect(self.db) as db:
            db.execute("""UPDATE asset_chunks SET data=zeroblob(byte_size)
                WHERE digest IN (SELECT c.chunk_digest FROM file_chunks c
                    JOIN revision_files f ON f.app_id=c.app_id AND f.revision=c.revision AND f.path=c.path
                    JOIN apps a ON a.app_id=f.app_id AND a.active_revision=f.revision
                    WHERE a.app_id=? AND f.path='index.html')""", (APP_ID,))
        corrupt = list(launch)
        corrupt[1] = f"--data-dir={self.directory.parent / 'corrupt-profile'}"
        result = subprocess.run(corrupt, capture_output=True, text=True, timeout=20)
        assert result.returncode != 0 and "Application asset read failed" in result.stderr, result.stderr
        self.run(f"--uninstall-app={APP_ID}")
        self.run(f"--uninstall-app={APP_ID}", reject="not installed")
        self.run(f"--open-app={APP_ID}", reject="not installed in this profile")
        assert self.snapshot() is None and self.versions() == {self.other: "0.9.9"}
        assert self.versions("--profile=工作") == {APP_ID: "0.9.9"}
        print("Stored ZIP corruption refused. Uninstall left the second app and named profile intact.")


class StartPage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
            body = b"""<!doctype html><title>Ordinary profile</title>
                <script>localStorage.setItem("scope","ordinary");</script>"""
        elif self.path.startswith("/outbound?"):
            body = b"""<!doctype html><title>Unexpected profile</title>
                <script>
                const params = new URL(location.href).searchParams;
                if (window.opener === null && localStorage.getItem("scope") === "ordinary" &&
                    params.get("token") === "a+b" && location.hash === "#here") {
                  document.title = "ordinary-outbound-" + params.get("case");
                }
                </script>"""
            self.server.outbound.append(self.path)
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("dist/Jixo Browser.app"))
    parser.add_argument("--plaoc", action="store_true", help="use the installed plaoc CLI for the valid package")
    parser.add_argument("--installed", action="store_true", help="exercise the persistent application store")
    parser.add_argument("--engine-out", type=Path, help="also run functional, offline HTML5test and WebGPU pages")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Assertions must be enabled to run this acceptance suite")
    assets = EXTRA_ASSETS
    if args.engine_out:
        app, evidence = start_record(args.app, Path(__file__))
        assets = assets | application_files((FIXTURE / "usr/www/index.html").read_bytes())
        evidence["installed"] = args.installed
        evidence["packager"] = "plaoc" if args.plaoc else "python"
    else:
        app = args.app.resolve() / "Contents/MacOS/Jixo Browser"
    with tempfile.TemporaryDirectory(prefix="jixo-package-") as temp, (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), StartPage)
    ) as server:
        root = Path(temp)
        profile = root / "profile"
        manifest = root / "metadata.json"
        command = [str(app), f"--data-dir={profile}", f"--app-manifest={manifest}",
                   "--bundle-test", f"--url=http://127.0.0.1:{server.server_port}/"]
        valid = pack(root)
        for change, expected in [
            ({"bundle_hash": "sha256:" + "0" * 64}, "bundle_hash mismatch"),
            ({"bundle_size": 1}, "bundle_size mismatch"),
            ({"bundle_url": "../demo.zip"}, "neighboring ZIP"),
            ({"id": "dns.std.dweb"}, "reserved"),
            ("traversal", "Unsafe ZIP"),
            ("symlink", "Unsafe ZIP"),
        ]:
            manifest.write_text(json.dumps(pack(root, change) if isinstance(change, str) else valid | change))
            result = subprocess.run(command, capture_output=True, text=True, timeout=10)
            assert result.returncode != 0 and expected in result.stderr and not profile.exists(), result.stderr
        print("Rejected six malformed packages before creating a browser profile.", flush=True)
        if args.plaoc:
            manifest = pack_with_cli(root, assets)
        else:
            manifest.write_text(json.dumps(pack(root, assets=assets)))
        if args.engine_out:
            evidence["bundle_hash"] = json.loads(manifest.read_text())["bundle_hash"]
        if args.installed:
            installation = Installation(app, root)
            installation.prepare(manifest)
            command[2:4] = [f"--open-app={APP_ID}", f"--installed-bundle-test={installation.directory}"]
        else:
            command[2] = f"--app-manifest={manifest}"
        server.outbound = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=50 if args.engine_out else 35)
            if result.returncode == 0 and args.installed:
                installation.finish(command)
        finally:
            server.shutdown()
        if not args.engine_out:
            print(result.stdout.strip())
        assert result.returncode == 0, result.stdout[-1000:] + result.stderr
        assert "CEF shutdown completed" in result.stdout
        assert server.outbound == [f"/outbound?case={name}&token=a%2Bb"
                                   for name in ("direct", "popup", "dweb", "typed", "dweb-popup")], server.outbound
        assert "DWeb popup opened without opener" in result.stdout
        assert "same-origin popup retained application storage" in result.stdout
        assert "survived automatic navigation and unrelated DWeb link" in result.stdout
        assert "CEF application assets unavailable in the ordinary browser" in result.stdout
        assert "directory click restored the live document" in result.stdout
        assert "application reopened with retained storage" in result.stdout
        assert "private profile cannot discover or reopen" in result.stdout
        if args.installed:
            assert "manager verified status, app details and reactivation" in result.stdout
        else:
            assert "manager excluded preview and private apps" in result.stdout
        report = json.loads(next(line.removeprefix("Bundle report ") for line in result.stdout.splitlines()
                                 if line.startswith("Bundle report ")))
        assert report["origin"] == f"https://www.{APP_ID}" and report["secure"] and report["empty"], report
        assert report["worker"] == [42, 127, 255] and report["detached"], report
        assert report["bytes"] == [0, 42, 255, 128] and report["mime"] == "application/octet-stream", report
        assert [report[k] for k in ["serverPath", "missing", "write"]] == [404, 404, 405], report
        assert report["serviceWorker"] == "worker-intercepted", report
        assert report["workerRange"] == [206, "bytes 249-252/262147", 249, 250, 0, 1], report
        assert report["frames"] == {"policy": "frame-ancestors 'self'; object-src 'none'",
                                    "sameOrigin": True, "control": True, "blocked": True}, report
        assert report["ranges"] == [[206, 131085], [206, 6], [206, 4], [206, 2],
                                    [416, 0], [416, 0], [200, 262147], [200, 262147],
                                    [200, 0], [200, 262147]], report
        seek = report["seek"]
        assert (seek["width"], seek["height"], seek["duration"]) == (96, 64, 1), seek
        assert abs(seek["currentTime"] - 0.75) < 0.01 and seek["changed"] > 100, seek
        with sqlite3.connect((profile / "browser-library.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            assert not db.execute("SELECT url FROM visits WHERE url LIKE '%demo.dweb%' OR url LIKE 'https://jmm.browser.dweb/%'").fetchall()
        if args.engine_out:
            measurements = report.pop("engine")
            validate_application(measurements, report["origin"])
            evidence["runs"].append(measurements)
            evidence["lifecycle"] = report
            evidence["exit_code"] = result.returncode
            publish(evidence, args.engine_out)
        print(f"macOS {'x64' if platform.machine() == 'x86_64' else platform.machine()} acceptance passed: verified bundle, isolated origin, binary, workers and storage.")


if __name__ == "__main__":
    main()
