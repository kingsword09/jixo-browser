(post => {
  'use strict'
  const pending = new Map(), channels = new Map(), services = new Map(), running = new Map()
  const empty = new ArrayBuffer(0), piece = 256 * 1024
  const encoder = new TextEncoder(), decoder = new TextDecoder('utf-8', {fatal:true})
  const error = code => Object.assign(new Error(code), {code})
  const ignore = () => {}
  let sequence = 0, connect
  const ready = new Promise(resolve => { connect = resolve })
  const connectTimer = setTimeout(() => connect(false), 5000)

  function encode(value) {
    const binary = value instanceof ArrayBuffer || ArrayBuffer.isView(value)
    if (binary && value.byteLength > 65536) throw error('QUOTA')
    const data = binary ? (value instanceof ArrayBuffer ? value : new Uint8Array(value.buffer, value.byteOffset, value.byteLength).slice().buffer)
      : encoder.encode(JSON.stringify(value ?? null)).buffer
    if (data.byteLength > 65536) throw error('QUOTA')
    return {binary, data}
  }
  function decode(header, bytes) {
    return header.binary ? bytes : JSON.parse(decoder.decode(bytes))
  }
  function finish(id, problem, result) {
    const p = pending.get(id)
    if (!p) return
    pending.delete(id)
    clearTimeout(p.timer)
    p.signal?.removeEventListener('abort', p.abort)
    if (problem) p.reject(problem)
    else p.resolve(result)
  }
  async function call(command, data = empty, signal) {
    if (!await ready) throw error('CLOSED')
    const header = JSON.stringify(command)
    signal?.throwIfAborted()
    if (header.length > 2048) throw error('INVALID')
    if (pending.size >= 128) throw error('QUOTA')
    const id = ++sequence
    return new Promise((resolve, reject) => {
      const cancel = reason => {
        finish(id, reason)
        if (command.op === 'request') call({op:'cancel', channel:command.channel, request:id}).catch(ignore)
      }
      const abort = () => cancel(signal.reason || error('CANCELLED'))
      const timer = setTimeout(() => cancel(error('TIMEOUT')), (command.timeout || 5000) + 1000)
      pending.set(id, {channel:command.channel, op:command.op, resolve, reject, signal, abort, timer})
      signal?.addEventListener('abort', abort, {once:true})
      try {
        if (!post(id, header, data)) finish(id, error('CLOSED'))
      } catch (e) { finish(id, e) }
    })
  }
  async function upload(key, value, signal) {
    let length = 0
    const limit = 256 * 1024 * 1024
    const push = async data => {
      if (data.byteLength > limit - length) throw error('QUOTA')
      for (let offset = 0; offset < data.byteLength; offset += piece) {
        signal.throwIfAborted()
        const chunk = data.subarray(offset, offset + piece)
        const buffer = chunk.byteLength === chunk.buffer.byteLength ? chunk.buffer : chunk.slice().buffer
        await call({op:'push', ...key}, buffer, signal)
        length += chunk.byteLength
      }
    }
    if (value instanceof ReadableStream) {
      signal.throwIfAborted()
      const reader = value.getReader()
      const stop = () => reader.cancel().catch(ignore)
      signal.addEventListener('abort', stop, {once:true})
      try {
        while (true) {
          const result = await reader.read()
          if (result.done) break
          if (!(result.value instanceof Uint8Array)) throw error('INVALID')
          await push(result.value)
        }
      } catch (e) {
        stop()
        throw e
      } finally {
        signal.removeEventListener('abort', stop)
        reader.releaseLock()
      }
    } else if (value instanceof Blob) {
      if (value.size > limit) throw error('QUOTA')
      for (let offset = 0; offset < value.size; offset += piece) {
        signal.throwIfAborted()
        await push(new Uint8Array(await value.slice(offset, offset + piece).arrayBuffer()))
      }
    } else if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) {
      await push(value instanceof ArrayBuffer ? new Uint8Array(value) : new Uint8Array(value.buffer, value.byteOffset, value.byteLength))
    } else throw error('INVALID')
    const mime = (value instanceof Blob && value.type) || 'application/octet-stream'
    await call({op:'commit', ...key, mime, length}, empty, signal)
  }
  async function handle(h, data) {
    const {channel, request} = h, key = {channel, request}, id = channel + ':' + request
    const controller = new AbortController(), signal = controller.signal
    running.set(id, controller)
    const emit = async (name, value) => {
      const {binary, data} = encode(value)
      await call({op:'emit', channel, name, binary}, data, signal)
    }
    try {
      const handler = services.get(h.service)
      const value = await handler(h.method, decode(h, data), {peer:h.peer, stream:h.stream, signal, emit})
      signal.throwIfAborted()
      if (h.stream) await upload(key, value, signal)
      else {
        const reply = encode(value)
        await call({op:'reply', ...key, binary:reply.binary, failed:false}, reply.data)
      }
    } catch {
      if (!signal.aborted) await call({op:'reply', ...key, binary:false, failed:true}).catch(ignore)
    } finally {
      running.delete(id)
    }
  }
  function receive(header, data) {
    if (header === 'ready') { clearTimeout(connectTimer); connect(true); return }
    const h = JSON.parse(header), bytes = data || empty
    const state = channels.get(h.channel)
    switch (h.kind) {
      case 'closed':
        channels.delete(h.channel)
        state?.listeners.clear()
        for (const [id,p] of pending) if (p.channel === h.channel && p.op !== 'close') finish(id, error('CLOSED'))
        for (const [key,control] of running) if (key.startsWith(h.channel + ':')) {
          running.delete(key)
          control.abort()
        }
        break
      case 'cancel': {
        const key = h.channel + ':' + h.request
        running.get(key)?.abort()
        running.delete(key)
        break
      }
      case 'request': handle(h, bytes); break
      case 'event':
        try {
          const value = decode(h, bytes)
          for (const listener of state?.listeners.get(h.name) || []) queueMicrotask(() => listener(value))
        } finally { call({op:'ack', channel:h.channel, event:h.event}).catch(ignore) }
        break
      case 'blob':
        if (!pending.has(h.id)) call({op:'release',channel:h.channel,blob:h.blob}).catch(ignore)
        else finish(h.id, null, h)
        break
      case 'bytes': finish(h.id, null, bytes); break
      case 'reply':
        try { finish(h.id, null, decode(h, bytes)) }
        catch { finish(h.id, error('INVALID')) }
        break
      case 'error': finish(h.id, error(h.code)); break
      case 'ok': finish(h.id, null, h); break
    }
  }
  function readStream(ref, {start = 0, end = ref.length, signal}) {
    const {channel, blob} = ref
    let offset = start, released = false, controller
    const release = async () => {
      if (released) return
      released = true
      signal?.removeEventListener('abort', abort)
      await call({op:'release',channel,blob}).catch(ignore)
    }
    const abort = () => { controller.error(signal.reason); release() }
    if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start < 0 || end < start || end > ref.length) {
      release()
      throw error('RANGE')
    }
    const stream = new ReadableStream({
      start(c) {
        controller = c
        if (signal?.aborted) abort()
        else signal?.addEventListener('abort', abort, {once:true})
      },
      async pull(c) {
        try {
          if (offset < end) {
            const length = Math.min(piece, end - offset)
            const data = await call({op:'read', channel, blob, offset, length}, empty, signal)
            if (released) return
            if (data.byteLength !== length) throw error('INVALID')
            c.enqueue(new Uint8Array(data))
            offset += length
          }
          if (offset === end) { await release(); c.close() }
        } catch (e) { await release(); c.error(e) }
      },
      cancel: release
    }, {highWaterMark:0})
    Object.defineProperties(stream, {checksum:{value:ref.checksum}, contentType:{value:ref.mime}, size:{value:ref.length}})
    return stream
  }
  async function open({target, service, sharedMemory = false}) {
    const {channel, sharedMemory: active = false} = await call({op:'open',target,service,sharedMemory})
    const listeners = new Map()
    channels.set(channel, {listeners})
    async function invoke(method, value, stream, {signal, timeout = 30000} = {}) {
      if (!channels.has(channel)) throw error('CLOSED')
      const {binary, data} = encode(value)
      return call({op:'request',channel,method,binary,stream,timeout},data,signal)
    }
    return Object.freeze({
      sharedMemory: active,
      request(method, value, options) {return invoke(method, value, false, options)},
      async openStream(method, value, options = {}) {
        return readStream(await invoke(method, value, true, options), options)
      },
      subscribe(name, callback) {
        if (!channels.has(channel)) throw error('CLOSED')
        if (typeof callback !== 'function') throw error('INVALID')
        if (!listeners.has(name)) listeners.set(name,new Set())
        const group = listeners.get(name)
        group.add(callback)
        return Object.freeze({unsubscribe() { group.delete(callback) }})
      },
      async close() {
        if (!channels.delete(channel)) return
        listeners.clear()
        await call({op:'close',channel}).catch(e => { if (e.code !== 'CLOSED') throw e })
      }
    })
  }
  async function serve(service, handler) {
    if (services.has(service) || typeof handler !== 'function') throw error('INVALID')
    services.set(service,handler)
    try { await call({op:'serve',service}) }
    catch (e) { services.delete(service); throw e }
    return Object.freeze({async close() {
      if (services.get(service) !== handler) return
      services.delete(service)
      await call({op:'stop',service})
    }})
  }
  const dweb = globalThis.dweb ??= {}
  Object.defineProperty(dweb, 'ipc', {value:Object.freeze({open, serve})})
  return receive
})
