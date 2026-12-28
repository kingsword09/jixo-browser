const open = (service, sharedMemory = true) => dweb.ipc.open({target:'photos.demo.dweb',service,sharedMemory})
async function denied(promise, code) {
  try { await promise } catch (e) {check((e.code === code || e.name === code), code + ' got ' + e.message); return}
  throw Error('expected ' + code)
}
const expectedRing = EXPECT_RING
if (!location.search) {
  const first = await open('media.read')
  check(first.sharedMemory === expectedRing, 'initial negotiation')
  const stream = await first.openStream('pieces', 524288)
  const chunk = await stream.getReader().read()
  check(chunk.value.length === 262144 && chunk.value[0] === 173, 'read before termination')
  await first.request('hold')
  throw Error('request survived renderer termination')
}
const child = document.createElement('iframe')
child.src = '/child.html'
await new Promise(resolve => {child.onload = resolve; document.body.append(child)})
check(!child.contentWindow.dweb?.ipc,'child frame')
await denied(open('private'), 'DENIED')
const plain = await open('media.read',false)
check(!plain.sharedMemory,'opt in')
const plainStream = await plain.openStream('source')
check(String(new Uint8Array(await new Response(plainStream).arrayBuffer())) === '1,2,3,4,5,6','fallback')
await plain.close()
const channel = await open('media.read')
check(channel.sharedMemory === expectedRing,'ring negotiation ' + channel.sharedMemory)
const frames = []
for (const type of ['audio','video']) channel.subscribe(type, data => frames.push([type,new Uint8Array(data)]))
check(await channel.request('frames')===40 && frames.length===40 && frames.every(([type,b],i)=>type===(i%2?'audio':'video') && b.length===(i%2?1920:61440) && b[0]===i && b.at(-1)===i),'frame order')
const ring = {slots:frames.length,bytes:frames.reduce((n,[,frame])=>n+frame.length,0)}
function received(chunk) {
  ring.slots++
  ring.bytes += chunk.length
}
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
const comparison = {}, sizes = SIZES
const reference = await open('media.read',false)
const timeStream = async (target,size) => {
  const started = performance.now()
  const stream = await target.openStream('pieces',size)
  let n = 0
  for await (const chunk of stream) {
    check(chunk[0] === 173 && chunk.at(-1) === 173,'comparison data')
    if (target === channel) received(chunk)
    n += chunk.length
  }
  check(n === size,'comparison length')
  return +(size * 1000 / (1048576 * Math.max(0.01,performance.now()-started))).toFixed(2)
}
for (const size of sizes) comparison[size] = [await timeStream(reference,size),await timeStream(channel,size)]
await reference.close()
for (const size of sizes) {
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
        received(chunk)
        total += chunk.length
      }
      check(total === size,'length')
    }
  })
  speeds[size] = +(size * 1000 / (1048576 * Math.max(0.01,ms))).toFixed(2)
}
const source = await channel.openStream('source',null,{start:1,end:5})
check(source.checksum === '7192385c3c0605de55bb9476ce1d90748190ecb32a8eed7f5207b30cf6a1fe89','sha256')
const slice = new Uint8Array(await new Response(source).arrayBuffer())
check(String(slice) === '2,3,4,5','source range')
received(slice)
await denied(channel.openStream('read',8,{start:5,end:9}), 'RANGE')
const range = await channel.openStream('read',1048580,{start:262143,end:262147})
const bytes = new Uint8Array(await new Response(range).arrayBuffer())
check(bytes.length === 4 && bytes.every(v=>v===173),'range')
received(bytes)
const reader = (await channel.openStream('read',1048580)).getReader()
const firstChunk = (await reader.read()).value
check(firstChunk.length === 262144, 'pull')
received(firstChunk)
await reader.cancel()
const other = await open('media.read')
await other.close()
await denied(other.request('echo',42),'CLOSED')
await denied(channel.request('reload'), 'CLOSED')
await denied(channel.request('echo',42), 'CLOSED')
document.title = 'ipc-done ' + JSON.stringify({sharedMemory:channel.sharedMemory,latencyMs:[49,94,98].map(i=>+samples[i].toFixed(3)),MiBps:speeds,streamMiBps:comparison,ring:expectedRing?ring:null})
