// Tests of the dev proxy (E8.4.2): a fake server stands behind it, a plain HTTP client in front. Run: `node --test scripts/proxy.test.mjs`
// (`just web-rune-proxy-test`). No browser, no build, no Meldframe server.
import assert from 'node:assert/strict';
import { createServer, request } from 'node:http';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { after, before, describe, test } from 'node:test';
import { findTokenFile, repoRoot, start } from './proxy.mjs';

const TOKEN = 'a-development-token-of-32-bytes!!';

/** What the fake server was asked, last request first in `seen`, and how it answers `/v1/...`. */
const seen = [];
const gzipped = gzipSync('{"seq":3,"nodes":[]}');
const upstream = createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
        seen.push({ method: req.method, url: req.url, headers: req.headers, body: Buffer.concat(chunks).toString() });
        if (req.url === '/v1/files/gz') {
            res.writeHead(200, { 'content-type': 'application/json', 'content-encoding': 'gzip' }).end(gzipped);
        } else if (req.url === '/v1/files/missing') {
            res.writeHead(404, { 'content-type': 'application/json' }).end('{"error":{"code":"not_found"}}');
        } else {
            res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ url: req.url }));
        }
    });
});
// A WebSocket handshake the fake server accepts, then echoes the bytes it gets.
/** Upgraded sockets are no longer the servers' to close: the tests keep them and destroy them at the end, so a run that fails ends. */
const upgraded = new Set();
upstream.on('upgrade', (req, socket) => {
    upgraded.add(socket);
    seen.push({ method: req.method, url: req.url, headers: req.headers, upgrade: true });
    socket.write('HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: websocket\r\n\r\n');
    socket.on('data', (d) => socket.write(`echo:${d}`));
});

let proxy;
let port;
let sibling;
let dead;
before(async () => {
    await new Promise((resolve) => upstream.listen(0, '127.0.0.1', resolve));
    const dir = mkdtempSync(join(tmpdir(), 'proxy-test-'));
    // A folder beside the served one whose name starts with the served one's: a check on the prefix of the path alone lets it in.
    mkdirSync(`${dir}-secret`);
    writeFileSync(join(`${dir}-secret`, 'x.txt'), 'not for the page');
    sibling = `${dir.split('/').pop()}-secret`;
    writeFileSync(join(dir, 'index.html'), '<!doctype html><title>page</title>');
    writeFileSync(join(dir, 'unsupported.css'), 'body{}');
    proxy = await start({ dir, port: 0, server: `http://127.0.0.1:${upstream.address().port}`, token: TOKEN });
    port = proxy.address().port;
    // A port nothing listens on: a server that is down.
    const probe = createServer();
    await new Promise((resolve) => probe.listen(0, '127.0.0.1', resolve));
    dead = probe.address().port;
    await new Promise((resolve) => probe.close(resolve));
});
after(() => {
    // The clients keep their connections: close them, or the process waits for them.
    for (const server of [proxy, upstream]) {
        server.close();
        server.closeAllConnections();
    }
    for (const socket of upgraded) socket.destroy();
});

/** One request to the proxy with exactly the headers given (a plain client adds none of a browser's). */
function call(path, { method = 'GET', headers = {}, body, target = port } = {}) {
    return new Promise((resolve, reject) => {
        const req = request({ host: '127.0.0.1', port: target, path, method, headers }, (res) => {
            const chunks = [];
            res.on('data', (c) => chunks.push(c));
            res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(chunks) }));
        });
        req.on('error', reject);
        req.end(body);
    });
}

