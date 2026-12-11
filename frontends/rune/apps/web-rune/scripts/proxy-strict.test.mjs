// Tests of what the dev proxy refuses and bounds (E8.4.2, the strict slice): writes that are not JSON, a server that does not
// answer in time, headers a page could forge, a WebSocket with no Origin, a connection for each request and where the token may
// be sent. A fake server stands behind the proxy, a plain HTTP client in front; `proxy.test.mjs` has the requests that go
// through. Run: `node --test scripts/proxy-strict.test.mjs` (`just web-rune-proxy-test`). No browser, no build, no Meldframe server.
import assert from 'node:assert/strict';
import { createServer, request } from 'node:http';
import { createServer as tcpServer } from 'node:net';
import { spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, describe, test } from 'node:test';
import { checkTarget, connectHost, start } from './proxy.mjs';

const TOKEN = 'a-development-token-of-32-bytes!!';

/** What the fake server was asked, and how many connections it took (a kept-alive one counts once). */
const seen = [];
let connections = 0;
const upstream = createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
        seen.push({ method: req.method, url: req.url, headers: req.headers });
        if (req.url === '/v1/files/marked') {
            // A server's own answer that carries the proxy's marker: the page must not be able to take it for the proxy's.
            res.writeHead(200, { 'content-type': 'application/json', 'x-meldframe-proxy': 'unreachable', 'x-real-ip': '10.0.0.1' }).end('{}');
        } else {
            res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ url: req.url }));
        }
    });
});
upstream.on('connection', () => (connections += 1));
/** Upgraded sockets are no longer the servers' to close: the tests keep them and destroy them at the end, so a run that fails ends. */
const upgraded = new Set();
upstream.on('upgrade', (req, socket) => {
    upgraded.add(socket);
    seen.push({ method: req.method, url: req.url, headers: req.headers, upgrade: true });
    socket.write('HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: websocket\r\n\r\n');
});

