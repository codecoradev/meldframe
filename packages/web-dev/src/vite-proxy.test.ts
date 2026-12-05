import { mkdtempSync, rmSync } from 'node:fs';
import { createServer as createHttp, request, type IncomingHttpHeaders, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer, createLogger, type ViteDevServer } from 'vite';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { devProxy } from './vite-proxy';

// The real thing, with nothing faked: a Vite dev server that loads `devProxy`, in front of a stand-in for the Meldframe
// server. The guard's own rules are in proxy-guard.*.test.ts; this file asks that the plugin and the proxy table apply them
// to the requests that Vite forwards (REST, the capture upload and the WebSocket upgrade) and that the token reaches the
// upstream and nothing else.

const TOKEN = 'tok_dev_0123456789abcdef_NEVER_SHOWN';

interface Seen {
  method: string | undefined;
  url: string | undefined;
  headers: IncomingHttpHeaders;
}

const closeAll = (...servers: Server[]) => Promise.all(servers.map((s) => new Promise<void>((done) => s.close(() => done()))));

/** The stand-in upstream: answers 200 `upstream` and records each request and upgrade it receives. */
async function upstream() {
  const seen: Seen[] = [];
  const sockets = new Set<Duplex>();
  const server = createHttp((req, res) => {
    seen.push({ method: req.method, url: req.url, headers: req.headers });
    req.resume();
    res.setHeader('content-type', 'text/plain');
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

interface Answer {
  status: number;
  headers: IncomingHttpHeaders;
  body: string;
}

/** One request to the dev server with the headers given (Node lets a test set Host, which a browser cannot). */
function call(port: number, path: string, headers: Record<string, string> = {}, method = 'GET', body?: string): Promise<Answer> {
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
function upgrade(port: number, path: string, headers: Record<string, string>): Promise<'upgraded' | 'refused'> {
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

async function devServer(env: Record<string, string | undefined>, logs: string[]) {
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

describe('devProxy, in a real Vite dev server in front of a stand-in upstream', () => {
  const logs: string[] = [];
  let up: Awaited<ReturnType<typeof upstream>>;
  let dev: Awaited<ReturnType<typeof devServer>>;
  let page: Record<string, string>;
  const json = { 'content-type': 'application/json' };

  beforeAll(async () => {
    up = await upstream();
    dev = await devServer({ MELDFRAME_SERVER: `http://127.0.0.1:${up.port}`, MELDFRAME_WEB_TOKEN: TOKEN }, logs);
    page = { host: `127.0.0.1:${dev.port}`, origin: `http://127.0.0.1:${dev.port}` };
  });
  afterAll(async () => {
    await dev.stop();
    await up.stop();
  });

  it('resolves the target and the token it was given, with no error', () => {
    expect(dev.dev.resolved.target).toBe(`http://127.0.0.1:${up.port}`);
    expect(dev.dev.resolved.error).toBeUndefined();
  });

  it('forwards a read of the dev page to the upstream with the dev token added', async () => {
    const before = up.seen.length;
    const a = await call(dev.port, '/v1/health', { host: page.host! });
    expect(a.status).toBe(200);
    expect(a.body).toBe('upstream');
    expect(up.seen).toHaveLength(before + 1);
    expect(up.seen.at(-1)).toMatchObject({ method: 'GET', url: '/v1/health' });
    expect(up.seen.at(-1)?.headers.authorization).toBe(`Bearer ${TOKEN}`);
  });

  it('replaces an Authorization header that the browser sent, and keeps its own Host out of the way of the upstream', async () => {
    await call(dev.port, '/v1/files/f', { ...page, authorization: 'Bearer from-the-browser' });
    const seen = up.seen.at(-1)!;
    expect(seen.headers.authorization).toBe(`Bearer ${TOKEN}`);
    expect(JSON.stringify(seen.headers)).not.toContain('from-the-browser');
  });

  it('forwards a JSON write, and the PNG capture upload outside /v1', async () => {
    const w = await call(dev.port, '/v1/files/f/tools/example_edit', { ...page, ...json }, 'POST', '{}');
    expect(w.status).toBe(200);
    expect(up.seen.at(-1)).toMatchObject({ method: 'POST', url: '/v1/files/f/tools/example_edit' });
    const c = await call(dev.port, '/captures/req_1', { ...page, 'content-type': 'image/png' }, 'POST', 'png');
    expect(c.status).toBe(200);
    expect(up.seen.at(-1)).toMatchObject({ method: 'POST', url: '/captures/req_1' });
    expect(up.seen.at(-1)?.headers.authorization).toBe(`Bearer ${TOKEN}`);
  });

  it('refuses a foreign Host with 403 and sends nothing upstream', async () => {
    const before = up.seen.length;
    for (const host of ['evil.example', `evil.example:${dev.port}`, `127.0.0.1.nip.io:${dev.port}`, '127.0.0.1:1']) {
      const a = await call(dev.port, '/v1/health', { host });
      expect(a.status, host).toBe(403);
      expect(a.body).toBe('the dev proxy answers only to its own loopback address');
    }
    expect(up.seen).toHaveLength(before);
  });

  it('refuses a foreign Origin, a cross-site fetch and a write that is not JSON, with nothing sent upstream', async () => {
    const before = up.seen.length;
    expect((await call(dev.port, '/v1/health', { host: page.host!, origin: 'https://evil.example' })).status).toBe(403);
    expect((await call(dev.port, '/v1/health', { ...page, 'sec-fetch-site': 'cross-site' })).status).toBe(403);
    expect((await call(dev.port, '/v1/files/f', { ...page, 'content-type': 'text/plain' }, 'POST', 'x')).status).toBe(415);
    expect((await call(dev.port, '/v1/files/f', { ...page, 'content-type': 'application/x-www-form-urlencoded' }, 'POST', 'a=b')).status).toBe(415);
    expect((await call(dev.port, '/captures/r', { ...page, 'content-type': 'image/png' }, 'PUT', 'x')).status).toBe(200);
    expect((await call(dev.port, '/v1/files/f', { ...page, 'content-type': 'image/png' }, 'POST', 'x')).status).toBe(415);
    expect(up.seen.length).toBe(before + 1);
  });

  it('refuses a look-alike prefix of the proxy as proxied too (the guard tests the same prefix as Vite)', async () => {
    const before = up.seen.length;
    expect((await call(dev.port, '/v1x', { host: 'evil.example' })).status).toBe(403);
    expect((await call(dev.port, '/captures', { host: 'evil.example' })).status).toBe(403);
    expect(up.seen).toHaveLength(before);
  });

  it('leaves what is not proxied to Vite, whatever the Host (the guard guards the token, not the page)', async () => {
    const before = up.seen.length;
    const a = await call(dev.port, '/not-proxied', { host: 'evil.example' });
    expect(a.status).not.toBe(403);
    expect(up.seen).toHaveLength(before);
  });

  it('upgrades a WebSocket of the dev page with the token added, and refuses the rest before the upstream sees them', async () => {
    const before = up.seen.length;
    expect(await upgrade(dev.port, '/v1/live/f', page)).toBe('upgraded');
    expect(up.seen).toHaveLength(before + 1);
    expect(up.seen.at(-1)?.headers.authorization).toBe(`Bearer ${TOKEN}`);
    const sent = up.seen.length;
    expect(await upgrade(dev.port, '/v1/live/f', { host: page.host! })).toBe('refused');
    expect(await upgrade(dev.port, '/v1/live/f', { host: page.host!, origin: 'https://evil.example' })).toBe('refused');
    expect(await upgrade(dev.port, '/v1/live/f', { host: `evil.example:${dev.port}`, origin: `http://evil.example:${dev.port}` })).toBe('refused');
    expect(await upgrade(dev.port, '/v1/live/f', { ...page, 'sec-fetch-site': 'cross-site' })).toBe('refused');
    expect(await upgrade(dev.port, '/captures/x', { host: page.host! })).toBe('refused');
    expect(up.seen).toHaveLength(sent);
  });

  it('replaces the Authorization header of a WebSocket too', async () => {
    expect(await upgrade(dev.port, '/v1/live/f', { ...page, authorization: 'Bearer from-the-browser' })).toBe('upgraded');
    const seen = up.seen.at(-1)!;
    expect(seen.headers.authorization).toBe(`Bearer ${TOKEN}`);
    expect(JSON.stringify(seen.headers)).not.toContain('from-the-browser');
  });

  it('never puts the token in an answer to the browser or in the dev server log', async () => {
    const answers = [
      await call(dev.port, '/v1/health', { host: page.host! }),
      await call(dev.port, '/v1/health', { host: 'evil.example' }),
      await call(dev.port, '/v1/files/f', { ...page, 'content-type': 'text/plain' }, 'POST', 'x'),
      await call(dev.port, '/v1/health', { host: page.host!, origin: 'https://evil.example' }),
    ];
    for (const a of answers) expect(JSON.stringify(a)).not.toContain(TOKEN);
    expect(logs.join('\n')).not.toContain(TOKEN);
  });
});

describe('devProxy with no token and a remote target', () => {
  it('has the proxy remove the browser Authorization header when no token is set', async () => {
    const up = await upstream();
    const logs: string[] = [];
    const dev = await devServer({ MELDFRAME_SERVER: `http://127.0.0.1:${up.port}` }, logs);
    try {
      const host = `127.0.0.1:${dev.port}`;
      const a = await call(dev.port, '/v1/health', { host, authorization: 'Bearer from-the-browser' });
      expect(a.status).toBe(200);
      expect(up.seen.at(-1)?.headers.authorization).toBeUndefined();
    } finally {
      await dev.stop();
      await up.stop();
    }
  });

  it('resolves a remote target to an error without the opt-in, and to a Host-rewriting route with it', () => {
    expect(devProxy({ MELDFRAME_SERVER: 'https://dev.example.test', MELDFRAME_WEB_TOKEN: TOKEN }).resolved.error).toContain('MELDFRAME_WEB_ALLOW_REMOTE');
    const allowed = devProxy({ MELDFRAME_SERVER: 'https://dev.example.test', MELDFRAME_WEB_TOKEN: TOKEN, MELDFRAME_WEB_ALLOW_REMOTE: '1' });
    expect(allowed.resolved.error).toBeUndefined();
    expect(allowed.proxy['/v1'].changeOrigin).toBe(true);
    expect(allowed.proxy['/v1'].target).toBe('https://dev.example.test');
    expect(`${allowed.resolved.warning} ${allowed.resolved.error}`).not.toContain(TOKEN);
  });

  it('proxies /v1 and the capture upload with one route, and nothing else', () => {
    const { proxy } = devProxy({});
    expect(Object.keys(proxy)).toEqual(['/v1', '^/captures(/|$)']);
    expect(proxy['^/captures(/|$)']).toBe(proxy['/v1']);
    expect(proxy['/v1']).toMatchObject({ target: 'http://127.0.0.1:8080', ws: true, changeOrigin: false });
  });
});
