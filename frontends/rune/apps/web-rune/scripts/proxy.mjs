// The dev proxy of the Rune web app (E8.4.2): `start` serves the folder `dir` on `port` and forwards `/v1/*` to `server` with `token`
// on what it forwards, an HTTP request and a WebSocket upgrade alike. The browser cannot set a header on a WebSocket, so the page
// stays same-origin and the token never reaches it. Run as a command it is the development proxy of `just web-rune-live`; as a
// module it is what `smoke-live.mjs` starts in front of its own development server.
//
//   node apps/web-rune/scripts/proxy.mjs [--dir DIR] [--port N] [--server URL] [--token FILE]
//
// The token is MELDFRAME_TOKEN, else the file of `--token` or MELDFRAME_TOKEN_FILE, else the `.dev-token` that `just dev` writes
// at the root of the repository (found from this script's folder, `findTokenFile`).
//
// What goes through is the page's request and the server's answer as they are, minus the headers that belong to one hop of
// the connection (RFC 9110 7.6.1), the page's own credential (the token here replaces it) and its cookies. Both directions are
// byte streams: nothing is decoded, so a compressed answer keeps its `content-encoding`. This proxy is a development tool and is
// thin on purpose: a timeout for a silent server, a JSON content type required on writes and the refusal of forged forwarding
// headers are in `feat/web-rune-proxy`, and porting them is a later slice.
import { createServer, request } from 'node:http';
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { staticHandler } from './serve.mjs';

/** The header on an answer the proxy made up because the server did not answer (a lost connection, not a refusal). */
export const FAILURE_HEADER = 'x-meldframe-proxy';

/** Headers of one hop of a connection, not of the request: they are not passed on (those a `connection` header names go too). */
const HOP = new Set(['connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization', 'proxy-connection', 'te', 'trailer', 'transfer-encoding', 'upgrade']);
/** What the page must not hand the server: the token is the proxy's, and a cookie of the page is not the server's business. */
const PAGE_ONLY = new Set(['authorization', 'cookie', 'host']);

/** The headers sent to the server. `upgrade` keeps the two headers of a WebSocket handshake that are of one hop. */
function upstreamHeaders(headers, token, host, upgrade) {
    const named = String(headers.connection ?? '')
        .split(',')
        .map((n) => n.trim().toLowerCase());
    const out = {};
    for (const [name, value] of Object.entries(headers)) {
        if (PAGE_ONLY.has(name) || HOP.has(name) || named.includes(name)) continue;
        out[name] = value;
    }
    if (upgrade) {
        out.connection = 'Upgrade';
        out.upgrade = headers.upgrade;
    }
    return { ...out, host, authorization: `Bearer ${token}` };
}

/** The headers of the server's answer to the page. */
function answerHeaders(headers) {
    return Object.fromEntries(Object.entries(headers).filter(([name]) => !HOP.has(name)));
}

const LOOPBACK = new Set(['127.0.0.1', 'localhost', '[::1]']);

/**
 * Whether a request is the page's own. The proxy puts the token on whatever it forwards, so a page of another site (or a host
 * name that points at this machine) must not be able to use it: the request must be to the proxy's own loopback address, from
 * the page (`sec-fetch-site`, and an `origin` that is the page's when the browser sent one).
 */
export function isPagesOwn(headers, port) {
    const [name, at] = String(headers.host ?? '').split(/:(?=\d+$)/);
    if (!LOOPBACK.has(name) || at !== String(port)) return false;
    const site = headers['sec-fetch-site'];
    if (site !== undefined && site !== 'same-origin' && site !== 'none') return false;
    return headers.origin === undefined || headers.origin === `http://${headers.host}`;
}

/** Say that the server did not answer, in a way the page can tell from a refusal. */
function unreachable(res) {
    if (res.headersSent) {
        res.destroy();
        return;
    }
    res.writeHead(502, { 'content-type': 'text/plain; charset=utf-8', [FAILURE_HEADER]: 'unreachable' }).end('the dev server did not answer\n');
}

/** Forward one request to `target` and its answer back to `res`. */
function forward(req, res, target, token) {
    const up = request(
        {
            host: target.hostname,
            port: target.port || 80,
            path: req.url,
            method: req.method,
            headers: upstreamHeaders(req.headers, token, target.host, false),
        },
        (answer) => {
            res.writeHead(answer.statusCode, answerHeaders(answer.headers));
            answer.on('error', () => res.destroy());
            answer.pipe(res);
        },
    );
    up.on('error', () => unreachable(res));
    // The page gave up: so does the request to the server.
    res.on('close', () => !res.writableFinished && up.destroy());
    req.pipe(up);
}

