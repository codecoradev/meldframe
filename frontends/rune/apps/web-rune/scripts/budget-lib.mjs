// Shared by the load time and frame scripts of E8.4.4 (load-times.mjs, wheel-and-frames.mjs): the statistics, the network
// profiles, a static server that behaves like a production host (gzip, cache headers) with an optional proxy of `/v1` for the
// legacy client, and the description of the machine. The statistics and the profiles are pure and unit tested (budget-lib.test.mjs).
import { createServer, request as httpRequest } from 'node:http';
import { connect } from 'node:net';
import { readFile } from 'node:fs/promises';
import { cpus, totalmem } from 'node:os';
import { extname, join, normalize, sep } from 'node:path';
import { gzipSync } from 'node:zlib';

/**
 * The two roots the Rune page can open: the editor (the default since #751, no query) and the bar of Move and Undo (`?root=bar`,
 * what these scripts measured before the editor was the default). `rootOption` checks the word of `--root`; `rootUrl` is the page.
 */
export const ROOT_QUERIES = { editor: '', bar: '?root=bar' };
export function rootOption(value) {
    if (!Object.hasOwn(ROOT_QUERIES, value)) throw new Error(`--root is ${Object.keys(ROOT_QUERIES).join(' or ')}, not ${value}`);
    return value;
}
/** `rootOption` for a command line: a bad word is a message on the error stream and exit code 2, not a stack trace. */
export function rootOrExit(value) {
    try {
        return rootOption(value);
    } catch (e) {
        console.error(e.message);
        process.exit(2);
    }
}
export const rootUrl = (base, root) => `${base}/${ROOT_QUERIES[rootOption(root)]}`;

/** Count, minimum, median and maximum of a list of numbers; the median of an even count is the mean of the two in the middle. */
export function summarize(values) {
    const v = values.filter((x) => Number.isFinite(x)).sort((a, b) => a - b);
    if (v.length === 0) return { n: 0, min: null, median: null, max: null };
    const mid = v.length >> 1;
    const median = v.length % 2 ? v[mid] : (v[mid - 1] + v[mid]) / 2;
    return { n: v.length, min: v[0], median, max: v[v.length - 1] };
}

/**
 * The p-th percentile by the nearest-rank rule (the smallest value with at least p percent of the values at or below it): no
 * interpolation, so the number is one the run really had. Null for an empty list.
 */
export function percentile(values, p) {
    const v = values.filter((x) => Number.isFinite(x)).sort((a, b) => a - b);
    if (v.length === 0) return null;
    return v[Math.min(v.length - 1, Math.max(0, Math.ceil((p / 100) * v.length) - 1))];
}

/**
 * The network profiles of CDP `Network.emulateNetworkConditions`. `4g` is the 4G profile of WebPageTest: 9 Mbit/s down, 1.5 Mbit/s
 * up, 170 ms round trip (the latency is added to each request, so it is the time a request waits, not a ping). Lighthouse's
 * "slow 4G" (1.6 Mbit/s, 150 ms) is much harsher and is not what the epic names. Throughputs are bytes per second.
 */
export const NETWORKS = {
    unthrottled: null,
    '4g': { offline: false, latency: 170, downloadThroughput: (9 * 1000 * 1000) / 8, uploadThroughput: (1.5 * 1000 * 1000) / 8, connectionType: 'cellular4g' },
};

/** The bar the epic proposes (E8.4.4, second box): the owner confirms or changes it, so it is printed next to the ratio and decides nothing. */
export const PROPOSED_BAR = 1.5;

/** Rune over the legacy client, and whether that is within the proposed bar. `withinProposedBar` is information, not a verdict. */
export function ratioAgainstBar(runeMs, legacyMs, bar = PROPOSED_BAR) {
    if (!(runeMs > 0) || !(legacyMs > 0)) return { ratio: null, withinProposedBar: null, bar };
    const ratio = runeMs / legacyMs;
    return { ratio, withinProposedBar: ratio <= bar, bar };
}

const TYPES = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.mjs': 'text/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.wasm': 'application/wasm',
    '.json': 'application/json',
    '.ttf': 'font/ttf',
    '.woff2': 'font/woff2',
    '.svg': 'image/svg+xml',
};
const COMPRESSIBLE = new Set(['.html', '.js', '.mjs', '.css', '.wasm', '.json', '.ttf', '.svg']);

