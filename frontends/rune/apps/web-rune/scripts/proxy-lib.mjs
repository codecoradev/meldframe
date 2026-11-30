// The proxy of the Rune web app as a library: `start` serves the folder `dir` on `port` and
// forwards `/v1/*` to `server` with `token` on what it forwards — an HTTP request and a WebSocket
// upgrade alike. The browser cannot set a header on a WebSocket, so the page stays same-origin and
// the token never reaches it. Used by the `proxy.mjs` entry and by `smoke-live.mjs`, which starts
// its own development server.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { Readable, pipeline } from 'node:stream';
import { extname, join, normalize, sep } from 'node:path';

const TYPES = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.wasm': 'application/wasm',
    '.json': 'application/json',
    '.ttf': 'font/ttf',
};

/** Forward one request to `server` with the token on it, and its answer back to `res`. */
function forward(req, res, server, token) {
    const target = new URL(req.url, server);
    const headers = { ...req.headers, authorization: `Bearer ${token}`, host: target.host };
    // Node's fetch rejects on some incoming hop-by-hop headers.
    delete headers.connection;
    delete headers['transfer-encoding'];
    fetch(target, {
        method: req.method,
        headers,
        duplex: 'half',
        body: ['GET', 'HEAD'].includes(req.method) ? undefined : req,
    })
        .then((up) => {
            const out = {};
            up.headers.forEach((v, k) => {
                if (k !== 'content-length' && k !== 'transfer-encoding') out[k] = v;
            });
            res.writeHead(up.status, out);
            if (!up.body) {
                res.end();
                return;
            }
            // Node's ServerResponse is a classic stream, not a WHATWG one: read the web body in.
            pipeline(Readable.fromWeb(up.body), res, () => {});
        })
        .catch(() => {
            res.writeHead(502).end('the dev server did not answer');
        });
}

/** Pipe one WebSocket upgrade to `server` with the token on the request head. */
function forwardUpgrade(req, socket, head, server, token) {
    const target = new URL(req.url, server);
    import('node:http')
        .then(({ request }) => {
            const up = request(target, {
                headers: { ...req.headers, authorization: `Bearer ${token}`, host: target.host },
            });
            up.on('upgrade', (upRes, upSocket, upHead) => {
                const lines = [`HTTP/1.1 ${upRes.statusCode} ${upRes.statusMessage}`];
                for (const [k, v] of Object.entries(upRes.headers)) {
                    lines.push(`${k}: ${Array.isArray(v) ? v.join(', ') : v}`);
                }
                socket.write(lines.join('\r\n') + '\r\n\r\n');
                upSocket.write(head);
                upSocket.pipe(socket);
                socket.pipe(upSocket);
                socket.on('error', () => upSocket.destroy());
                upSocket.on('error', () => socket.destroy());
            });
            up.on('response', (upRes) => {
                socket.write(`HTTP/1.1 ${upRes.statusCode} ${upRes.statusMessage}\r\n\r\n`);
                socket.destroy();
                up.destroy();
            });
            up.on('error', () => socket.destroy());
            up.end();
        })
        .catch(() => socket.destroy());
}

/** Start the proxy; resolves to the listening server. Closing it is the caller's (`close()`). */
export function start({ dir, port = 0, server, token }) {
    const root = normalize(dir);
    const app = createServer((req, res) => {
        if (req.url.startsWith('/v1/')) {
            forward(req, res, server, token);
            return;
        }
        const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
        const file = normalize(join(root, path.endsWith('/') ? `${path}index.html` : path));
        if (file !== root && !file.startsWith(root + sep)) {
            res.writeHead(403).end();
            return;
        }
        readFile(file)
            .then((body) => {
                res.writeHead(200, {
                    'content-type': TYPES[extname(file)] ?? 'application/octet-stream',
                    'cache-control': 'no-store',
                });
                res.end(body);
            })
            .catch(() => {
                res.writeHead(404).end();
            });
    });
    app.on('upgrade', (req, socket, head) => {
        if (!req.url.startsWith('/v1/')) {
            socket.destroy();
            return;
        }
        forwardUpgrade(req, socket, head, server, token);
    });
    return new Promise((resolve, reject) => {
        app.once('error', reject);
        app.listen(port, '127.0.0.1', () => resolve(app));
    });
}
