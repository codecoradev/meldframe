// Tests of the guarded proxy of the Rune web app's server (proxy.mjs), with a made-up upstream: the rules of the guard, the
// token that is ours and never the browser's, the WebSocket upgrade, and the sockets a test can cut.
//   node --test frontends/rune/apps/web-rune/scripts/proxy.test.mjs
import assert from 'node:assert/strict';
import { createServer, request } from 'node:http';
import { connect } from 'node:net';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { checkTarget, checkToken, findToken, guardRequest, isProxied, resolveProxy, upstreamHeaders } from './proxy.mjs';
import { serve } from './serve.mjs';

// Throwaway values, built so that no secret scanner mistakes them for one.
const TOKEN = 'x'.repeat(24);
const BROWSER = 'y'.repeat(24);

test('the guard answers only to its own loopback address, to the page, and takes writes only as JSON', () => {
    const ok = { host: '127.0.0.1:8090', method: 'GET' };
    assert.equal(guardRequest(ok, 8090), null);
    assert.equal(guardRequest({ ...ok, secFetchSite: 'same-origin', origin: 'http://127.0.0.1:8090' }, 8090), null);
    assert.equal(guardRequest({ ...ok, secFetchSite: 'none' }, 8090), null);
    assert.equal(guardRequest({ ...ok, method: 'POST', contentType: 'application/json; charset=utf-8' }, 8090), null);
    for (const host of [undefined, 'evil.example:8090', '127.0.0.1:9999', '127.0.0.1', '10.0.0.5:8090']) {
        assert.equal(guardRequest({ ...ok, host }, 8090)?.status, 403, String(host));
    }
    assert.equal(guardRequest({ ...ok, secFetchSite: 'cross-site' }, 8090)?.status, 403);
    assert.equal(guardRequest({ ...ok, secFetchSite: 'same-site' }, 8090)?.status, 403);
    assert.equal(guardRequest({ ...ok, origin: 'http://evil.example' }, 8090)?.status, 403);
    assert.equal(guardRequest({ ...ok, upgrade: true }, 8090)?.status, 403, 'a WebSocket with no Origin');
    assert.equal(guardRequest({ ...ok, upgrade: true, origin: 'http://127.0.0.1:8090' }, 8090), null);
    assert.equal(guardRequest({ ...ok, method: 'POST', contentType: 'text/plain' }, 8090)?.status, 415);
    assert.equal(guardRequest({ ...ok, method: 'POST' }, 8090)?.status, 415);
});

test('what is proxied is /v1 and nothing that only starts with it', () => {
    for (const url of ['/v1', '/v1/', '/v1/health', '/v1?x=1']) assert.ok(isProxied(url), url);
    for (const url of ['/v1x', '/', '/app.js', '/v', undefined]) assert.ok(!isProxied(url), String(url));
});

test('the target is loopback unless the owner allows another, and the token must fit a header', () => {
    assert.deepEqual(checkTarget('http://127.0.0.1:8080', undefined), {});
    assert.deepEqual(checkTarget('http://localhost:1', undefined), {});
    assert.deepEqual(checkTarget('http://[::1]:1', undefined), {});
    assert.match(checkTarget('http://example.com:8080', undefined).error, /not on this machine/);
    assert.match(checkTarget('http://example.com:8080', '0').error, /not on this machine/);
    assert.match(checkTarget('http://example.com:8080', '1').warning, /clear text/);
    assert.match(checkTarget('https://127.0.0.1', undefined).error, /http/);
    assert.match(checkTarget('nonsense', undefined).error, /not a URL/);
    assert.equal(checkToken(undefined), undefined);
    assert.equal(checkToken(TOKEN), undefined);
    for (const bad of ['a b', 'a\nb', 'é']) {
        const message = checkToken(bad);
        assert.ok(message && !message.includes(bad), `a message that does not repeat the token: ${message}`);
    }
});

