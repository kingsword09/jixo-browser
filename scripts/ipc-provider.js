let cancelled = 0
if (location.search) { document.title = 'service-reloaded'; return }
await dweb.ipc.serve('media.read', async (method, payload, {peer, signal, emit}) => {
  check(peer === 'editor.demo.dweb', 'identity')
  switch (method) {
    case 'hold': return new Promise(resolve => {
      signal.addEventListener('abort', () => { document.title = 'consumer-gone'; resolve() })
      document.title = 'service-waiting'
    })
    case 'frames': {
      for (let i=0;i<40;i++) await emit(i%2?'audio':'video',new Uint8Array(i%2?1920:61440).fill(i))
      return 40
    }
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
