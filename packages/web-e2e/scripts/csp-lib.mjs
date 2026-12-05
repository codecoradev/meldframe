// What the CSP browser check (`csp-e2e.mjs`) shares and what has a test: starting the three processes it needs (the real
// server, the crate's static server and a small front proxy that makes them one origin), and the pure parts, the reading of a
// policy and the sorting of what the browser reported. The pure parts are tested in `csp-lib.test.mjs` (`npm test`).
import { spawn } from 'node:child_process';
import { deflateSync } from 'node:zlib';
import { randomBytes } from 'node:crypto';
import { once } from 'node:events';
import http from 'node:http';
import net from 'node:net';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const repoRoot = fileURLToPath(new URL('../../..', import.meta.url));

/** A policy as a map from a directive to its sources: `"default-src 'self'; img-src 'self' blob:"` is `{ 'default-src': ["'self'"], ... }`. */
export function parsePolicy(text) {
  const out = {};
  for (const part of text.split(';')) {
    const words = part.trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) continue;
    const [name, ...sources] = words;
    if (!(name.toLowerCase() in out)) out[name.toLowerCase()] = sources;
  }
  return out;
}

/** The sources that apply to `directive`: its own list, else `default-src`'s (the fetch directives fall back to it). */
export function effectiveSources(policy, directive) {
  return policy[directive] ?? policy['default-src'] ?? null;
}

/** Sources that weaken a policy: a wildcard, a scheme-only source other than the ones named, `unsafe-eval`. */
export function weakSources(policy) {
  const weak = [];
  for (const [directive, sources] of Object.entries(policy)) {
    for (const s of sources) {
      if (s === '*' || s === "'unsafe-eval'" || s === 'http:' || s === 'https:' || s === 'ws:' || s === 'wss:') weak.push(`${directive} ${s}`);
    }
  }
  return weak;
}

/** True for a console message that Chromium writes for a blocked load or a blocked inline: "Refused to ..." and "Content Security Policy". */
export function isCspMessage(text) {
  return /Refused to|Content Security Policy|violates the following/i.test(text);
}

/** One violation as the page's `securitypolicyviolation` event describes it, reduced to what a person reads and a test compares. */
export function describeViolation(v) {
  const blocked = v.blockedURI === '' ? 'inline' : v.blockedURI.length > 80 ? `${v.blockedURI.slice(0, 77)}...` : v.blockedURI;
  return `${v.effectiveDirective} blocked ${blocked} (${v.disposition}) at ${v.sourceFile || 'the page'}:${v.lineNumber}`;
}

/** The headers a response from the front proxy must keep from the static server: the policy ones, unchanged. */
export const POLICY_HEADERS = ['content-security-policy', 'x-content-type-options', 'referrer-policy', 'strict-transport-security'];

/** Headers the proxy must not copy from a client to the server: it sets its own host and the credential. */
export function upstreamHeaders(headers, token, host) {
  const out = { ...headers, host };
  delete out.authorization;
  delete out.cookie;
  if (token) out.authorization = `Bearer ${token}`;
  return out;
}

/** A PNG of one colour, made here: the check uploads it and then looks for that colour where the page drew the image. */
export function png(w, h, [r, g, b]) {
  const table = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf) => { let c = 0xffffffff; for (const x of buf) c = table[(c ^ x) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    const sum = Buffer.alloc(4); sum.writeUInt32BE(crc(body));
    return Buffer.concat([len, body, sum]);
  };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const o = y * (w * 3 + 1) + 1 + x * 3; raw[o] = r; raw[o + 1] = g; raw[o + 2] = b; }
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', head), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

/**
 * Starts reporting for a page: what the browser says about the policy (the `securitypolicyviolation` events of every document, the
 * console's own lines about it, a request that failed as blocked by it, a worker that started) and every response, with its headers.
 * Call before the first `goto`; `collect()` returns what was seen since.
 */
export async function watch(page) {
  const log = { consoleCsp: [], pageErrors: [], blocked: [], workers: [], responses: [] };
  await page.addInitScript(() => {
    window.__csp = [];
    document.addEventListener('securitypolicyviolation', (e) =>
      window.__csp.push({ effectiveDirective: e.effectiveDirective, blockedURI: e.blockedURI, disposition: e.disposition, sourceFile: e.sourceFile, lineNumber: e.lineNumber }));
  });
  page.on('console', (m) => { if (isCspMessage(m.text())) log.consoleCsp.push(m.text().slice(0, 300)); });
  page.on('pageerror', (e) => log.pageErrors.push(e.message));
  page.on('requestfailed', (r) => { if (/BLOCKED_BY_CSP/i.test(r.failure()?.errorText ?? '')) log.blocked.push(r.url()); });
  page.on('worker', (w) => log.workers.push(w.url()));
  page.on('response', (r) => log.responses.push({ url: new URL(r.url()), status: r.status(), headers: r.headers() }));
  return { log, collect: async () => ({ ...log, violations: await page.evaluate(() => window.__csp ?? []).catch(() => []) }) };
}

/** The responses that came from the static server (not the API, not a data or blob URL) and lack one of the policy headers. */
export function missingHeaders(responses, { https = false } = {}) {
  const out = [];
  for (const r of responses) {
    if (r.url.protocol !== 'http:' && r.url.protocol !== 'https:') continue;
    if (r.url.pathname.startsWith('/v1') || r.url.pathname.startsWith('/captures')) continue;
    const need = https ? POLICY_HEADERS : POLICY_HEADERS.filter((h) => h !== 'strict-transport-security');
    for (const h of need) if (!r.headers[h]) out.push(`${r.status} ${r.url.pathname} lacks ${h}`);
  }
  return out;
}