describe('the requests of /v1', () => {
    test('a GET reaches the server with the token and the server answers as it is', async () => {
        seen.length = 0;
        const answer = await call('/v1/files/f1?x=1');
        assert.equal(answer.status, 200);
        assert.deepEqual(JSON.parse(answer.body), { url: '/v1/files/f1?x=1' });
        assert.equal(seen[0].headers.authorization, `Bearer ${TOKEN}`);
        assert.equal(seen[0].headers.host, `127.0.0.1:${upstream.address().port}`);
    });

    test('the token is the proxy: a credential of the page is replaced, a cookie is not forwarded', async () => {
        seen.length = 0;
        await call('/v1/health', { headers: { authorization: 'Bearer from-the-page', cookie: 'a=b' } });
        assert.equal(seen[0].headers.authorization, `Bearer ${TOKEN}`);
        assert.equal(seen[0].headers.cookie, undefined);
    });

    test('hop-by-hop headers of the client do not end the request (they made the proxy answer 502)', async () => {
        for (const headers of [{ 'keep-alive': 'timeout=5' }, { upgrade: 'h2c' }, { te: 'trailers' }, { 'proxy-connection': 'keep-alive' }]) {
            seen.length = 0;
            const answer = await call('/v1/health', { headers });
            assert.equal(answer.status, 200, JSON.stringify(headers));
            assert.equal(seen[0].headers['keep-alive'], undefined, JSON.stringify(headers));
            assert.equal(seen[0].headers.upgrade, undefined, JSON.stringify(headers));
        }
    });

    test('a gzip answer is passed on as it came, with its header (it was passed decoded, under a header that said gzip)', async () => {
        const answer = await call('/v1/files/gz', { headers: { 'accept-encoding': 'gzip' } });
        assert.equal(answer.headers['content-encoding'], 'gzip');
        assert.deepEqual(answer.body, gzipped);
    });

    test('a refusal of the server reaches the page with its status and body', async () => {
        const answer = await call('/v1/files/missing');
        assert.equal(answer.status, 404);
        assert.match(answer.body.toString(), /not_found/);
    });

    test('a POST carries its body and content type', async () => {
        seen.length = 0;
        const body = JSON.stringify({ ops: [{ key: 'k' }] });
        const answer = await call('/v1/files/f1/tools/apply_commands', { method: 'POST', headers: { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) }, body });
        assert.equal(answer.status, 200);
        assert.equal(seen[0].method, 'POST');
        assert.equal(seen[0].body, body);
        assert.equal(seen[0].headers['content-type'], 'application/json');
    });

    test('a server that is down is a 502 that says so, and the answer holds no token', async () => {
        const down = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${dead}`, token: TOKEN });
        try {
            const answer = await call('/v1/health', { target: down.address().port });
            assert.equal(answer.status, 502);
            assert.equal(answer.headers['x-meldframe-proxy'], 'unreachable');
            assert.ok(!JSON.stringify(answer).includes(TOKEN));
        } finally {
            down.close();
            down.closeAllConnections();
        }
    });
});

describe('whose request it is', () => {
    test('a request that is not the page\'s own gets no token: another host, another site, another origin', async () => {
        seen.length = 0;
        const own = `http://127.0.0.1:${port}`;
        const refused = [
            { host: 'example.com' },
            { host: `127.0.0.1:${port + 1}` },
            { 'sec-fetch-site': 'cross-site' },
            // A page of the same site (another port of this host) is another origin, and the token is not for it.
            { 'sec-fetch-site': 'same-site' },
            { origin: 'http://evil.example' },
            // An origin that only starts like the page's own.
            { origin: 'http://127.0.0.1' },
            { origin: `${own}0` },
            { origin: `${own}.evil.example` },
            { origin: `https://127.0.0.1:${port}` },
        ];
        for (const headers of refused) {
            const answer = await call('/v1/files/f1', { headers });
            assert.equal(answer.status, 403, JSON.stringify(headers));
        }
        assert.equal(seen.length, 0);
        // The page's own: a same-origin fetch, the address bar (`none`), and the Host that is `localhost`.
        for (const headers of [{ 'sec-fetch-site': 'same-origin', origin: own }, { 'sec-fetch-site': 'none' }, { host: `localhost:${port}` }]) {
            assert.equal((await call('/v1/files/f1', { headers })).status, 200, JSON.stringify(headers));
        }
    });

    test('a WebSocket that is not the page\'s own gets no token either', async () => {
        seen.length = 0;
        const own = `http://127.0.0.1:${port}`;
        for (const headers of [{ origin: 'http://evil.example' }, { origin: `${own}0` }, { 'sec-fetch-site': 'same-site' }, { host: 'example.com' }]) {
            const status = await new Promise((resolve, reject) => {
                const req = request({
                    host: '127.0.0.1',
                    port,
                    path: '/v1/live/f1?after=0',
                    headers: { connection: 'Upgrade', upgrade: 'websocket', 'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==', 'sec-websocket-version': '13', ...headers },
                });
                req.on('upgrade', (res, socket) => {
                    upgraded.add(socket);
                    reject(new Error(`upgraded: ${JSON.stringify(headers)}`));
                });
                req.on('response', (res) => resolve(res.statusCode));
                req.on('error', reject);
                req.end();
            });
            assert.equal(status, 403, JSON.stringify(headers));
        }
        assert.equal(seen.length, 0);
    });
});

describe('where the token is', () => {
    /** A folder tree like a checkout: `.git` at the root, a few levels down to where the scripts are. */
    function checkout({ git = 'folder' } = {}) {
        const parent = mkdtempSync(join(tmpdir(), 'token-test-'));
        const root = join(parent, 'checkout');
        mkdirSync(root);
        if (git === 'folder') mkdirSync(join(root, '.git'));
        else writeFileSync(join(root, '.git'), 'gitdir: elsewhere');
        const scripts = join(root, 'frontends', 'rune', 'apps', 'web-rune', 'scripts');
        mkdirSync(scripts, { recursive: true });
        return { parent, root, scripts };
    }

    test('`just dev` writes it at the root of the repository, and that is where the scripts look, five levels up', () => {
        const { root, scripts } = checkout();
        writeFileSync(join(root, '.dev-token'), 'a-token-of-the-dev-server\n');
        assert.equal(findTokenFile(scripts), join(root, '.dev-token'));
    });

    test('a worktree has a .git file, not a folder, and its root is found the same way', () => {
        const { root, scripts } = checkout({ git: 'file' });
        assert.equal(repoRoot(scripts), root);
        writeFileSync(join(root, '.dev-token'), 'a-token-of-the-dev-server\n');
        assert.equal(findTokenFile(scripts), join(root, '.dev-token'));
    });

    test('a .dev-token that is a folder is not the token: the search goes on', () => {
        const { root, scripts } = checkout();
        writeFileSync(join(root, '.dev-token'), 'the-root-token-0000');
        mkdirSync(join(root, 'frontends', '.dev-token'));
        assert.equal(findTokenFile(scripts), join(root, '.dev-token'));
    });

    test('the nearest token wins, and there is none above the repository', () => {
        const { root, scripts } = checkout();
        const near = join(root, 'frontends');
        writeFileSync(join(root, '.dev-token'), 'the-root-token-0000');
        writeFileSync(join(near, '.dev-token'), 'the-near-token-000');
        assert.equal(findTokenFile(scripts), join(near, '.dev-token'));
        const bare = checkout();
        // A token in the folder that holds the checkout is not the checkout's.
        writeFileSync(join(bare.parent, '.dev-token'), 'not-the-checkouts-token');
        assert.equal(findTokenFile(bare.scripts), undefined);
    });
});

