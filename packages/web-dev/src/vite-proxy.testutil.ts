import { mkdtempSync, rmSync } from 'node:fs';
import { createServer as createHttp, request, type IncomingHttpHeaders, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer, createLogger, type ViteDevServer } from 'vite';
import { devProxy } from './vite-proxy';

// What the tests of the dev proxy share: a stand-in for the Meldframe server, a request with the headers a test chooses (Node
// lets a test set Host, which a browser cannot), a WebSocket upgrade, and a real Vite dev server that loads `devProxy`.

export interface Seen {
  method: string | undefined;
  url: string | undefined;
  headers: IncomingHttpHeaders;
}

const closeAll = (...servers: Server[]) => Promise.all(servers.map((s) => new Promise<void>((done) => s.close(() => done()))));

/** The stand-in upstream: answers 200 `upstream` (with the headers `reply` names) and records each request and upgrade it receives. */
export async function upstream(reply: Record<string, string> = {}) {
  const seen: Seen[] = [];
  const sockets = new Set<Duplex>();
  const server = createHttp((req, res) => {
    seen.push({ method: req.method, url: req.url, headers: req.headers });
    req.resume();
    res.setHeader('content-type', 'text/plain');
    for (const [name, value] of Object.entries(reply)) res.setHeader(name, value);
    res.end('upstream');
  });
  server.on('upgrade', (req, socket) => {
    seen.push({ method: req.method, url: req.url, headers: req.headers });
    sockets.add(socket);
    socket.on('close', () => sockets.delete(socket));
    socket.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n');
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const port = (server.address() as AddressInfo).port;
  const stop = async () => {
    for (const s of sockets) s.destroy();
    await closeAll(server);
  };
  return { seen, port, stop };
}

export interface Answer {
  status: number;
  headers: IncomingHttpHeaders;
  body: string;
}

/** One request to the dev server with the headers given (Node lets a test set Host, which a browser cannot). */
export function call(port: number, path: string, headers: Record<string, string> = {}, method = 'GET', body?: string): Promise<Answer> {
  return new Promise((resolve, reject) => {
    const req = request({ host: '127.0.0.1', port, path, method, headers, agent: false }, (res) => {
      let text = '';
      res.on('data', (c: Buffer) => (text += c.toString()));
      res.on('end', () => resolve({ status: res.statusCode ?? 0, headers: res.headers, body: text }));
    });
    req.on('error', reject);
    req.end(body);
  });
}

/** A WebSocket upgrade request: resolves with `upgraded` when the server answered 101, `refused` when it closed the socket. */
export function upgrade(port: number, path: string, headers: Record<string, string>): Promise<'upgraded' | 'refused'> {
  return new Promise((resolve) => {
    const req = request({
      host: '127.0.0.1',
      port,
      path,
      agent: false,
      headers: { connection: 'Upgrade', upgrade: 'websocket', 'sec-websocket-version': '13', 'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==', ...headers },
    });
    req.on('upgrade', (_res, socket) => {
      socket.destroy();
      resolve('upgraded');
    });
    req.on('response', (res) => {
      res.resume();
      resolve('refused');
    });
    req.on('error', () => resolve('refused'));
    req.end();
  });
}

export async function devServer(env: Record<string, string | undefined>, logs: string[]) {
  const root = mkdtempSync(join(tmpdir(), 'meldframe-web-dev-'));
  const dev = devProxy(env);
  const logger = createLogger('info');
  for (const level of ['info', 'warn', 'error'] as const) logger[level] = (msg: string) => void logs.push(msg);
  const server: ViteDevServer = await createServer({
    configFile: false,
    root,
    logLevel: 'info',
    customLogger: logger,
    cacheDir: join(root, '.cache'),
    plugins: [dev.plugin],
    optimizeDeps: { noDiscovery: true },
    // Vite's own host check (`allowedHosts`) is switched off so that these tests ask the guard and not Vite: with `vite --host`
    // and an allowed name Vite lets the request through, and the guard is then the only thing between it and the token.
    server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false, watch: null, allowedHosts: true, proxy: dev.proxy },
  });
  await server.listen();
  const port = (server.httpServer!.address() as AddressInfo).port;
  const stop = async () => {
    await server.close();
    rmSync(root, { recursive: true, force: true });
  };
  return { port, stop, dev };
}