test('the token is MELDFRAME_WEB_TOKEN, else the nearest .dev-token up to the repository root', () => {
    const root = mkdtempSync(join(tmpdir(), 'webrune-token-'));
    try {
        const repo = join(root, 'repo');
        const deep = join(repo, 'a', 'b');
        mkdirSync(join(repo, '.git'), { recursive: true });
        mkdirSync(deep, { recursive: true });
        writeFileSync(join(root, '.dev-token'), 'above-the-repository\n');
        assert.equal(findToken(deep), undefined, 'a file above the repository root is not looked for');
        writeFileSync(join(repo, '.dev-token'), `  ${TOKEN}\n`);
        assert.equal(findToken(deep), TOKEN);
        writeFileSync(join(repo, 'a', '.dev-token'), 'nearer');
        assert.equal(findToken(deep), 'nearer');
        writeFileSync(join(repo, 'a', 'b', '.dev-token'), 'z'.repeat(5000));
        assert.equal(findToken(deep)?.length, 1024, 'read up to 1 KiB');
        const env = { MELDFRAME_WEB_TOKEN: BROWSER, MELDFRAME_SERVER: ' http://127.0.0.1:9 ' };
        assert.deepEqual(resolveProxy(env, deep), { target: 'http://127.0.0.1:9', token: BROWSER, error: undefined, warning: undefined });
        assert.equal(resolveProxy({ MELDFRAME_WEB_TOKEN: '' }, deep).token.length, 1024, 'an empty variable is unset');
        assert.equal(resolveProxy({}, deep).target, 'http://127.0.0.1:8080');
    } finally {
        rmSync(root, { recursive: true, force: true });
    }
});

test('the headers sent upstream carry our token and never the browser credentials', () => {
    const sent = { Authorization: `Bearer ${BROWSER}`, cookie: 'a=b', host: '127.0.0.1:8090', 'content-type': 'application/json', connection: 'keep-alive' };
    const out = upstreamHeaders(sent, TOKEN, '127.0.0.1:8080', false);
    assert.deepEqual(out, { 'content-type': 'application/json', host: '127.0.0.1:8080', authorization: `Bearer ${TOKEN}` });
    const none = upstreamHeaders(sent, undefined, '127.0.0.1:8080', false);
    assert.equal(none.authorization, undefined, 'no token: no Authorization, not the browser one');
    assert.equal(upstreamHeaders({ connection: 'Upgrade', upgrade: 'websocket' }, TOKEN, 'h', true).connection, 'Upgrade');
});

