// Regression coverage for the reviewed `websocket-driver` override.
//
// `@docusaurus/core` -> `webpack-dev-server` -> `sockjs` -> `faye-websocket`
// -> `websocket-driver` is the only consumer chain of the overridden package.
// This test performs a real WebSocket handshake and echo through that exact
// adapter (`faye-websocket`, which sockjs uses) so an API-incompatible override
// fails here instead of silently breaking the development server.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import {createRequire} from 'node:module';

const require = createRequire(import.meta.url);

test('overridden websocket-driver completes a real handshake and message', async () => {
  assert.equal(require('websocket-driver/package.json').version, '0.8.3');
  const WebSocket = require('faye-websocket');

  const sockets = [];
  const server = http.createServer();
  server.on('upgrade', (request, socket, body) => {
    if (!WebSocket.isWebSocket(request)) {
      socket.destroy();
      return;
    }
    const ws = new WebSocket(request, socket, body);
    sockets.push(ws);
    ws.on('message', event => ws.send(event.data));
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const {port} = server.address();

  try {
    const reply = await new Promise((resolve, reject) => {
      const client = new WebSocket.Client(`ws://127.0.0.1:${port}/`);
      const timer = setTimeout(() => reject(new Error('WebSocket echo timed out')), 5000);
      client.on('open', () => client.send('melodee-override-check'));
      client.on('message', event => {
        clearTimeout(timer);
        client.close();
        resolve(event.data);
      });
      client.on('error', error => {
        clearTimeout(timer);
        reject(error);
      });
    });
    assert.equal(reply, 'melodee-override-check');
  } finally {
    for (const ws of sockets) ws.close();
    server.closeAllConnections?.();
    await new Promise(resolve => server.close(resolve));
  }
});