describe('the WebSocket of /v1', () => {
    test('an upgrade reaches the server with the token and the bytes go both ways', async () => {
        seen.length = 0;
        const echoed = await new Promise((resolve, reject) => {
            const req = request({
                host: '127.0.0.1',
                port,
                path: '/v1/live/f1?after=0',
                headers: { connection: 'Upgrade', upgrade: 'websocket', 'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==', 'sec-websocket-version': '13', origin: `http://127.0.0.1:${port}` },
            });
            req.on('upgrade', (res, socket) => {
                upgraded.add(socket);
                assert.equal(res.statusCode, 101);
                socket.once('data', (d) => {
                    socket.destroy();
                    resolve(String(d));
                });
                socket.write('ping');
            });
            req.on('error', reject);
            req.end();
        });
        assert.equal(echoed, 'echo:ping');
        assert.equal(seen[0].upgrade, true);
        assert.equal(seen[0].headers.authorization, `Bearer ${TOKEN}`);
    });
});

describe('an upgrade that is not a WebSocket', () => {
    test('is refused with a status, not left waiting', async () => {
        const answer = await new Promise((resolve, reject) => {
            const req = request({ host: '127.0.0.1', port, path: '/v1/health', headers: { connection: 'Upgrade, HTTP2-Settings', upgrade: 'h2c', origin: `http://127.0.0.1:${port}` } });
            req.on('upgrade', (res, socket) => {
                upgraded.add(socket);
                reject(new Error('upgraded'));
            });
            req.on('response', (res) => resolve(res.statusCode));
            req.on('error', reject);
            req.end();
        });
        assert.equal(answer, 400);
    });
});

describe('the page', () => {
    test('a file of the folder is served, with the type the browser needs', async () => {
        const html = await call('/');
        assert.equal(html.status, 200);
        assert.match(html.headers['content-type'], /^text\/html/);
        const css = await call('/unsupported.css');
        assert.match(css.headers['content-type'], /^text\/css/);
    });

    test('a path that leaves the folder is refused and one that is not text does not stop the proxy', async () => {
        assert.equal((await call('/..%2f..%2fetc/passwd')).status, 403);
        assert.equal((await call(`/..%2f${sibling}%2fx.txt`)).status, 403);
        assert.equal((await call('/%')).status, 400);
        assert.equal((await call('/')).status, 200);
    });
});

describe('a token that cannot be sent', () => {
    test('is refused when the proxy starts, with words that do not hold the token', async () => {
        const dir = tmpdir();
        const server = `http://127.0.0.1:${dead}`;
        for (const token of ['a-token-with-a\nline-break-in-it', 'a token with spaces in it !!', 'a-token-with-\u00e9-in-it-xx', '']) {
            await assert.rejects(start({ dir, port: 0, server, token }), (error) => /token/.test(error.message) && (token === '' || !error.message.includes(token.slice(0, 8))));
        }
    });
});

describe('the command', () => {
    test('runs through a symlink too (the path it was started by is not the real one)', async () => {
        const link = join(mkdtempSync(join(tmpdir(), 'link-test-')), 'proxy-link.mjs');
        symlinkSync(join(dirname(fileURLToPath(import.meta.url)), 'proxy.mjs'), link);
        const child = spawn(process.execPath, [link, '--port', '0', '--server', `http://127.0.0.1:${dead}`], {
            env: { ...process.env, MELDFRAME_TOKEN: TOKEN },
            stdio: ['ignore', 'pipe', 'ignore'],
        });
        try {
            const line = await new Promise((resolve, reject) => {
                const timer = setTimeout(() => reject(new Error('no word from the command in 10 s')), 10_000);
                child.stdout.on('data', (chunk) => {
                    clearTimeout(timer);
                    resolve(String(chunk));
                });
                child.on('exit', () => reject(new Error('the command ended with nothing to say')));
            });
            assert.match(line, /Rune web app \(live\): http:\/\/127\.0\.0\.1:\d+\//);
        } finally {
            child.kill();
        }
    });
});