/** A made-up Meldframe server: records the requests it gets, answers JSON, and takes WebSocket upgrades (a raw echo). */
async function upstream({ refuseUpgrade = false } = {}) {
    const seen = [];
    const server = createServer((req, res) => {
        const chunks = [];
        req.on('data', (c) => chunks.push(c));
        req.on('end', () => {
            seen.push({ method: req.method, url: req.url, headers: req.headers, body: Buffer.concat(chunks).toString() });
            res.writeHead(req.url.endsWith('/nope') ? 401 : 200, { 'content-type': 'application/json' }).end('{"ok":true}');
        });
    });
    server.on('upgrade', (req, socket) => {
        seen.push({ method: req.method, url: req.url, headers: req.headers, upgrade: true });
        if (refuseUpgrade) return void socket.end('HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n');
        socket.write('HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: websocket\r\n\r\n');
        socket.on('data', (d) => socket.write(d));
        socket.on('error', () => {});
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    return { server, seen, url: `http://127.0.0.1:${server.address().port}` };
}

const send = (port, { method = 'GET', path = '/v1/health', headers = {}, body } = {}) =>
    new Promise((resolve, reject) => {
        const req = request({ host: '127.0.0.1', port, method, path, headers: { host: `127.0.0.1:${port}`, ...headers } }, (res) => {
            const chunks = [];
            res.on('data', (c) => chunks.push(c));
            res.on('end', () => resolve({ status: res.statusCode, body: Buffer.concat(chunks).toString(), headers: res.headers }));
        });
        req.on('error', reject);
        req.end(body);
    });

test('a request to /v1 reaches the server with our token, the browser one replaced, and the guard refuses the rest', async () => {
    const up = await upstream();
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: up.url, token: TOKEN });
    const port = web.address().port;
    try {
        const ok = await send(port, { headers: { authorization: `Bearer ${BROWSER}`, cookie: 'a=b', 'sec-fetch-site': 'same-origin' } });
        assert.deepEqual([ok.status, ok.body], [200, '{"ok":true}']);
        assert.equal(up.seen[0].headers.authorization, `Bearer ${TOKEN}`);
        assert.equal(up.seen[0].headers.cookie, undefined);
        assert.equal(up.seen[0].headers.host, new URL(up.url).host);

        const post = await send(port, { method: 'POST', path: '/v1/files/f/tools/apply_commands', headers: { 'content-type': 'application/json' }, body: '{"a":1}' });
        assert.equal(post.status, 200);
        assert.equal(up.seen[1].body, '{"a":1}');

        // The status of the server is the page's to read: a refused token is a 401 there.
        assert.equal((await send(port, { path: '/v1/files/nope' })).status, 401);

        const before = up.seen.length;
        assert.equal((await send(port, { headers: { host: 'evil.example' } })).status, 403);
        assert.equal((await send(port, { headers: { 'sec-fetch-site': 'cross-site' } })).status, 403);
        assert.equal((await send(port, { method: 'POST', headers: { 'content-type': 'text/plain' }, body: 'x' })).status, 415);
        assert.equal(up.seen.length, before, 'a refused request never reaches the server');

        // What is not /v1 is the static server's: here an empty folder.
        assert.equal((await send(port, { path: '/app.js' })).status, 404);
    } finally {
        web.close();
        up.server.close();
    }
});

test('a server that is not there is a 502 that does not repeat the token', async () => {
    const dead = createServer();
    await new Promise((r) => dead.listen(0, '127.0.0.1', r));
    const url = `http://127.0.0.1:${dead.address().port}`;
    await new Promise((r) => dead.close(r));
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: url, token: TOKEN });
    try {
        const answer = await send(web.address().port);
        assert.equal(answer.status, 502);
        assert.ok(!answer.body.includes(TOKEN));
    } finally {
        web.close();
    }
});

/** A WebSocket upgrade request by hand; resolves to the socket and the head of the answer. */
function upgrade(port, { origin = `http://127.0.0.1:${port}`, path = '/v1/live/f?after=3' } = {}) {
    return new Promise((resolve, reject) => {
        const socket = connect(port, '127.0.0.1');
        let head = '';
        socket.setEncoding('latin1');
        socket.once('error', reject);
        socket.on('data', function onData(chunk) {
            head += chunk;
            if (head.includes('\r\n\r\n')) {
                socket.off('data', onData);
                resolve({ socket, head });
            }
        });
        const lines = [`GET ${path} HTTP/1.1`, `Host: 127.0.0.1:${port}`, 'Connection: Upgrade', 'Upgrade: websocket', 'Sec-WebSocket-Version: 13', 'Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==', `Authorization: Bearer ${BROWSER}`];
        if (origin) lines.push(`Origin: ${origin}`);
        socket.write(`${lines.join('\r\n')}\r\n\r\n`);
    });
}

test('a WebSocket upgrade is guarded, forwarded with our token, piped both ways and cut on demand', async () => {
    const up = await upstream();
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: up.url, token: TOKEN });
    const port = web.address().port;
    try {
        const noOrigin = await upgrade(port, { origin: '' });
        assert.match(noOrigin.head, /^HTTP\/1.1 403/);
        const elsewhere = await upgrade(port, { origin: 'http://evil.example' });
        assert.match(elsewhere.head, /^HTTP\/1.1 403/);
        assert.equal(up.seen.length, 0);

        const { socket, head } = await upgrade(port);
        assert.match(head, /^HTTP\/1.1 101/);
        assert.equal(up.seen[0].url, '/v1/live/f?after=3', 'the cursor reaches the server');
        assert.equal(up.seen[0].headers.authorization, `Bearer ${TOKEN}`);
        const echoed = new Promise((r) => socket.once('data', (d) => r(String(d))));
        socket.write('hello');
        assert.equal(await echoed, 'hello');
        const closed = new Promise((r) => socket.once('close', r));
        web.cutSockets();
        await closed;
    } finally {
        web.close();
        up.server.close();
    }
});

