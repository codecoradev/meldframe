// The guarded proxy of the Rune web app's server: `/v1` (REST and the live WebSocket) goes to a Meldframe server and the
// Authorization header is added here, so the page holds no token and talks to its own origin only (no CORS, nothing to leak to
// a page script). The rules are those of the guarded proxy of apps/web (packages/web-tools/src/proxy-guard.ts), ported:
//  - the proxy answers only to its own loopback address (a page on another origin, or a rebinding host name, gets 403);
//  - a request from a browser must be same-origin (Sec-Fetch-Site) and carry no other Origin than the page's, and a WebSocket
//    must come with the page's Origin;
//  - a write must be application/json (a cross-site form cannot send that);
//  - the target is loopback unless MELDFRAME_WEB_ALLOW_REMOTE=1, and the token never comes from the page: the browser's own
//    Authorization header is replaced by ours or removed.
// The token is MELDFRAME_WEB_TOKEN or the nearest `.dev-token` (up to the repository root). It is never logged.
import { request } from 'node:http';
import { closeSync, openSync, readSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

export const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);
export const DEFAULT_TARGET = 'http://127.0.0.1:8080';
export const PREFIX = '/v1';
const TOKEN_FILE = '.dev-token';
const MAX_TOKEN_FILE = 1024;

function parseHost(h) {
    const m = /^(\[[^\]]+\]|[^:]+)(?::(\d+))?$/.exec(h);
    return m ? { name: m[1].toLowerCase(), port: m[2] ?? '' } : null;
}

/** Whether a request url is the proxy's (the prefix and then the end, a path or a query, so `/v1x` is not). */
export const isProxied = (url) => url === PREFIX || (url?.startsWith(PREFIX) && '/?'.includes(url[PREFIX.length]));

/** null to let the request through, else the status and reason to answer with. `r` is {method, host, origin, contentType, upgrade, secFetchSite}. */
export function guardRequest(r, port) {
    const host = r.host ? parseHost(r.host) : null;
    if (!host || !LOOPBACK.has(host.name) || host.port !== String(port)) {
        return { status: 403, reason: 'the proxy answers only to its own loopback address' };
    }
    if (r.secFetchSite !== undefined && r.secFetchSite !== 'same-origin' && r.secFetchSite !== 'none') {
        return { status: 403, reason: 'the request does not come from the page' };
    }
    if (r.origin !== undefined) {
        if (r.origin !== `http://${r.host}`) return { status: 403, reason: 'the origin is not the page' };
    } else if (r.upgrade) {
        return { status: 403, reason: 'a WebSocket needs the page as its origin' };
    }
    const reads = r.method === undefined || r.method === 'GET' || r.method === 'HEAD';
    if (!reads && !(r.contentType ?? '').toLowerCase().startsWith('application/json')) {
        return { status: 415, reason: 'writes must be application/json' };
    }
    return null;
}

/** The server the proxy forwards to, with the token: loopback only, unless `allowRemote` is "1". */
export function checkTarget(target, allowRemote) {
    let url;
    try {
        url = new URL(target);
    } catch {
        return { error: `MELDFRAME_SERVER is not a URL: ${target}` };
    }
    if (url.protocol !== 'http:') return { error: `MELDFRAME_SERVER must be an http:// address (the proxy has no TLS): ${target}` };
    if (LOOPBACK.has(url.hostname)) return {};
    if (allowRemote !== '1') {
        return { error: `MELDFRAME_SERVER ${url.host} is not on this machine; the proxy would send the token there. Set MELDFRAME_WEB_ALLOW_REMOTE=1 to allow it.` };
    }
    return { warning: `the proxy sends the token to ${url.host}, which is not on this machine, in clear text` };
}

/** An error for a token that cannot be a header value (never includes the token), else undefined. */
export function checkToken(token) {
    if (token === undefined || /^[\x21-\x7e]+$/.test(token)) return undefined;
    return 'the token holds a character that is not allowed in a header value (a line break, a space or a non-ASCII character); check it';
}

/** The nearest `.dev-token` from `from` up to the first directory with a `.git` entry, read up to 1 KiB; undefined when none. */
export function findToken(from) {
    for (let dir = resolve(from); ; dir = dirname(dir)) {
        const file = join(dir, TOKEN_FILE);
        try {
            if (statSync(file).isFile()) {
                const fd = openSync(file, 'r');
                try {
                    const buf = Buffer.alloc(MAX_TOKEN_FILE);
                    const n = readSync(fd, buf, 0, MAX_TOKEN_FILE, 0);
                    return buf.subarray(0, n).toString('utf8').trim() || undefined;
                } finally {
                    closeSync(fd);
                }
            }
        } catch {
            // not here: look one level up
        }
        try {
            statSync(join(dir, '.git'));
            return undefined; // the repository root: stop
        } catch {
            // no .git here
        }
        if (dirname(dir) === dir) return undefined;
    }
}