/** Pipe one WebSocket upgrade to `target`; a refusal of the handshake goes back to the page as it is. */
function forwardUpgrade(req, socket, head, target, token) {
    const up = request({
        host: target.hostname,
        port: target.port || 80,
        path: req.url,
        method: req.method,
        headers: upstreamHeaders(req.headers, token, target.host, true),
    });
    up.on('upgrade', (answer, upSocket, upHead) => {
        const lines = [`HTTP/1.1 ${answer.statusCode} ${answer.statusMessage}`];
        for (let i = 0; i < answer.rawHeaders.length; i += 2) lines.push(`${answer.rawHeaders[i]}: ${answer.rawHeaders[i + 1]}`);
        socket.write(`${lines.join('\r\n')}\r\n\r\n`);
        if (upHead.length) socket.write(upHead);
        if (head.length) upSocket.write(head);
        upSocket.pipe(socket);
        socket.pipe(upSocket);
        socket.on('error', () => upSocket.destroy());
        upSocket.on('error', () => socket.destroy());
        // The page left (a server socket stays half open until its other side ends, so `close` alone may never come).
        socket.on('end', () => upSocket.destroy());
        socket.on('close', () => upSocket.destroy());
        upSocket.on('close', () => socket.destroy());
    });
    up.on('response', (answer) => {
        // The server refused the handshake (a 401 for a token it does not know): the page reads the status as it is.
        socket.end(`HTTP/1.1 ${answer.statusCode} ${answer.statusMessage}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n`);
        up.destroy();
    });
    up.on('error', () => socket.end(`HTTP/1.1 502 Bad Gateway\r\n${FAILURE_HEADER}: unreachable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n`));
    socket.on('error', () => up.destroy());
    up.end();
}

/** A token that can be a header value: visible ASCII, no space or line break (Node's `request` throws on anything else). */
const TOKEN_OK = /^[\x21-\x7e]+$/;

/** Start the proxy; resolves to the listening server, or rejects for a token that cannot be sent. Closing it is the caller's (`close()`). */
export function start({ dir, port = 0, server, token }) {
    if (!TOKEN_OK.test(token ?? '')) {
        return Promise.reject(new Error('the token is empty or has a character that cannot be in a header (a space, a line break or a character that is not ASCII)'));
    }
    const target = new URL(server);
    const files = staticHandler(dir);
    const app = createServer((req, res) => {
        if (!req.url.startsWith('/v1/')) files(req, res);
        else if (!isPagesOwn(req.headers, app.address().port)) res.writeHead(403).end();
        else forward(req, res, target, token);
    });
    app.on('upgrade', (req, socket, head) => {
        if (!req.url.startsWith('/v1/')) socket.destroy();
        else if (!isPagesOwn(req.headers, app.address().port)) socket.end('HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n');
        else if (String(req.headers.upgrade).toLowerCase() !== 'websocket') socket.end('HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n');
        else forwardUpgrade(req, socket, head, target, token);
    });
    return new Promise((resolve, reject) => {
        app.once('error', reject);
        app.listen(port, '127.0.0.1', () => resolve(app));
    });
}

/** The root of the repository: the nearest folder at or above `from` that has a `.git` (a folder, or a file in a worktree). */
export function repoRoot(from) {
    for (let dir = resolve(from); ; dir = dirname(dir)) {
        if (existsSync(join(dir, '.git'))) return dir;
        if (dirname(dir) === dir) return undefined;
    }
}

const isFile = (path) => {
    try {
        return statSync(path).isFile();
    } catch {
        return false;
    }
};

/** The nearest `.dev-token` at or above `from`, not above the root of the repository; undefined when there is none. */
export function findTokenFile(from) {
    const root = repoRoot(from);
    for (let dir = resolve(from); ; dir = dirname(dir)) {
        const file = join(dir, '.dev-token');
        if (isFile(file)) return file;
        if (dir === root || dirname(dir) === dir) return undefined;
    }
}

/** The command: read the arguments and the token, start the proxy, say where it is. */
async function main() {
    const here = dirname(fileURLToPath(import.meta.url));
    const args = process.argv.slice(2);
    const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
    const dir = arg('--dir', join(here, '..', '.web'));
    const port = Number(arg('--port', 8091));
    const server = arg('--server', process.env.MELDFRAME_SERVER ?? 'http://127.0.0.1:8080');
    const tokenFile = arg('--token', process.env.MELDFRAME_TOKEN_FILE ?? findTokenFile(here));

    let token = process.env.MELDFRAME_TOKEN ?? '';
    if (!token) {
        try {
            token = readFileSync(tokenFile, 'utf8').trim();
        } catch {
            console.error(`proxy.mjs: no token at ${tokenFile ?? '.dev-token at the root of the repository'} (start the dev server with \`just dev\` first)`);
            process.exit(1);
        }
    }
    if (token.length < 16) {
        console.error('proxy.mjs: the development token is shorter than the server accepts');
        process.exit(1);
    }
    const host = new URL(server).hostname;
    if (!LOOPBACK.has(host) && process.env.MELDFRAME_WEB_ALLOW_REMOTE !== '1') {
        console.error(`proxy.mjs: ${host} is not on this machine and the proxy would send the token there (MELDFRAME_WEB_ALLOW_REMOTE=1 allows it)`);
        process.exit(1);
    }
    let app;
    try {
        app = await start({ dir, port, server, token });
    } catch (error) {
        console.error(`proxy.mjs: ${error.message}`);
        process.exit(1);
    }
    console.log(`Rune web app (live): http://127.0.0.1:${app.address().port}/  (static ${dir}, /v1 to ${server})`);
}

// Run as a command (not when imported): the path may come through a symlink, so compare the real ones.
const realpath = (path) => {
    try {
        return realpathSync(path);
    } catch {
        return path;
    }
};
if (process.argv[1] && realpath(process.argv[1]) === realpath(fileURLToPath(import.meta.url))) await main();