test('an upgrade the server refuses is handed to the page as it is', async () => {
    const up = await upstream({ refuseUpgrade: true });
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: up.url, token: TOKEN });
    try {
        const { socket, head } = await upgrade(web.address().port);
        assert.match(head, /^HTTP\/1.1 401/);
        socket.destroy();
    } finally {
        web.close();
        up.server.close();
    }
});

/** The static server on an empty folder, with a made-up upstream behind it that `handler` writes the answers of. */
async function withProxy(handler, run, config = {}) {
    const seen = [];
    const up = createServer((req, res) => handler(req, res, seen));
    await new Promise((r) => up.listen(0, '127.0.0.1', r));
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: `http://127.0.0.1:${up.address().port}`, token: TOKEN, ...config });
    try {
        await run(web.address().port, seen, up);
    } finally {
        web.close();
        up.closeAllConnections();
        up.close();
    }
}

const MARKER = 'x-meldframe-proxy';

test('an answer the proxy makes up because the server did not answer carries the marker, whatever went wrong', async () => {
    // A server that is down, one that resets the socket mid-request, one that never answers: each is a 502 or 504 with the marker,
    // so the page treats it as a lost connection and not as the server refusing an op.
    const dead = createServer();
    await new Promise((r) => dead.listen(0, '127.0.0.1', r));
    const url = `http://127.0.0.1:${dead.address().port}`;
    await new Promise((r) => dead.close(r));
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: url, token: TOKEN });
    try {
        const down = await send(web.address().port, { method: 'POST', path: '/v1/files/f/tools/apply_commands', headers: { 'content-type': 'application/json' }, body: '{}' });
        assert.equal(down.status, 502);
        assert.equal(down.headers[MARKER], 'unreachable');
    } finally {
        web.close();
    }
    await withProxy((req) => req.socket.destroy(), async (port) => {
        const reset = await send(port, { method: 'POST', path: '/v1/files/f/tools/apply_commands', headers: { 'content-type': 'application/json' }, body: '{}' });
        assert.equal(reset.status, 502);
        assert.equal(reset.headers[MARKER], 'unreachable');
    });
    await withProxy(() => {}, async (port) => {
        const slow = await send(port, { path: '/v1/files/f' });
        assert.equal(slow.status, 504);
        assert.equal(slow.headers[MARKER], 'unreachable');
    }, { timeoutMs: 150 });
});

test('an answer of the server itself never carries the marker, even a 502 or one that claims to', async () => {
    await withProxy((req, res) => res.writeHead(502, { [MARKER]: 'unreachable', 'content-type': 'application/json' }).end('{"code":"bad_gateway"}'), async (port) => {
        const answer = await send(port, { path: '/v1/files/f' });
        assert.deepEqual([answer.status, answer.body], [502, '{"code":"bad_gateway"}']);
        assert.equal(answer.headers[MARKER], undefined);
    });
});