/** What the proxy runs with, from the environment (an empty variable counts as unset): {target, token, error?, warning?}. */
export function resolveProxy(env, from = process.cwd()) {
    const target = env.MELDFRAME_SERVER?.trim() || DEFAULT_TARGET;
    const token = env.MELDFRAME_WEB_TOKEN || findToken(from);
    const checked = checkTarget(target, env.MELDFRAME_WEB_ALLOW_REMOTE);
    return { target, token, error: checked.error ?? checkToken(token), warning: checked.warning };
}

const HOP = new Set(['connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization', 'te', 'trailer', 'transfer-encoding']);

/** The headers sent upstream: the browser's, minus its own credentials, with ours. `upgrade` keeps the two headers a WebSocket needs. */
export function upstreamHeaders(headers, token, host, upgrade) {
    const out = {};
    for (const [k, v] of Object.entries(headers)) {
        const name = k.toLowerCase();
        if (name === 'authorization' || name === 'cookie' || name === 'host') continue;
        if (HOP.has(name) && !(upgrade && (name === 'connection'))) continue;
        out[name] = v;
    }
    out.host = host;
    if (token) out.authorization = `Bearer ${token}`;
    return out;
}

function refuse(res, { status, reason }) {
    res.writeHead(status, { 'content-type': 'text/plain; charset=utf-8', 'cache-control': 'no-store' }).end(`${reason}\n`);
}

const asGuard = (req, upgrade) => ({
    method: req.method,
    host: req.headers.host,
    origin: req.headers.origin,
    contentType: req.headers['content-type'],
    secFetchSite: req.headers['sec-fetch-site'],
    upgrade,
});

/**
 * Put the proxy on an http server: `/v1` requests and upgrades are guarded and forwarded, anything else is left to the caller.
 * `config` is {target, token}. Returns the handler for plain requests: it answers true when it took the request.
 */
export function attachProxy(server, config) {
    const target = new URL(config.target);
    const port = () => server.address().port;
    const sockets = new Set();
    const options = (req, upgrade) => ({
        hostname: target.hostname.replace(/^\[|\]$/g, ''),
        port: target.port || 80,
        path: req.url,
        method: req.method,
        headers: upstreamHeaders(req.headers, config.token, target.host, upgrade),
    });

    server.on('upgrade', (req, socket, head) => {
        if (!isProxied(req.url)) return socket.destroy();
        const refusal = guardRequest(asGuard(req, true), port());
        if (refusal) return void socket.end(`HTTP/1.1 ${refusal.status} Refused\r\ncontent-length: 0\r\nconnection: close\r\n\r\n`);
        const up = request(options(req, true));
        sockets.add(socket);
        socket.on('close', () => sockets.delete(socket));
        socket.on('error', () => up.destroy());
        up.on('upgrade', (res, upSocket, upHead) => {
            const lines = [`HTTP/1.1 ${res.statusCode} ${res.statusMessage}`];
            for (let i = 0; i < res.rawHeaders.length; i += 2) lines.push(`${res.rawHeaders[i]}: ${res.rawHeaders[i + 1]}`);
            socket.write(`${lines.join('\r\n')}\r\n\r\n`);
            if (upHead.length) socket.write(upHead);
            if (head.length) upSocket.write(head);
            upSocket.on('error', () => socket.destroy());
            socket.on('close', () => upSocket.destroy());
            upSocket.on('close', () => socket.destroy());
            upSocket.pipe(socket);
            socket.pipe(upSocket);
        });
        // The server answered the upgrade with a refusal (a 401 for a token it does not know): hand it to the page as it is.
        up.on('response', (res) => {
            const lines = [`HTTP/1.1 ${res.statusCode} ${res.statusMessage}`];
            for (let i = 0; i < res.rawHeaders.length; i += 2) lines.push(`${res.rawHeaders[i]}: ${res.rawHeaders[i + 1]}`);
            socket.write(`${lines.join('\r\n')}\r\n\r\n`);
            res.pipe(socket);
        });
        up.on('error', () => socket.end('HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n'));
        up.end();
    });

    return {
        /** Answers true when the request was the proxy's. */
        handle(req, res) {
            if (!isProxied(req.url)) return false;
            const refusal = guardRequest(asGuard(req, false), port());
            if (refusal) {
                refuse(res, refusal);
                return true;
            }
            const up = request(options(req, false), (answer) => {
                const headers = {};
                for (const [k, v] of Object.entries(answer.headers)) if (!HOP.has(k)) headers[k] = v;
                res.writeHead(answer.statusCode, headers);
                answer.pipe(res);
            });
            up.on('error', () => (res.headersSent ? res.destroy() : refuse(res, { status: 502, reason: 'the server did not answer' })));
            req.pipe(up);
            return true;
        },
        /** Close every WebSocket that went through the proxy, as a network that drops them would: no close frame. */
        cutSockets() {
            for (const s of sockets) s.destroy();
        },
    };
}