/**
 * A static server for a built folder on 127.0.0.1, as a production host would serve it: gzip level 9 for what compresses
 * (`encoding: 'identity'` turns it off), a long `cache-control` so that a second visit can use the browser's cache (`cache:
 * false` sends no-store). With `proxy: { prefix, target, token }` a request under the prefix, and a WebSocket upgrade, is
 * forwarded to `target` (a loopback URL) with the token added, which is what the guarded proxy of the legacy client's
 * Vite server does for the page. `overrides` maps a path to `{ body, type }` served in place of the file (a scene of another size). Resolves to `{ server, url, stats(), close() }`; `stats()` counts requests and bytes sent.
 */
export function staticServer(dir, { encoding = 'gzip', cache = true, proxy = null, port = 0, overrides = {} } = {}) {
    const root = normalize(dir);
    const stored = new Map();
    const counters = { requests: 0, bytes: 0, paths: [] };
    const target = proxy ? new URL(proxy.target) : null;
    const forward = (req, res) => {
        const headers = { ...req.headers, host: target.host, authorization: `Bearer ${proxy.token}` };
        const up = httpRequest({ host: target.hostname, port: target.port, path: req.url, method: req.method, headers }, (r) => {
            res.writeHead(r.statusCode ?? 502, r.headers);
            r.pipe(res);
        });
        up.on('error', () => res.writeHead(502).end());
        req.pipe(up);
    };
    const server = createServer(async (req, res) => {
        counters.requests += 1;
        const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
        if (proxy && path.startsWith(proxy.prefix)) return forward(req, res);
        if (overrides[path]) {
            const { body, type } = overrides[path];
            res.writeHead(200, { 'content-type': type, 'content-length': body.length, 'cache-control': 'no-store' });
            return void res.end(body);
        }
        const file = normalize(join(root, path.endsWith('/') ? `${path}index.html` : path));
        if (file !== root && !file.startsWith(root + sep)) return void res.writeHead(403).end();
        try {
            if (!stored.has(file)) {
                const raw = await readFile(file);
                const ext = extname(file);
                const zip = encoding === 'gzip' && COMPRESSIBLE.has(ext);
                stored.set(file, { body: zip ? gzipSync(raw, { level: 9 }) : raw, zip, type: TYPES[ext] ?? 'application/octet-stream' });
            }
            const { body, zip, type } = stored.get(file);
            const headers = { 'content-type': type, 'content-length': body.length, 'cache-control': cache ? 'public, max-age=3600' : 'no-store' };
            if (zip) headers['content-encoding'] = 'gzip';
            res.writeHead(200, headers);
            res.end(body);
            counters.bytes += body.length;
            counters.paths.push(path);
        } catch {
            res.writeHead(404).end();
        }
    });
    if (proxy) {
        server.on('upgrade', (req, socket) => {
            if (!req.url.startsWith(proxy.prefix)) return void socket.destroy();
            const up = connect(Number(target.port), target.hostname, () => {
                const head = [`${req.method} ${req.url} HTTP/1.1`];
                for (const [k, v] of Object.entries({ ...req.headers, host: target.host, authorization: `Bearer ${proxy.token}` })) head.push(`${k}: ${v}`);
                up.write(`${head.join('\r\n')}\r\n\r\n`);
                socket.pipe(up);
                up.pipe(socket);
            });
            up.on('error', () => socket.destroy());
            socket.on('error', () => up.destroy());
        });
    }
    return new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, '127.0.0.1', () => {
            const url = `http://127.0.0.1:${server.address().port}`;
            resolve({ server, url, stats: () => ({ ...counters, paths: [...counters.paths] }), close: () => server.close() });
        });
    });
}

/** What a result has to say about the machine it came from: cores, memory, browser, and the GL renderer the page got. */
export async function machineInfo(browser, page) {
    const gl = await page.evaluate(() => {
        const c = document.createElement('canvas');
        const g = c.getContext('webgl2') ?? c.getContext('webgl');
        if (!g) return 'no WebGL';
        const ext = g.getExtension('WEBGL_debug_renderer_info');
        return ext ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL) : g.getParameter(g.RENDERER);
    });
    const cores = cpus();
    return {
        cpu: `${cores.length} cores, ${cores[0]?.model ?? 'unknown model'}`,
        memoryGiB: Math.round(totalmem() / 2 ** 30),
        node: process.version,
        chromium: browser.version(),
        glRenderer: gl,
        softwareGl: /swiftshader|llvmpipe|software/i.test(gl),
    };
}
