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


PROVIDER = """
let cancelled = 0
if (location.search) { document.title = 'service-reloaded'; return }
await dweb.ipc.serve('media.read', async (method, payload, {peer, signal, emit}) => {
  check(peer === 'editor.demo.dweb', 'identity')
  switch (method) {
    case 'echo': return payload
    case 'info': await emit('change', {id:7}); return {cancelled}
    case 'wait': return new Promise(resolve => signal.addEventListener('abort', () => {cancelled++; resolve('late')}))
    case 'source': return new ReadableStream({
      start(c) { c.enqueue(new Uint8Array([1, 2, 3])); c.enqueue(new Uint8Array([4, 5, 6])); c.close() }
    })
    case 'pieces': {
      let remaining = payload
      const piece = new Uint8Array(262144).fill(173)
      return new ReadableStream({pull(c) {
        const count = Math.min(remaining, piece.length)
        c.enqueue(piece.subarray(0, count))
        remaining -= count
        if (!remaining) c.close()
      }})
    }
    case 'read': return new Blob([new Uint8Array(payload).fill(173)], {type:'application/octet-stream'})
    case 'reload': location.replace('/?new'); return new Promise(() => {})
    default: throw Error('private error')
  }
})
document.title = 'service-ready'
"""

CLIENT = """
const open = service => dweb.ipc.open({target:'photos.demo.dweb',service})
async function denied(promise, code) {
  try { await promise } catch (e) {check((e.code === code || e.name === code), code + ' got ' + e.message); return}
  throw Error('expected ' + code)
}
const child = document.createElement('iframe')
child.src = '/child.html'
await new Promise(resolve => {child.onload = resolve; document.body.append(child)})
check(!child.contentWindow.dweb?.ipc,'child frame')
await denied(open('private'), 'DENIED')
const channel = await open('media.read')
let changed = 0
const sub = channel.subscribe('change', value => { changed += value.id })
await channel.request('info')
sub.unsubscribe()
check(changed === 7, 'event')
const controller = new AbortController()
const pending = channel.request('wait', null, {signal:controller.signal})
setTimeout(() => controller.abort(), 20)
await denied(pending, 'AbortError')
await denied(channel.request('wait', null, {timeout:50}), 'TIMEOUT')
check((await channel.request('info')).cancelled === 2 && changed === 7,'cancel')
await denied(channel.request('unknown'), 'FAILED')
await denied(channel.request('echo',new Uint8Array(65537)), 'QUOTA')
const measure = async fn => {const t = performance.now(); await fn(); return performance.now() - t}
const samples = []
for (let i=0; i<100; i++) samples.push(await measure(async () => check(await channel.request('echo',i) === i,'echo')))
samples.sort((a,b)=>a-b)
const speeds = {}
for (const size of SIZES) {
  const ms = await measure(async () => {
    if (size <= 65536) {
      const value = await channel.request('echo',new Uint8Array(size).fill(173))
      check(value instanceof ArrayBuffer && value.byteLength === size && new Uint8Array(value)[size-1] === 173,'binary')
    } else {
      const stream = await channel.openStream(size === 268435456 ? LARGE_SOURCE : 'read',size)
      check(stream.size === size && stream.contentType === 'application/octet-stream' && stream.checksum.length === 64,'descriptor')
      let total = 0
      for await (const chunk of stream) {
        check(chunk.length <= 262144 && chunk[0] === 173 && chunk.at(-1) === 173,'stream')
        total += chunk.length
      }
      check(total === size,'length')
    }
  })
  speeds[size] = +(size * 1000 / (1048576 * Math.max(0.01,ms))).toFixed(2)
}
const source = await channel.openStream('source',null,{start:1,end:5})
check(source.checksum === '7192385c3c0605de55bb9476ce1d90748190ecb32a8eed7f5207b30cf6a1fe89','sha256')
check(String(new Uint8Array(await new Response(source).arrayBuffer())) === '2,3,4,5','source range')
await denied(channel.openStream('read',8,{start:5,end:9}), 'RANGE')
const range = await channel.openStream('read',1048580,{start:262143,end:262147})
const bytes = new Uint8Array(await new Response(range).arrayBuffer())
check(bytes.length === 4 && bytes.every(v=>v===173),'range')
const reader = (await channel.openStream('read',1048580)).getReader()
check((await reader.read()).value.length === 262144, 'pull')
await reader.cancel()
const other = await open('media.read')
await other.close()
await denied(other.request('echo',42),'CLOSED')
await denied(channel.request('reload'), 'CLOSED')
await denied(channel.request('echo',42), 'CLOSED')
document.title = 'ipc-done ' + JSON.stringify({latencyMs:[49,94,98].map(i=>+samples[i].toFixed(3)),MiBps:speeds})
"""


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
    parser.add_argument('--large', action='store_true')
    parser.add_argument('--blob-source', action='store_true')
    args = parser.parse_args()
    binary = args.app.resolve() / 'Contents/MacOS/Jixo Browser'
    sizes = [1024, 65536, 1048576, 16777216] + ([268435456] if args.large else [])
    with tempfile.TemporaryDirectory(prefix='jixo-ipc-') as temp, http.server.ThreadingHTTPServer(('127.0.0.1',0),Ordinary) as server:
        root = Path(temp).resolve()
        install(binary,root,'photos.demo.dweb','ipc-accept:editor.demo.dweb:media.read:stream',PROVIDER)
        source = 'read' if args.blob_source else 'pieces'
        client = CLIENT.replace('SIZES',json.dumps(sizes)).replace('LARGE_SOURCE',json.dumps(source))
        install(binary,root,'editor.demo.dweb','ipc:photos.demo.dweb:media.read:stream',client)
        threading.Thread(target=server.serve_forever,daemon=True).start()
        profile = root / 'profile'
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        try:
            result = subprocess.run([binary,f'--data-dir={profile}',f"--ipc-test={root / 'store'}",
                f'--url=http://127.0.0.1:{server.server_port}/'],capture_output=True,text=True,timeout=70,
                env=dict(os.environ,JIXO_STARTUP_TRACE='1'))
        finally:
            server.shutdown()
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        trace = [json.loads(line) for line in (profile/'startup-trace.jsonl').read_text().splitlines()]
        connections = [row['details'] for row in trace if row['event']=='ipc.connected']
        print(result.stdout.strip())
        assert result.returncode == 0 and 'ipc-done ' in result.stdout and 'CEF shutdown completed' in result.stdout, (connections,result.stderr[-2500:])
        assert len({row['browser'] for row in connections}) == 2 and all(row['binary'] and row['blob'] and not row['shared'] for row in connections)
        records = [row['details']['bytes'] for row in trace if row['event'] == 'ipc.storage']
        assert records and max(records) == max(sizes) and records[-1] == 0, records
        print('Broker payload peak and final bytes', max(records), records[-1])
        print('IPC acceptance passed. CPU seconds',round(after.ru_utime+after.ru_stime-before.ru_utime-before.ru_stime,3),'child peak RSS bytes',after.ru_maxrss)


if __name__ == '__main__':
    main()
