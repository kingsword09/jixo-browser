"""Shared engine workloads and result checks for HTTP and packaged www pages."""

from collections import Counter
import datetime
import hashlib
import json
import pathlib
import platform
import plistlib
import tempfile


ROOT = pathlib.Path(__file__).resolve().parent / "probes"
MEDIA = {path.name for path in (ROOT / "media").iterdir() if path.is_file()}
PAGE = (ROOT / "html5-probe.html").read_bytes()
SCRIPTS = {
    "dep.mjs": "export const probe = 42;",
    "worker.js": "onmessage = event => postMessage(event.data + 1);",
    "worker.mjs": "import { probe } from './dep.mjs'; self.onmessage = () => self.postMessage(probe);",
    "shared.js": "onconnect = event => { const port = event.ports[0]; port.onmessage = msg => port.postMessage(msg.data + 1); port.start(); };",
    "offscreen.js": "onmessage = ({data: canvas}) => { const context = canvas.getContext('2d'); context.fillStyle = 'red'; context.fillRect(0,0,8,8); postMessage(context.getImageData(0,0,1,1).data.join(',')); };",
    "service.js": """
        self.addEventListener('install', event => event.waitUntil(self.skipWaiting()));
        self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
        self.addEventListener('fetch', event => {
            if (new URL(event.request.url).pathname.endsWith('/sw-ping')) {
                event.respondWith(new Response('from-service-worker'));
            }
        });
    """,
}
LEGACY = (ROOT / "offline-html5test.html").read_bytes()


def validate(probe, report, *, count=52):
    """Reject incomplete reports. A measured feature failure is still data."""
    if not isinstance(report, dict):
        raise ValueError(f"{probe} did not supply a report")
    if probe == "legacy":
        if not isinstance(report.get("score"), int) or report.get("maximum") != 588 or not report.get("details"):
            raise ValueError(f"Unexpected offline HTML5test result {report.get('error')}")
        return f"{report['score']}/{report['maximum']}"
    data = report.get("gpu", {}) if probe == "gpu" else report
    if data.get("visibility") != "visible" or data.get("secureContext") is not True:
        raise ValueError(f"{probe} requires a visible page in a secure context")
    if probe == "gpu":
        if data.get("api") is False:
            return "navigator.gpu unavailable"
        if data.get("api") is not True:
            raise ValueError("Missing WebGPU API check")
        if not data.get("device"):
            if "error" not in data:
                raise ValueError("Missing WebGPU device result")
            return "Device unavailable, " + data["error"]
        checks = data["checks"]
        if set(checks) != {"buffer", "compute", "canvas", "worker"}:
            raise ValueError(f"Incomplete GPU workload {data.get('error')}")
        if not all(isinstance(item.get("pass"), bool) for item in checks.values()):
            raise ValueError("Invalid GPU assertion")
        expected = {"buffer": [42], "compute": [42, 44, 46, 48],
                    "canvas": [255, 0, 0, 255], "worker": [0, 255, 0, 255]}
        for name, item in checks.items():
            data = item if name == "worker" else item.get("value")
            if name in ("canvas", "worker") and isinstance(data, dict):
                data = data.get("rgba")
            if item["pass"] and data != expected[name]:
                raise ValueError(f"Invalid {name} GPU readback")
            if not item["pass"] and not item.get("error"):
                raise ValueError(f"Missing {name} GPU failure detail")
        return ", ".join(f"{key} {'PASS' if item['pass'] else 'FAIL'}" for key, item in checks.items())
    cases = data.get("results", [])
    if len(cases) != (1 if probe == "turn" else count) or len({row[1] for row in cases}) != len(cases):
        raise ValueError(f"Incomplete {probe} results, received {len(cases)} cases")
    if len(data.get("presence", [])) != 18 or not all(isinstance(v, bool) for _, v in data["presence"]):
        raise ValueError("Incomplete API exposure matrix")
    if any(len(row) != 4 or row[2] not in {"PASS", "UNSUPPORTED", "FAIL", "TIMEOUT"} for row in cases):
        raise ValueError("Invalid case result")
    return dict(Counter(row[2] for row in cases))