let proxy;
let port;
before(async () => {
    await new Promise((resolve) => upstream.listen(0, '127.0.0.1', resolve));
    proxy = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${upstream.address().port}`, token: TOKEN });
    port = proxy.address().port;
});
after(() => {
    for (const server of [proxy, upstream]) {
        server.close();
        server.closeAllConnections();
    }
    for (const socket of upgraded) socket.destroy();
});

/** One plain HTTP request with the given headers and explicit framing when it has a body. */
function call(path, { method = 'GET', headers = {}, body, target = port, patience = 20_000 } = {}) {
    return new Promise((resolve, reject) => {
        // Node does not automatically frame a DELETE body. Without a length, the server
        // can parse those bytes as another request and reset the socket before the 415 arrives.
        const framed = body === undefined ? headers : { 'content-length': Buffer.byteLength(body), ...headers };
        const req = request({ host: '127.0.0.1', port: target, path, method, headers: framed }, (res) => {
            const chunks = [];
            res.on('data', (c) => chunks.push(c));
            res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(chunks) }));
        });
        req.on('error', reject);
        // A proxy that never answers fails the test where it is, not the run.
        req.setTimeout(patience, () => req.destroy(new Error(`no answer in ${patience} ms`)));
        req.end(body);
    });
}

/** A WebSocket handshake with exactly the headers given on top of the three it needs: the status of a refusal, or 101 and the socket. */
function handshake(headers, target = port) {
    return new Promise((resolve, reject) => {
        const req = request({
            host: '127.0.0.1',
            port: target,
            path: '/v1/live/f1?after=0',
            headers: { connection: 'Upgrade', upgrade: 'websocket', 'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==', 'sec-websocket-version': '13', ...headers },
        });
        req.on('upgrade', (res, socket) => {
            upgraded.add(socket);
            resolve({ status: res.statusCode, socket });
        });
        req.on('response', (res) => resolve({ status: res.statusCode, headers: res.headers }));
        req.on('error', reject);
        // A proxy that never answers the handshake fails the test where it is, not the run.
        req.setTimeout(5_000, () => req.destroy(new Error('no answer to the handshake in 5000 ms')));
        req.end();
    });
}

describe('a write must be JSON', () => {
    test('a write of another type, or of none, is refused with 415 and never reaches the server (a cross-site form cannot send JSON)', async () => {
        seen.length = 0;
        for (const method of ['POST', 'PUT', 'PATCH', 'DELETE']) {
            for (const headers of [{}, { 'content-type': 'text/plain;charset=UTF-8' }, { 'content-type': 'application/x-www-form-urlencoded' }, { 'content-type': 'multipart/form-data; boundary=x' }, { 'content-type': 'text/json' }]) {
                const answer = await call('/v1/files/f1/tools/apply_commands', { method, headers, body: '{}' });
                assert.equal(answer.status, 415, `${method} ${JSON.stringify(headers)}`);
            }
        }
        assert.equal(seen.length, 0);
    });

    test('JSON passes, with a charset or in capitals, on a POST and a PUT; a read needs no type', async () => {
        seen.length = 0;
        for (const [method, type] of [['POST', 'application/json'], ['PUT', 'application/json; charset=utf-8'], ['POST', 'Application/JSON']]) {
            assert.equal((await call('/v1/files/f1/tools/x', { method, headers: { 'content-type': type }, body: '{}' })).status, 200, `${method} ${type}`);
        }
        assert.equal((await call('/v1/files/f1')).status, 200);
        assert.equal((await call('/v1/files/f1', { method: 'HEAD' })).status, 200);
        assert.equal(seen.length, 5);
    });
});

describe('the upload of an image', () => {
    test('POST /v1/assets takes the raw bytes of an image: octet-stream or an image type, and no other write does', async () => {
        seen.length = 0;
        for (const type of ['application/octet-stream', 'image/png', 'image/jpeg', 'image/webp', 'image/gif', 'IMAGE/PNG', 'application/octet-stream; x=1']) {
            assert.equal((await call('/v1/assets', { method: 'POST', headers: { 'content-type': type }, body: 'x' })).status, 200, type);
        }
        assert.equal((await call('/v1/assets?x=1', { method: 'POST', headers: { 'content-type': 'image/png' }, body: 'x' })).status, 200);
        assert.equal(seen.length, 8);
        seen.length = 0;
        const refused = [
            ['POST', '/v1/assets', 'text/plain'],
            ['POST', '/v1/assets', 'application/x-www-form-urlencoded'],
            ['POST', '/v1/assets', 'multipart/form-data; boundary=x'],
            ['POST', '/v1/assets', 'image/svg+xml'],
            ['POST', '/v1/assets', undefined],
            ['PUT', '/v1/assets', 'image/png'],
            ['DELETE', '/v1/assets', 'image/png'],
            ['POST', '/v1/assets/', 'image/png'],
            ['POST', '/v1/assets/' + 'a'.repeat(64), 'image/png'],
            ['POST', '/v1/assetsx', 'image/png'],
            ['POST', '/v1/files/f1/tools/apply_commands', 'application/octet-stream'],
            ['POST', '/v1/files/f1/tools/apply_commands', 'image/png'],
        ];
        for (const [method, path, type] of refused) {
            const headers = type ? { 'content-type': type } : {};
            assert.equal((await call(path, { method, headers, body: 'x' })).status, 415, `${method} ${path} ${type}`);
        }
        assert.equal(seen.length, 0);
    });
});

describe('a server that does not answer in time', () => {
    test('is a 504 that says so, not a request that hangs; the answer holds no token', async () => {
        // A server that accepts the connection and reads the request and then says nothing.
        const held = new Set();
        const silent = tcpServer((socket) => held.add(socket.on('data', () => {}).on('error', () => {})));
        await new Promise((resolve) => silent.listen(0, '127.0.0.1', resolve));
        const slow = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${silent.address().port}`, token: TOKEN, timeoutMs: 300 });
        try {
            const began = Date.now();
            const answer = await call('/v1/files/f1', { target: slow.address().port, patience: 5_000 });
            assert.equal(answer.status, 504);
            assert.equal(answer.headers['x-meldframe-proxy'], 'unreachable');
            assert.ok(!JSON.stringify(answer).includes(TOKEN));
            assert.ok(Date.now() - began < 5_000, 'answered at the timeout, not at the test\'s end');
        } finally {
            slow.close();
            slow.closeAllConnections();
            silent.close();
            for (const socket of held) socket.destroy();
        }
    });

    test('a handshake the server leaves unanswered is a 504 with the marker, not a page that waits for ever', async () => {
        const held = new Set();
        const silent = tcpServer((socket) => held.add(socket.on('data', () => {}).on('error', () => {})));
        await new Promise((resolve) => silent.listen(0, '127.0.0.1', resolve));
        const slow = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${silent.address().port}`, token: TOKEN, timeoutMs: 300 });
        try {
            const began = Date.now();
            const answer = await handshake({ origin: `http://127.0.0.1:${slow.address().port}` }, slow.address().port);
            assert.equal(answer.status, 504);
            assert.equal(answer.headers['x-meldframe-proxy'], 'unreachable');
            assert.ok(Date.now() - began < 4_000, 'answered at the timeout');
        } finally {
            slow.close();
            slow.closeAllConnections();
            silent.close();
            for (const socket of held) socket.destroy();
        }
    });

    test('a socket that is open and quiet after the handshake is not cut by the timeout (a WebSocket is quiet between frames)', async () => {
        const quick = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${upstream.address().port}`, token: TOKEN, timeoutMs: 300 });
        try {
            const { status, socket } = await handshake({ origin: `http://127.0.0.1:${quick.address().port}` }, quick.address().port);
            assert.equal(status, 101);
            let closed = false;
            socket.on('close', () => (closed = true));
            await new Promise((resolve) => setTimeout(resolve, 900));
            assert.equal(closed, false);
        } finally {
            quick.close();
            quick.closeAllConnections();
        }
    });

    test('a handshake to a server that is not there is a 502 with the marker', async () => {
        const probe = createServer();
        await new Promise((resolve) => probe.listen(0, '127.0.0.1', resolve));
        const gone = probe.address().port;
        await new Promise((resolve) => probe.close(resolve));
        const down = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${gone}`, token: TOKEN });
        try {
            const answer = await handshake({ origin: `http://127.0.0.1:${down.address().port}` }, down.address().port);
            assert.equal(answer.status, 502);
            assert.equal(answer.headers['x-meldframe-proxy'], 'unreachable');
        } finally {
            down.close();
            down.closeAllConnections();
        }
    });

    test('a server that went silent halfway through an answer ends the answer; the page does not wait for it for ever', async () => {
        const half = createServer((req, res) => {
            res.writeHead(200, { 'content-type': 'application/json', 'content-length': '1000' });
            res.write('{"seq":');
        });
        await new Promise((resolve) => half.listen(0, '127.0.0.1', resolve));
        const slow = await start({ dir: tmpdir(), port: 0, server: `http://127.0.0.1:${half.address().port}`, token: TOKEN, timeoutMs: 300 });
        try {
            const outcome = await new Promise((resolve) => {
                const req = request({ host: '127.0.0.1', port: slow.address().port, path: '/v1/files/f1' }, (res) => {
                    res.on('data', () => {});
                    res.on('end', () => resolve('ended'));
                    res.on('aborted', () => resolve('aborted'));
                    res.on('error', () => resolve('error'));
                });
                req.on('error', () => resolve('error'));
                req.end();
                setTimeout(() => resolve('still waiting'), 5_000).unref();
            });
            assert.notEqual(outcome, 'still waiting');
        } finally {
            slow.close();
            slow.closeAllConnections();
            half.close();
            half.closeAllConnections();
        }
    });
});

