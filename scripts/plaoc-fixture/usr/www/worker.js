self.onmessage = ({data: {port, data}}) => {
  new Uint8Array(data)[0]++;
  port.postMessage(data, [data]);
};
