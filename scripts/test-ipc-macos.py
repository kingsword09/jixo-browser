import argparse
import hashlib
import http.server
import json
import os
from pathlib import Path
import resource
import subprocess
import tempfile
import threading
import zipfile


PROVIDER = Path(__file__).with_name('ipc-provider.js').read_text()

CLIENT = Path(__file__).with_name('ipc-client.js').read_text()


def install(binary, root, module, grant, code):
    page = """<!doctype html><title>starting</title><body><script>
    function check(value, name) { if (!value) throw Error(name) }
    ;(async () => {""" + code + """})().catch(e=>document.title='ipc-error '+e.message+' '+e.stack)
    </script>"""
    archive = root / 'app.zip'
    with zipfile.ZipFile(archive, 'w') as output:
        output.writestr('usr/www/index.html', page)
        output.writestr('usr/www/child.html', '<title>child</title>')
    manifest = root / 'metadata.json'
    manifest.write_text(json.dumps({'id':module, 'name':module, 'version':'1.0',
        'bundle_url':'./app.zip', 'bundle_size':archive.stat().st_size,
        'bundle_hash':'sha256:' + hashlib.sha256(archive.read_bytes()).hexdigest(),
        'dweb_permissions':[grant]}))
    subprocess.run([binary, f"--data-dir={root / 'store'}", f'--install-manifest={manifest}'],check=True,timeout=15)
    manifest.unlink()
    archive.unlink()


class Ordinary(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type','text/html')
        self.end_headers()
        self.wfile.write(b"<script>document.title=window.dweb?.ipc?'ipc-error exposed':'ordinary-isolated'</script>")

    def log_message(self, *_):
        pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('app', nargs='?', type=Path, default=Path('dist/Jixo Browser.app'))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--fallback',action='store_true')
    mode.add_argument('--probe-timeout',action='store_true')
    parser.add_argument('--large', action='store_true')
    parser.add_argument('--blob-source', action='store_true')
    args = parser.parse_args()
    env = dict(os.environ, JIXO_STARTUP_TRACE='1')
    if args.fallback:
        env['JIXO_IPC_DISABLE_RING'] = '1'
    if args.probe_timeout:
        env['JIXO_IPC_TEST_DROP_PROBE_ACK'] = '1'
    binary = args.app.resolve() / 'Contents/MacOS/Jixo Browser'
    sizes = [1024, 65536, 1048576, 16777216] + ([268435456] if args.large else [])
    with tempfile.TemporaryDirectory(prefix='jixo-ipc-') as temp, http.server.ThreadingHTTPServer(('127.0.0.1',0),Ordinary) as server:
        root = Path(temp).resolve()
        install(binary,root,'photos.demo.dweb','ipc-accept:editor.demo.dweb:media.read:stream:shared-memory',PROVIDER)
        source = 'read' if args.blob_source else 'pieces'
        client = CLIENT.replace('EXPECT_RING',json.dumps(not (args.fallback or args.probe_timeout))).replace('SIZES',json.dumps(sizes)).replace('LARGE_SOURCE',json.dumps(source))
        install(binary,root,'editor.demo.dweb','ipc:photos.demo.dweb:media.read:stream:shared-memory',client)
        threading.Thread(target=server.serve_forever,daemon=True).start()
        profile = root / 'profile'
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        try:
            result = subprocess.run([binary,f'--data-dir={profile}',f"--ipc-test={root / 'store'}",
                f'--url=http://127.0.0.1:{server.server_port}/'],capture_output=True,text=True,timeout=70,
                env=env)
        finally:
            server.shutdown()
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        trace = [json.loads(line) for line in (profile/'startup-trace.jsonl').read_text().splitlines()]
        connections = [row['details'] for row in trace if row['event']=='ipc.connected']
        print(result.stdout.strip())
        assert result.returncode == 0 and 'ipc-done ' in result.stdout and 'CEF shutdown completed' in result.stdout, (connections,result.stderr[-2500:])
        assert len({row['browser'] for row in connections}) == 2 and all(row['binary'] and row['blob'] and not row['shared'] for row in connections)
        rings = [row['details'] for row in trace if row['event']=='ipc.ring.release']
        print('Ring releases',rings)
        terminated = [row['details']['browser'] for row in trace if row['event'] == 'renderer.terminated']
        assert len(terminated) == 1, terminated
        editor = terminated[0]
        assert sum(row['browser'] == editor for row in connections) == 2, connections
        assert any(row['event'] == 'ipc.storage' and row['details'] == {'revoked':editor,'bytes':0} for row in trace)
        metrics = json.loads(result.stdout.split('ipc-done ',1)[1].splitlines()[0])
        timeouts = [row['details']['consumed'] for row in trace if row['event']=='ipc.ring.timeout']
        assert timeouts == ([1,1,1] if args.probe_timeout else []), timeouts
        empty = {'active':0,'bytes':0,'slots':0}
        if args.fallback:
            assert not rings, rings
        elif args.probe_timeout:
            assert rings == [empty]*3, rings
        else:
            assert rings == [
                dict(empty, bytes=262144, slots=1),
                dict(empty, active=1),
                dict(empty, **metrics['ring']),
            ], rings
        records = [row['details']['bytes'] for row in trace if row['event'] == 'ipc.storage']
        assert records and max(records) == max(sizes) and records[-1] == 0, records
        print('Broker payload peak and final bytes', max(records), records[-1])
        print('IPC acceptance passed. CPU seconds',round(after.ru_utime+after.ru_stime-before.ru_utime-before.ru_stime,3),'child peak RSS bytes',after.ru_maxrss)


if __name__ == '__main__':
    main()