test('a request is never sent on a socket the server may have closed, and a POST is never sent twice', async () => {
    await withProxy((req, res, seen) => {
        seen.push(req.socket);
        req.resume();
        req.on('end', () => res.writeHead(200, { 'content-length': 2 }).end('{}'));
    }, async (port, seen) => {
        for (let i = 0; i < 3; i++) await send(port, { path: '/v1/files/f' });
        assert.equal(new Set(seen).size, 3, 'each request has a connection of its own: nothing to go stale');
        const before = seen.length;
        await send(port, { method: 'POST', path: '/v1/files/f/tools/apply_commands', headers: { 'content-type': 'application/json' }, body: '{}' });
        assert.equal(seen.length, before + 1);
    });
    // The server resets the connection of a POST: the page is told once, the proxy does not try again.
    await withProxy((req, res, seen) => {
        seen.push(req.method);
        req.socket.destroy();
    }, async (port, seen) => {
        const answer = await send(port, { method: 'POST', path: '/v1/files/f/tools/apply_commands', headers: { 'content-type': 'application/json' }, body: '{"a":1}' });
        assert.equal(answer.status, 502);
        await new Promise((r) => setTimeout(r, 200));
        assert.deepEqual(seen, ['POST']);
    });
});

test('what the browser says about the client address does not reach the server', async () => {
    const forged = { 'x-forwarded-for': '1.2.3.4', 'x-forwarded-host': 'evil.example', 'x-forwarded-proto': 'https', 'x-forwarded-port': '1', 'x-real-ip': '1.2.3.4', forwarded: 'for=1.2.3.4', [MARKER]: 'unreachable' };
    for (const name of Object.keys(forged)) assert.equal(upstreamHeaders(forged, TOKEN, 'h', false)[name], undefined, name);
    await withProxy((req, res, seen) => {
        seen.push(req.headers);
        res.writeHead(200).end('{}');
    }, async (port, seen) => {
        await send(port, { headers: forged });
        for (const name of Object.keys(forged)) assert.equal(seen[0][name], undefined, name);
    });
});

test('a request the page cannot make never stops the server, and the guards come before the path', async () => {
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: 'http://127.0.0.1:9', token: TOKEN });
    const port = web.address().port;
    try {
        for (const path of ['/%', '/%zz', '/%00', '/..%2f', '/%2e%2e/%2e%2e/etc/passwd', '/v1/%zz', '/a%c0%af']) {
            const answer = await send(port, { path });
            assert.ok([400, 403, 404, 502].includes(answer.status) && answer.status !== 200, `${path} ${answer.status}`);
        }
        assert.equal((await send(port, { path: '/%zz' })).status, 400);
        assert.equal((await send(port, { path: '/%00' })).status, 400);
        assert.equal((await send(port, { path: '/..%2f' })).status, 403);
        // A page of another origin (a rebinding host name, a cross-site image) gets nothing, not even the static files.
        assert.equal((await send(port, { path: '/index.html', headers: { host: 'evil.example' } })).status, 403);
        assert.equal((await send(port, { path: '/index.html', headers: { 'sec-fetch-site': 'cross-site' } })).status, 403);
        assert.equal((await send(port, { path: '/%zz', headers: { host: 'evil.example' } })).status, 403, 'the guard is first');
        assert.equal((await send(port, { path: '/index.html' })).status, 404, 'and the server is still there');
    } finally {
        web.close();
    }
});

test('an upgrade the server refuses with a chunked body reaches the page decoded, with no transfer encoding', async () => {
    const up = createServer();
    up.on('upgrade', (req, socket) => {
        socket.end('HTTP/1.1 401 Unauthorized\r\ntransfer-encoding: chunked\r\ncontent-type: application/json\r\n\r\n8\r\n{"code":\r\n5\r\n"no"}\r\n0\r\n\r\n');
    });
    await new Promise((r) => up.listen(0, '127.0.0.1', r));
    const web = await serve(mkdtempSync(join(tmpdir(), 'webrune-static-')), 0, { target: `http://127.0.0.1:${up.address().port}`, token: TOKEN });
    try {
        const { socket, head } = await upgrade(web.address().port);
        assert.match(head, /^HTTP\/1.1 401/);
        assert.doesNotMatch(head.toLowerCase(), /transfer-encoding/);
        let rest = head.slice(head.indexOf('\r\n\r\n') + 4);
        socket.on('data', (d) => (rest += d));
        await new Promise((r) => socket.once('close', r));
        assert.equal(rest, '{"code":"no"}');
    } finally {
        web.close();
        up.close();
    }
});