describe('what the page could forge', () => {
    const FORGED = {
        'x-forwarded-for': '10.0.0.9',
        'x-forwarded-host': 'evil.example',
        'x-forwarded-proto': 'https',
        'x-forwarded-port': '443',
        'x-forwarded-server': 'evil.example',
        forwarded: 'for=10.0.0.9;host=evil.example',
        'x-real-ip': '10.0.0.9',
        'x-meldframe-proxy': 'unreachable',
    };

    test('headers that say where a request came from are the proxy\'s to say: none of the page\'s reach the server', async () => {
        seen.length = 0;
        await call('/v1/files/f1', { headers: FORGED });
        for (const name of Object.keys(FORGED)) assert.equal(seen[0].headers[name], undefined, name);
        // The headers that are not forged still go through.
        await call('/v1/files/f1', { headers: { accept: 'application/json', 'x-trace': 'a' } });
        assert.equal(seen[1].headers.accept, 'application/json');
        assert.equal(seen[1].headers['x-trace'], 'a');
    });

    test('nor does one reach the server in the handshake of a WebSocket', async () => {
        seen.length = 0;
        const { status } = await handshake({ origin: `http://127.0.0.1:${port}`, ...FORGED });
        assert.equal(status, 101);
        for (const name of Object.keys(FORGED)) assert.equal(seen[0].headers[name], undefined, name);
    });

    test('the marker of an answer the proxy made up is not the server\'s to put on its own answer', async () => {
        const answer = await call('/v1/files/marked');
        assert.equal(answer.status, 200);
        assert.equal(answer.headers['x-meldframe-proxy'], undefined);
        assert.equal(answer.headers['x-real-ip'], undefined);
    });
});

describe('a WebSocket needs the page as its origin', () => {
    test('a handshake with no Origin is refused (a browser always sends one), with the page\'s own it goes through', async () => {
        seen.length = 0;
        assert.equal((await handshake({})).status, 403);
        assert.equal(seen.length, 0);
        assert.equal((await handshake({ origin: `http://127.0.0.1:${port}` })).status, 101);
    });
});

