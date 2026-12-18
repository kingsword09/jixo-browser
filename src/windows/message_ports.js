// Retained by the host as an opaque per-document object. No window property.
(() => {
  const ports = new Map();
  let next = 1;
  function keep(port) {
    const id = next++;
    ports.set(id, { port, queue: [], waiting: null });
    return id;
  }
  function find(id) {
    const entry = ports.get(id);
    if (!entry) throw new Error("Closed or transferred message port");
    return entry;
  }
  function encode(event) {
    const data = event.data;
    const result = {};
    if (typeof data === "string") {
      result.text = data;
    } else {
      const bytes = ArrayBuffer.isView(data)
        ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
        : data instanceof ArrayBuffer ? new Uint8Array(data) : null;
      if (!bytes) throw new TypeError("Unsupported message payload");
      let raw = "";
      for (let i = 0; i < bytes.length; i += 8192) {
        raw += String.fromCharCode(...bytes.subarray(i, i + 8192));
      }
      result.bytes = btoa(raw);
    }
    result.ports = Array.from(event.ports, keep);
    return result;
  }
  async function read(entry) {
    if (entry.waiting) throw new Error("A read is already pending");
    if (entry.queue.length) return encode(entry.queue.shift());
    // Only start a port when the host first reads it. A fresh port can be
    // transferred with its browser-owned queue intact.
    const event = await new Promise((resolve, reject) => {
      function finish(value, error) {
        clearTimeout(timer);
        entry.waiting = null;
        if (error) reject(error);
        else resolve(value);
      }
      const timer = setTimeout(() => finish(null, new Error("Read timed out")), 8000);
      entry.waiting = finish;
      entry.port.onmessage = event => {
        if (entry.waiting) entry.waiting(event);
        else entry.queue.push(event);
      };
    });
    return encode(event);
  }
  function close(entry) {
    entry.port.onmessage = null;
    entry.port.close();
    if (entry.waiting) entry.waiting(null, new Error("Port closed"));
    entry.queue.length = 0;
  }
  return {
    dispose() {
      for (const entry of ports.values()) close(entry);
      ports.clear();
    },
    async run(command) {
      if (command.op === "create") {
        const channel = new MessageChannel();
        return [keep(channel.port1), keep(channel.port2)];
      }
      if (command.op === "read") return read(find(command.id));
      if (command.op === "close") {
        const entry = find(command.id);
        ports.delete(command.id);
        close(entry);
        return true;
      }
      const moved = command.transfer.map(id => {
        const entry = find(id);
        if (entry.waiting || entry.queue.length) throw new Error("Port has pending messages");
        return entry.port;
      });
      const data = command.payload.text !== undefined ? command.payload.text
        : Uint8Array.from(atob(command.payload.bytes), c => c.charCodeAt(0));
      if (command.id === null) {
        if (location.origin === "null") throw new Error("Opaque origin");
        window.postMessage(data, location.origin, moved);
      } else {
        find(command.id).port.postMessage(data, moved);
      }
      for (const id of command.transfer) ports.delete(id);
      return true;
    }
  };
})()