def workload_hash():
    digest = hashlib.sha256()
    paths = [p for p in ROOT.rglob("*") if p.is_file() and p.name != ".DS_Store"]
    for path in sorted(paths):
        digest.update(path.relative_to(ROOT).as_posix().encode() + b"\0")
        digest.update(hashlib.sha256(path.read_bytes()).digest())
    return digest.hexdigest()


def start_record(app, runner):
    bundle = app.resolve() / "Contents"
    info = plistlib.loads((bundle / "Info.plist").read_bytes())
    executable = bundle / "MacOS" / info["CFBundleExecutable"]
    record = {
        "schema": 1,
        "bundle": info["CFBundleIdentifier"],
        "bundle_version": info["CFBundleShortVersionString"],
        "host_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
        "shared_runner_sha256": hashlib.sha256(pathlib.Path(__file__).read_bytes()).hexdigest(),
        "fixture_sha256": workload_hash(),
        "runner_sha256": hashlib.sha256(runner.read_bytes()).hexdigest(),
        "macos": platform.mac_ver()[0],
        "arch": platform.machine(),
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "runs": [],
    }
    framework = bundle / "Frameworks/Chromium Embedded Framework.framework"
    if framework.is_dir():
        with (framework / "Chromium Embedded Framework").open("rb") as binary:
            record["framework_sha256"] = hashlib.file_digest(binary, "sha256").hexdigest()
        metadata = plistlib.loads((framework / "Resources/Info.plist").read_bytes())
        record["framework_version"] = metadata.get("CFBundleShortVersionString")
    return executable, record


def publish(record, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as output:
        json.dump(record, output, ensure_ascii=False, indent=2)
        output.write("\n")
    pathlib.Path(output.name).replace(path)
    print(f"Complete report saved to {path}")


DYNAMIC_CASES = [
    "Fetch binary POST echo",
    "FormData file upload (generated bytes)",
    "Fetch streaming response",
    "EventSource receives server event",
    "WebSocket text round trip",
    "cross-origin CORS allow and block",
]


def application_files(index):
    """Collect portable workloads using only static files in the www directory."""
    files = {
        "index.html": index.replace(b"./app.js", b"./plaoc-start.js"),
        "plaoc-start.js": (ROOT / "plaoc-start.js").read_bytes(),
        "plaoc-context.js": (ROOT / "plaoc-context.js").read_bytes() +
                            f"window.plaocProbe.skip = {json.dumps(DYNAMIC_CASES)};\n".encode(),
        "portable/range": b"0123456789",
        "portable/slow": b"abort this local read",
    }
    for path, source in [("portable/index.html", PAGE), ("legacy.html", LEGACY),
                         ("gpu.html", (ROOT / "webgpu-probe.html").read_bytes())]:
        files[path] = source.replace(b"<script", b'<script src="/plaoc-context.js"></script>\n<script', 1)
    for name, code in SCRIPTS.items():
        files["portable/" + name] = code.encode()
    for name in MEDIA:
        files["media/" + name] = (ROOT / "media" / name).read_bytes()
    source = ROOT / "html5test"
    for path in source.rglob("*"):
        if path.is_file() and path.name != ".DS_Store":
            files[path.relative_to(source).as_posix()] = path.read_bytes()
    return files


def validate_application(measurements, origin):
    paths = {"functional": "/portable/", "legacy": "/legacy.html", "gpu": "/gpu.html"}
    if set(measurements) != set(paths):
        raise ValueError("Missing application workload")
    for probe, expected in paths.items():
        entry = measurements[probe]
        if (entry["origin"] != origin or entry["path"] != expected or entry["topLevel"] is not True
                or entry["secure"] is not True or entry["visibility"] != "visible"):
            raise ValueError(f"Invalid {probe} page context")
        data = entry["report"]
        entry["summary"] = validate(probe, data, count=46)
        print(f"{probe}  {entry['summary']}", flush=True)
        if probe == "functional":
            skipped = data["skipped"]
            executed = {row[1] for row in data["results"]}
            if sorted(skipped) != sorted(DYNAMIC_CASES) or len(executed.union(skipped)) != 52:
                raise ValueError("Incomplete or overlapping static-site skips")
            for _, name, state, detail in data["results"]:
                if state != "PASS":
                    print(f"  {name}  {state}  {detail}", flush=True)