describe('a connection for each request', () => {
    test('is made to the server: a kept-alive one the server has closed meanwhile would fail a POST that must never be sent twice', async () => {
        const before = connections;
        for (let i = 0; i < 3; i += 1) await call('/v1/files/f1');
        assert.equal(connections - before, 3);
    });
});

describe('where the proxy may send the token', () => {
    test('an address that is not http or not on this machine is refused unless the owner allowed it', () => {
        assert.equal(checkTarget('http://127.0.0.1:8080', false), undefined);
        assert.equal(checkTarget('http://localhost:8080', false), undefined);
        assert.equal(checkTarget('http://[::1]:8080', false), undefined);
        assert.match(checkTarget('https://127.0.0.1:8080', false), /http/);
        assert.match(checkTarget('https://example.com', true), /http/);
        assert.match(checkTarget('ftp://127.0.0.1', false), /http/);
        assert.match(checkTarget('http://example.com:8080', false), /not on this machine/);
        // A host that only looks like a loopback one.
        assert.match(checkTarget('http://127.0.0.1.evil.example', false), /not on this machine/);
        assert.match(checkTarget('http://localhost.evil.example', false), /not on this machine/);
        assert.equal(checkTarget('http://example.com:8080', true), undefined);
        assert.match(checkTarget('not a url', false), /not an address/);
    });

    test('is checked when the proxy starts, not only by the command: nothing starts for a target that would get the token in the clear', async () => {
        const dir = tmpdir();
        // A proxy that starts when it must not is closed, so that a failure ends the run instead of holding it.
        const refuses = async (server, words) => {
            const started = await start({ dir, port: 0, server, token: TOKEN }).catch((error) => error);
            if (started instanceof Error) return assert.match(started.message, words);
            started.close();
            return assert.fail(`started for ${server}`);
        };
        await refuses('http://example.com:8080', /not on this machine/);
        await refuses('https://127.0.0.1:8080', /http/);
        const remote = await start({ dir, port: 0, server: 'http://example.com:8080', token: TOKEN, allowRemote: true });
        remote.close();
    });

    test('an IPv6 loopback address is dialled without its brackets (they made the lookup of "[::1]" fail)', () => {
        assert.equal(connectHost(new URL('http://[::1]:8080')), '::1');
        assert.equal(connectHost(new URL('http://127.0.0.1:8080')), '127.0.0.1');
        assert.equal(connectHost(new URL('http://localhost')), 'localhost');
    });

    test('the command refuses it too, with the owner\'s switch named, and exits non-zero', async () => {
        const run = (env) =>
            new Promise((resolve) => {
                const child = spawn(process.execPath, [join(dirname(fileURLToPath(import.meta.url)), 'proxy.mjs'), '--port', '0', '--server', 'http://example.com:9'], {
                    env: { ...process.env, MELDFRAME_TOKEN: TOKEN, ...env },
                    stdio: ['ignore', 'ignore', 'pipe'],
                });
                let err = '';
                child.stderr.on('data', (c) => (err += c));
                child.on('exit', (code) => resolve({ code, err }));
                setTimeout(() => child.kill(), 5_000).unref();
            });
        const refused = await run({});
        assert.equal(refused.code, 1);
        assert.match(refused.err, /MELDFRAME_WEB_ALLOW_REMOTE=1/);
        assert.ok(!refused.err.includes(TOKEN));
    });

    test('the command says where it forwards to by host and port only: a password in the address is never printed', async () => {
        const run = (server) =>
            new Promise((resolve) => {
                const child = spawn(process.execPath, [join(dirname(fileURLToPath(import.meta.url)), 'proxy.mjs'), '--port', '0', '--server', server], {
                    env: { ...process.env, MELDFRAME_TOKEN: TOKEN },
                    stdio: ['ignore', 'pipe', 'pipe'],
                });
                let out = '';
                const finish = () => {
                    child.kill();
                    resolve(out);
                };
                child.stdout.on('data', (c) => ((out += c), finish()));
                child.stderr.on('data', (c) => ((out += c), finish()));
                child.on('exit', () => resolve(out));
                setTimeout(finish, 5_000).unref();
            });
        const started = await run('http://name:hunter2@127.0.0.1:9');
        assert.match(started, /\/v1 to 127\.0\.0\.1:9\)/);
        assert.ok(!started.includes('hunter2') && !started.includes('name:'));
        const refused = await run('http://name:hunter2@example.com:9');
        assert.ok(!refused.includes('hunter2'));
        const broken = await run('http://name:hunter2@[bad');
        assert.match(broken, /not an address/);
        assert.ok(!broken.includes('hunter2'));
    });
});
