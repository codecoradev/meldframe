// A static server for the folder build.sh writes, bound to 127.0.0.1 only. It is the dev command of the Rune web app: its own
// port, nothing else of the repository is served or touched (the Vite client of apps/web has its own port and is not involved).
//
//   node apps/web-rune/scripts/serve.mjs [--dir DIR] [--port N]     (default: the .web folder beside build.sh, port 8090)
//
// `.wasm` is served as `application/wasm`, which the browser needs to compile it as it streams in. Nothing else is configured:
// no SharedArrayBuffer, so no COOP or COEP headers.
//
// `/v1` (REST and the live WebSocket) is proxied to a Meldframe server with the token added here, so the page holds no token and
// talks to its own origin only (E8.4.2): MELDFRAME_SERVER (default http://127.0.0.1:8080, loopback unless
// MELDFRAME_WEB_ALLOW_REMOTE=1) and the token from MELDFRAME_WEB_TOKEN or the nearest .dev-token; see proxy.mjs for the rules.
// Open `http://127.0.0.1:8090/?file=file_dev&actor=agent:dev` for a file of that server.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { dirname, extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { attachProxy, guardIncoming, resolveProxy } from './proxy.mjs';

const TYPES = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.wasm': 'application/wasm',
    '.json': 'application/json',
    '.ttf': 'font/ttf',
};

/**
 * Serve `dir` on 127.0.0.1:`port` (0 picks a free one); resolves to the listening server. With `proxy` ({target, token}) `/v1` goes
 * to that server with the token added, and `server.cutSockets()` closes the WebSockets that went through (a network that drops them).
 */
export function serve(dir, port = 0, proxy = null) {
    const root = normalize(dir);
    let layer = null;
    const server = createServer(async (req, res) => {
        // The guards come first, before the path is read: a page of another origin (a rebinding host name, a cross-site image) gets
        // nothing, not even the static files, and what it sends is never parsed.
        const refusal = guardIncoming(req, server.address().port);
        if (refusal) return void res.writeHead(refusal.status, { 'content-type': 'text/plain; charset=utf-8' }).end(`${refusal.reason}\n`);
        if (layer?.handle(req, res)) return;
        let path;
        try {
            path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
        } catch {
            return void res.writeHead(400).end(); // a percent sequence that is not UTF-8 (`/%zz`), or an address that is not one
        }
        if (path.includes('\0')) return void res.writeHead(400).end();
        const file = normalize(join(root, path.endsWith('/') ? `${path}index.html` : path));
        if (file !== root && !file.startsWith(root + sep)) {
            res.writeHead(403).end();
            return;
        }
        try {
            const body = await readFile(file);
            res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
            res.end(body);
        } catch {
            res.writeHead(404).end();
        }
    });
    if (proxy) {
        layer = attachProxy(server, proxy);
        server.cutSockets = layer.cutSockets;
    }
    return new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, '127.0.0.1', () => resolve(server));
    });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const args = process.argv.slice(2);
    const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
    const dir = arg('--dir', join(dirname(fileURLToPath(import.meta.url)), '..', '.web'));
    const proxy = resolveProxy(process.env);
    if (proxy.error) {
        console.error(`serve.mjs: ${proxy.error}`);
        process.exit(1);
    }
    if (proxy.warning) console.error(`serve.mjs: ${proxy.warning}`);
    const server = await serve(dir, Number(arg('--port', 8090)), proxy);
    console.log(`Rune web app: http://127.0.0.1:${server.address().port}/  (serving ${dir})`);
    console.log(`/v1 goes to ${proxy.target}; ${proxy.token ? 'the credential is added by this script' : 'no credential is known (set MELDFRAME_WEB_TOKEN or run `just dev` once)'}`);
}