/** A credential made for one run: 16 random bytes in hex, so it is in no file and no command line, and the server of the run is the only one that knows it. */
export function newToken() {
  return ['csp', randomBytes(16).toString('hex')].join('-');
}

export function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.once('error', reject);
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

async function waitFor(what, fn, ms = 30000) {
  const t0 = Date.now();
  for (;;) {
    try {
      if (await fn()) return;
    } catch {
      /* not yet */
    }
    if (Date.now() - t0 > ms) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 100));
  }
}

/** Starts the real `meldframe-server` in memory with one development token, on a free port; the token is in its environment only. */
export async function startServer({ token, bin }) {
  const port = await freePort();
  const targetDir = process.env.CARGO_TARGET_DIR ?? join(repoRoot, 'target');
  const path = bin ?? process.env.MELDFRAME_SERVER_BIN ?? join(targetDir, 'debug', 'meldframe-server');
  // An exported DATABASE_URL or reviewer list must not reach a server made for one run.
  const env = { ...process.env, MELDFRAME_LISTEN: `127.0.0.1:${port}`, MELDFRAME_DEV_TOKENS: `${token}:ws_dev:agent:dev` };
  delete env.DATABASE_URL;
  delete env.MELDFRAME_REVIEWERS;
  const child = spawn(path, [], { env, stdio: ['ignore', 'ignore', 'inherit'] });
  child.on('error', (e) => console.error(`server: ${e.message}`));
  await waitFor('the server', async () => (await fetch(`http://127.0.0.1:${port}/v1/health`)).ok);
  return { port, url: `http://127.0.0.1:${port}`, stop: () => child.kill('SIGTERM') };
}

/** Starts the crate's static server (`examples/serve.rs`, built by `cargo build -p meldframe-http-web --example serve`) on a build directory. */
export async function startStatic({ dir, csp, https, bin }) {
  const targetDir = process.env.CARGO_TARGET_DIR ?? join(repoRoot, 'target');
  const path = bin ?? process.env.MELDFRAME_WEB_STATIC_BIN ?? join(targetDir, 'debug', 'examples', 'serve');
  const args = ['--dir', dir];
  if (csp) args.push('--csp', csp);
  if (https) args.push('--https');
  const child = spawn(path, args, { stdio: ['ignore', 'pipe', 'inherit'] });
  child.on('error', (e) => console.error(`static: ${e.message}`));
  let buffer = '';
  const url = await new Promise((resolve, reject) => {
    child.stdout.on('data', (d) => {
      buffer += d;
      const m = /listening (http:\/\/\S+)/.exec(buffer);
      if (m) resolve(m[1]);
    });
    child.once('exit', (code) => reject(new Error(`the static server exited with ${code}: ${buffer}`)));
    setTimeout(() => reject(new Error('the static server did not say where it listens')), 30000);
  });
  return { url, stop: () => child.kill('SIGTERM') };
}

/**
 * The one origin of the page: `/v1` and `/captures` go to the server with the token added (the browser holds none, as with the
 * development proxy), every other path to the static server, whose answers come back untouched, headers included. A WebSocket
 * upgrade is a byte tunnel with the token put into its request head.
 */
export async function startFront({ api, token, site }) {
  const apiUrl = new URL(api);
  const siteUrl = new URL(site);
  const toApi = (req) => req.url.startsWith('/v1/') || req.url === '/v1' || req.url.startsWith('/captures');
  // A status that every request for the file gets, for the error page; null when the API is as the server answers it.
  let fault = null;
  const server = http.createServer((req, res) => {
    if (fault && toApi(req)) {
      res.writeHead(fault, { 'content-type': 'application/json' });
      return res.end('{"error":{"code":"internal","message":"made up for the check","retryable":false}}');
    }
    const target = toApi(req) ? apiUrl : siteUrl;
    const headers = toApi(req) ? upstreamHeaders(req.headers, token, target.host) : { ...req.headers, host: target.host };
    const up = http.request({ host: target.hostname, port: target.port, path: req.url, method: req.method, headers }, (r) => {
      res.writeHead(r.statusCode, r.headers);
      r.pipe(res);
    });
    up.on('error', () => {
      res.writeHead(502, { 'content-type': 'text/plain' });
      res.end('upstream');
    });
    req.pipe(up);
  });
  server.on('upgrade', (req, socket, head) => {
    if (!toApi(req)) return socket.destroy();
    const up = net.connect(apiUrl.port, apiUrl.hostname, () => {
      const headers = upstreamHeaders(req.headers, token, apiUrl.host);
      const lines = Object.entries(headers).map(([k, v]) => `${k}: ${v}`);
      up.write(`${req.method} ${req.url} HTTP/1.1\r\n${lines.join('\r\n')}\r\n\r\n`);
      if (head.length) up.write(head);
      socket.pipe(up);
      up.pipe(socket);
    });
    up.on('error', () => socket.destroy());
    socket.on('error', () => up.destroy());
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const { port } = server.address();
  return {
    url: `http://127.0.0.1:${port}`,
    setFault: (status) => { fault = status; },
    stop: () => { server.closeAllConnections(); server.close(); },
  };
}
