// A static server for the folder build.sh writes, bound to 127.0.0.1 only. It is the dev command of the Rune web app: its own
// port, nothing else of the repository is served or touched (the Vite client of apps/web has its own port and is not involved).
//
//   node apps/web-rune/scripts/serve.mjs [--dir DIR] [--port N]     (default: the .web folder beside build.sh, port 8090)
//
// `.wasm` is served as `application/wasm`, which the browser needs to compile it as it streams in. Nothing else is configured:
// no SharedArrayBuffer, so no COOP or COEP headers.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { dirname, extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const TYPES = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.wasm': 'application/wasm',
    '.json': 'application/json',
    '.ttf': 'font/ttf',
};

/**
 * The request handler of a static folder: a file of `dir` or 404, 403 for a path that leaves it, 400 for a path that is not
 * percent-encoded text (`/%` must not stop the server).
 */
export function staticHandler(dir) {
    const root = normalize(dir);
    return async (req, res) => {
        let path;
        try {
            path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
        } catch {
            res.writeHead(400).end();
            return;
        }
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
    };
}

/** Serve `dir` on 127.0.0.1:`port` (0 picks a free one); resolves to the listening server. */
export function serve(dir, port = 0) {
    const server = createServer(staticHandler(dir));
    return new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, '127.0.0.1', () => resolve(server));
    });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const args = process.argv.slice(2);
    const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
    const dir = arg('--dir', join(dirname(fileURLToPath(import.meta.url)), '..', '.web'));
    const server = await serve(dir, Number(arg('--port', 8090)));
    console.log(`Rune web app: http://127.0.0.1:${server.address().port}/  (serving ${dir})`);
}
