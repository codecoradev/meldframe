// The reconnect proof of the Rune web app (E8.4.2): the page on `?live=1` against the real development server, with a relay between
// the proxy and the server that can lose answers and cut connections, and a socket that Playwright kills and refuses. It asks what
// `smoke-live.mjs` does not: the cursor of the socket as a value, a server that stays down, an op in flight when the server dies, and
// that no token is anywhere the page can read.
//  - the first socket is opened after the number of the load the page made (the cursor is in its address), the page edits
//    and sees another actor's change over the socket;
//  - the socket is killed and every new one refused for 12 s (a server that stays down): the status leaves Connected, the app
//    retries at its own backoff (a bounded number of times, not a loop), the changes another actor made meanwhile are not shown;
//  - the network comes back: the new socket is opened after the last number the app confirmed (not 0), the replay brings the
//    changes, and an edit made after still reaches the server;
//  - the server dies with an op in flight, four ways (its answer is held and the connection cut; its answer is lost by a close;
//    every request is refused for longer than the app keeps trying a refused op; the same with a reverse proxy's 502 in HTML): each
//    edit reaches the server once, under its own key, in the order it was made, and the page shows no refusal (a lost connection);
//  - a page whose proxy holds a token the server does not know is answered 401 at `/v1/session` and shows the sign-in gate (#851) and
//    nothing of the app, and no token is anywhere
//    either page could read (logs, request and response headers, text bodies, markup, storage, tree, URLs);
//  - a server that accepts the connection and never answers (the first load of a page, with the proxy's own timeout out of the
//    way) does not leave the page at Connecting: the browser half gives the request up after 20 s.
//
//   cargo build -p meldframe-server --features dev            (main workspace; its own CARGO_TARGET_DIR)
//   bash frontends/rune/apps/web-rune/build.sh
//   MELDFRAME_SERVER_BIN=<target>/debug/meldframe-server node frontends/rune/apps/web-rune/scripts/live-e2e.mjs [--root editor|bar] [--dir DIR] [--shot FILE]
//
// `--root` is the root the page opens: the editor (the default) or the bar of Move and Undo (`?root=bar`, what this script asked of
// before the editor was the default). The proof is the same on both: only where the connection words are and what an edit through the
// real controls is (`live-lib.mjs`) differ.
//
// Playwright comes from NODE_PATH. The server runs in memory on a free port with two throwaway tokens (the page's actor and
// another), the page through `proxy.mjs`, so the token is the proxy's. It takes about two minutes.
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer as createHttpServer } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { repoRoot, start as startProxy } from './proxy.mjs';
import { connectionWords, gaveUpWords, ROOTS } from './live-lib.mjs';
import { relayTo } from './relay.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const shot = arg('--shot', null);
const root = arg('--root', 'editor');
if (!Object.hasOwn(ROOTS, root)) {
    console.error(`--root is editor or bar, not ${root}`);
    process.exit(2);
}
const bin = process.env.MELDFRAME_SERVER_BIN ?? join(process.env.CARGO_TARGET_DIR ?? join(repoRoot(here), 'target'), 'debug', 'meldframe-server');
const { chromium } = createRequire(import.meta.url)('playwright');

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, fn, ms = 30_000) => {
    for (const end = Date.now() + ms; ; ) {
        const value = await fn();
        if (value) return value;
        if (Date.now() > end) throw new Error(`timed out: ${what}`);
        await sleep(100);
    }
};

// The real server, with two tokens minted for this run and never written anywhere.
const PAGE_ACTOR = 'agent:dev';
const OTHER_ACTOR = 'agent:other';
const mint = () => `e2e-${randomBytes(16).toString('hex')}`;
const pageToken = mint();
const otherToken = mint();
const freePort = () =>
    new Promise((resolve, reject) => {
        const s = createServer();
        s.once('error', reject);
        s.listen(0, '127.0.0.1', () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
const port = await freePort();
const assets = mkdtempSync(join(tmpdir(), 'webrune-e2e-'));
const upstream = `http://127.0.0.1:${port}`;
const child = spawn(bin, [], {
    env: { ...process.env, MELDFRAME_LISTEN: `127.0.0.1:${port}`, MELDFRAME_DEV_TOKENS: `${pageToken}:ws_e2e:${PAGE_ACTOR},${otherToken}:ws_e2e:${OTHER_ACTOR}`, MELDFRAME_ASSETS_DIR: assets },
    cwd: tmpdir(),
    stdio: 'ignore',
});
const rest = async (token, method, path, body) => {
    const res = await fetch(`${upstream}${path}`, {
        method,
        headers: { authorization: `Bearer ${token}`, ...(body ? { 'content-type': 'application/json' } : {}) },
        body: body ? JSON.stringify(body) : undefined,
    });
    return { status: res.status, json: await res.json().catch(() => null) };
};
const apply = (token, file, ops) => rest(token, 'POST', `/v1/files/${file}/tools/apply_commands`, { ops });
const nodeOf = async (file, id) => (await rest(pageToken, 'GET', `/v1/files/${file}`)).json.nodes.find((n) => n.id === id);

const file = `e2e_${randomBytes(6).toString('hex')}`;
let web;
let bad;
let slow;
let stalled;
let stalledProxy;
let browser;
let relay;
let observer;
let pings;
try {
    await until('the server', async () => (await fetch(`${upstream}/v1/health`).catch(() => null))?.ok);

    // The scene the smoke of the page reads: a page, a card with a box in it, and a pill.
    const scene = JSON.parse(readFileSync(join(here, '..', '..', '..', 'tools', 'snap', 'scenes', 'fixture.json'), 'utf8'));
    const seeded = await apply(otherToken, file, scene.nodes.map((node, i) => ({ key: `seed-${i}`, command: { type: 'addNode', node } })));
    check(seeded.status === 200, 'the server took the seed ops of the other actor', JSON.stringify(seeded));

    relay = await relayTo(port);
    const viaRelay = `http://127.0.0.1:${relay.port}`;
    web = await startProxy({ dir, port: 0, server: viaRelay, token: pageToken });
    // Everything the server logs, as another actor sees it: what the page's ops came to, and how many times.
    const events = [];
    observer = new WebSocket(`${upstream.replace('http', 'ws')}/v1/live/${file}?after=0`, { headers: { authorization: `Bearer ${otherToken}` } });
    // The server drops a live stream whose client sends no ping within its dead-after time: the observer sends one every 5 s.
    pings = setInterval(() => observer.readyState === 1 && observer.send('{"type":"ping"}'), 5_000);
    observer.onmessage = (m) => {
        const frame = JSON.parse(String(m.data));
        if (frame.type === 'event') events.push(frame);
    };
    const origin = `http://127.0.0.1:${web.address().port}`;
    browser = await chromium.launch();
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
    const page = await context.newPage();

    // What a page saw, to ask afterwards that no token is among it: what it logged, every request header, and every response header
    // and text body (the static files, the file, the answers of the server).
    const seen = [];
    const problems = [];
    const watch = (p, mine) => {
        p.on('console', (m) => {
            seen.push(m.text());
            // A socket that is refused or cut is a console error of the browser: it is the point of the test, a page's own error is not.
            if (mine && m.type() === 'error' && !/WebSocket|ERR_|Failed to load resource/.test(m.text())) problems.push(`console error: ${m.text()}`);
        });
        if (mine) p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
        p.on('request', (r) => seen.push(JSON.stringify(r.headers())));
        p.on('response', async (r) => {
            try {
                seen.push(JSON.stringify(await r.allHeaders()));
                if (/text|json|javascript/.test(r.headers()['content-type'] ?? '')) seen.push(await r.text());
            } catch {
                // a body that is gone with its page is not one the page could read
            }
        });
    };
    watch(page, true);

    // Every socket of the page goes through Playwright, which can kill it and refuse the next ones (as a network that drops it).
    let outage = false;
    const sockets = [];
    const socketUrls = [];
    await page.routeWebSocket(/\/v1\/live\//, (ws) => {
        socketUrls.push(ws.url());
        if (outage) return void ws.close({ code: 1006 });
        ws.connectToServer();
        sockets.push(ws);
    });

    await page.goto(`${origin}/?${ROOTS[root].query}live=1&file=${file}&actor=${encodeURIComponent(PAGE_ACTOR)}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    const by = (t, key) => t.elements.find((e) => e.key === key);
    const status = async () => connectionWords(await tree(), root);
    // The edit of the root through its real controls: the bar's Move button (a box of the canvas, whose centre is clicked: the
    // accessibility mirror sits under the canvas), or the editor's Shift and right arrow, the same nudge of a selected node.
    const press = (what) => {
        if (what !== 'move') throw new Error(`no press named ${what}`);
        return ROOTS[root].move(page);
    };
    const selection = async () => by(await tree(), 'selection')?.rect;

    // 1. The file loads from the server and the socket opens after the number of the load.
    await until('Connected', async () => (await status()) === 'Connected');
    check(true, 'the status says Connected');
    const cursor = Number(new URL(socketUrls[0]).searchParams.get('after'));
    check(socketUrls.length === 1 && /^\/v1\/live\/[^?]+$/.test(new URL(socketUrls[0]).pathname) && cursor === scene.nodes.length, `the page opened one live socket with the cursor in its address: after the number of the load (${scene.nodes.length} seed ops)`, socketUrls.join(' '));

    const rect = by(await tree(), 'canvas').rect;
    await page.mouse.click(rect[0] + 135, rect[1] + 130);
    const box = await until('the box selected', selection, 10_000);
    check(box[2] === 50 && box[3] === 40, 'a click on the box selects the node the server sent: its 50 by 40 rectangle', JSON.stringify(box));

    // 2. An edit goes out as an op and comes back as its event: the server holds it, as the page's actor.
    const before = (await nodeOf(file, 'r1')).x;
    await press('move');
    await until('the server holds the move', async () => (await nodeOf(file, 'r1')).x === before + 10, 10_000);
    check((await nodeOf(file, 'r1')).lastActor === PAGE_ACTOR, 'Move sent an op the server applied (x +10) as the page actor');
    await until('the selection follows', async () => (await selection())?.[0] === box[0] + 10, 10_000);
    check((await status()) === 'Connected', 'still Connected after the op was confirmed');

    // 3. Another actor's change arrives live.
    await page.mouse.click(rect[0] + 550, rect[1] + 160);
    const pill = await until('the pill selected', async () => ((await selection())?.[2] === 200 ? selection() : null), 10_000);
    const r2 = await nodeOf(file, 'r2');
    await apply(otherToken, file, [{ key: 'live-1', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 30 } } }]);
    await until('the live change', async () => (await selection())?.[0] === pill[0] + 30, 10_000);
    check(true, 'a change of another actor arrives over the live socket (+30)');

    // 4. The server stays down: the socket is killed and every new one refused, and the connections to the server are dropped.
    outage = true;
    relay.mode = 'drop';
    relay.cut();
    const killedAt = Date.now();
    const attemptsBefore = socketUrls.length;
    for (const ws of sockets.splice(0)) ws.close({ code: 1006 });
    await until('the status leaves Connected', async () => (await status()) !== 'Connected', 15_000);
    const down = await status();
    check(/^(Offline|Reconnecting)/.test(down), 'the status says the connection is gone', down);
    // The other actor changes the pill meanwhile, twice; the page cannot hear it.
    await apply(otherToken, file, [{ key: 'gap-1', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 70 } } }]);
    await apply(otherToken, file, [{ key: 'gap-2', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 100 } } }]);
    await sleep(12_000);
    check((await selection())?.[0] === pill[0] + 30, 'the page has not seen the changes made while the server was down');
    check(/^(Offline|Reconnecting)/.test(await status()), 'and it still says so after 12 s', await status());
    const attempts = socketUrls.length - attemptsBefore;
    // The first backoff is a second and the next ones grow, so 3 or 4 attempts is usual; a machine under load makes fewer, and a loop
    // makes hundreds: one to eight.
    check(attempts >= 1 && attempts <= 8, 'the app tried again at its own backoff while the server was down: a few attempts, not a loop', `${attempts} attempts in 12 s`);

    // 5. The network comes back: the new socket is opened after the last number the app confirmed and the replay brings the changes.
    outage = false;
    relay.mode = 'pass';
    await until('Connected again', async () => (await status()) === 'Connected', 60_000);
    check(true, `the status is Connected again ${Date.now() - killedAt} ms after the kill`);
    const resumed = Number(new URL(socketUrls.at(-1)).searchParams.get('after'));
    check(resumed === cursor + 2, 'the new socket resumed after the last number the app had confirmed (the page\'s own move and the live change: the load plus 2), not from 0', `after=${resumed}, the first was ${cursor}`);
    await until('the replayed change', async () => (await selection())?.[0] === pill[0] + 100, 15_000);
    check(true, 'the changes made while the server was down arrived after the reconnect (+100)');
    const x2 = (await nodeOf(file, 'r2')).x;
    await press('move');
    await until('the second move', async () => (await nodeOf(file, 'r2')).x === x2 + 10, 10_000);
    check(true, 'an edit after the reconnect reaches the server');

    // 6. The server dies with an op in flight. Neither edit may be lost, repeated or reordered: after the reconnect the server holds both,
    // once each, A before B. With the answer held and the connection cut, the second edit waits behind the first, and a cut must not let it
    // out; with the answer lost by a close the second edit is made while the page is offline. And with the live socket healthy and every
    // request refused for longer than the app keeps trying a refused op (it rolls the edit back after three), the proxy says the server did
    // not answer, which is a lost connection: the edits are kept and sent after the reconnect. Read as refusals they would be gone.
    // The fourth case is the same with a reverse proxy in front of the server that answers 502 in HTML, with no marker: it is not the
    // server's word either.
    for (const kind of ['hold', 'close', 'refuse', 'gateway']) {
        const base = (await nodeOf(file, 'r2')).x;
        const mark = events.length;
        const mine = () => events.slice(mark).filter((e) => e.actor === PAGE_ACTOR);
        if (kind === 'refuse' || kind === 'gateway') {
            relay.mode = kind;
            await press('move');
            await sleep(1000);
            await press('move');
            await sleep(14_000);
            check((await nodeOf(file, 'r2')).x === base, `${kind}: nothing reached the server while every request was refused`);
            relay.mode = 'pass';
            await until(`${kind}: both edits reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 20, 60_000);
        } else {
            relay.mode = kind === 'hold' ? 'hold' : 'swallow';
            await press('move');
            await until(`${kind}: the first edit reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 10, 10_000);
            if (kind === 'hold') {
                await press('move'); // its answer is held: this edit waits behind it
                await sleep(500);
                check((await nodeOf(file, 'r2')).x === base + 10, `${kind}: the second edit waits behind the first, whose answer has not come`);
            }
            outage = true;
            relay.cut();
            relay.mode = 'drop';
            for (const ws of sockets.splice(0)) ws.close({ code: 1006 });
            await until(`${kind}: the status leaves Connected`, async () => (await status()) !== 'Connected', 15_000);
            if (kind === 'close') await press('move'); // made while the page is offline
            await sleep(1500);
            check((await nodeOf(file, 'r2')).x === base + 10, `${kind}: the second edit was not sent while the server was gone`);
            relay.mode = 'pass';
            outage = false;
            await until(`${kind}: both edits reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 20, 60_000);
        }
        await until(`${kind}: Connected after the server came back`, async () => (await status()) === 'Connected', 60_000);
        await sleep(1000);
        const shown = JSON.stringify(events.slice(mark).map((e) => [e.seq, e.actor, e.key, e.command.patch]));
        check(mine().length === 2 && new Set(mine().map((e) => e.key)).size === 2, `${kind}: the server logged each edit of the page once, under its own key`, shown);
        check(mine()[0]?.command.patch?.x === base + 10 && mine()[1]?.command.patch?.x === base + 20 && mine()[0].seq < mine()[1].seq, `${kind}: in the order they were made (x +10, then +20)`, shown);
        check((await status()) === 'Connected', `${kind}: the page is Connected and shows no refusal`);
    }

    // 7. A page whose proxy holds a token the server does not know. Since the sign-in gate of the page (#851, `web/boot.js`) the page asks
    // `GET /v1/session` before it opens anything, and a server answers a credential it does not know 401: that is the gate's word for "nobody
    // is signed in", so what a person sees is the gate, in either root, and not the app's own refusal (the status of the bar, the error page
    // of the editor). The page must stop there: no app frame, no wasm, no file, no socket.
    const wrongToken = mint();
    bad = await startProxy({ dir, port: 0, server: viaRelay, token: wrongToken });
    const wrong = await context.newPage();
    watch(wrong, false);
    const wrongAsked = [];
    wrong.on('request', (r) => wrongAsked.push(new URL(r.url()).pathname));
    const wrongAnswers = [];
    wrong.on('response', (r) => wrongAnswers.push(`${r.request().method()} ${new URL(r.url()).pathname} ${r.status()}`));
    await wrong.goto(`http://127.0.0.1:${bad.address().port}/?${ROOTS[root].query}live=1&file=${file}`);
    const link = await wrong.locator('#status a').waitFor({ timeout: 30_000 }).then(() => wrong.locator('#status a'), () => null);
    const gate = link ? await wrong.locator('#status').innerText() : '';
    await wrong.waitForTimeout(1_500);
    check(link !== null && (await link.innerText()) === 'Sign in' && /^\/v1\/auth\/login\?return_to=/.test((await link.getAttribute('href')) ?? '') && gate.startsWith('Sign in to open your designs'), 'a wrong token shows the sign-in gate: its words and a Sign in link to /v1/auth/login, the 401 of /v1/session being what the page takes for nobody signed in', gate);
    check(wrongAnswers.includes('GET /v1/session 401'), 'the server answered /v1/session 401 to the wrong token', wrongAnswers.join(', '));
    check(!wrongAsked.some((x) => /\/v1\/(files|live|ws)|app_bg\.wasm|scene\.json/.test(x)) && (await wrong.evaluate(() => globalThis.__meldframeTree)) === undefined, 'and the page stopped there: no file, no socket, no wasm, no scene and no app frame', wrongAsked.join(' '));
    const wrongPage = await wrong.evaluate(() => document.documentElement.outerHTML + JSON.stringify({ ...localStorage }) + document.cookie);
    // 8. Neither page ever held a token, nor any token the proxies had: the first page and the one with the wrong token are searched.
    const html = await page.evaluate(() => document.documentElement.outerHTML + JSON.stringify({ ...localStorage }) + document.cookie);
    const everything = [html, wrongPage, JSON.stringify(await tree()), ...seen].join('\n');
    check(!everything.includes(pageToken) && !everything.includes(otherToken) && !everything.includes(wrongToken), `no token in either page, its storage, its tree, its console, its request headers, or any response header or text body (${seen.length} items searched)`);
    const urls = await page.evaluate(() => performance.getEntriesByType('resource').map((e) => e.name));
    check(!urls.some((u) => u.includes(pageToken)), 'no token in a URL the page requested');
    if (shot) await page.screenshot({ path: shot });
    check(problems.length === 0, 'no page error and no console error but the socket the test killed', problems.join(' | '));

    // 9. A server that accepts the connection and never answers, with the proxy's own timeout out of the way. The page asks who is signed
    // in before anything else (the gate of `web/boot.js`), and that request must not wait for ever either: after 20 s the page says the
    // server could not be reached and offers Try again, as it does for a server that is away.
    slow = await startProxy({ dir, port: 0, server: viaRelay, token: pageToken, timeoutMs: 120_000 });
    relay.cut();
    relay.mode = 'hold';
    const silent = await context.newPage();
    const silentFrom = Date.now();
    await silent.goto(`http://127.0.0.1:${slow.address().port}/?${ROOTS[root].query}live=1&file=${file}`);
    const unreachable = await until('the page says the server could not be reached', async () => (await silent.locator('#status').innerText().catch(() => '')).startsWith('The server could not be reached.'), 35_000).catch(() => false);
    const silentFor = Date.now() - silentFrom;
    check(unreachable && silentFor >= 19_000 && silentFor < 35_000 && (await silent.locator('#status a').innerText().catch(() => '')) === 'Try again', 'a server that never answers who is signed in leaves the page on "The server could not be reached." with Try again after the 20 s limit of the request (19 to 35 s: the timeout did the work, not a fast failure), not on Loading for ever', `${await silent.locator('#status').innerText().catch(() => '')} after ${silentFor} ms`);
    // A server that answers who is signed in with a 200 and then stalls the body: the limit covers the body too, or the page is left on
    // Loading for ever with a response in hand (`session.json()` has no time of its own).
    stalled = createHttpServer((request, response) => {
        response.writeHead(200, { 'content-type': 'application/json', 'content-length': '200' });
        response.write('{"workspace":');
    });
    await new Promise((resolve) => stalled.listen(0, '127.0.0.1', resolve));
    stalledProxy = await startProxy({ dir, port: 0, server: `http://127.0.0.1:${stalled.address().port}`, token: pageToken, timeoutMs: 120_000 });
    const bodyPage = await context.newPage();
    const bodyFrom = Date.now();
    await bodyPage.goto(`http://127.0.0.1:${stalledProxy.address().port}/?${ROOTS[root].query}live=1&file=${file}`);
    const bodyUnreachable = await until('the page says the server could not be reached', async () => (await bodyPage.locator('#status').innerText().catch(() => '')).startsWith('The server could not be reached.'), 35_000).catch(() => false);
    const bodyFor = Date.now() - bodyFrom;
    check(bodyUnreachable && bodyFor >= 19_000 && bodyFor < 35_000 && (await bodyPage.locator('#status a').innerText().catch(() => '')) === 'Try again', 'a server that answers who is signed in with a 200 and stalls its body leaves the page on "The server could not be reached." with Try again after the 20 s limit, not on Loading for ever', `${await bodyPage.locator('#status').innerText().catch(() => '')} after ${bodyFor} ms`);
    // The first load of the file: the page would wait for ever (the loop of the browser half waits for each request, so nothing else, the
    // app's timer included, runs while one is out). The request gives itself up after 20 s, the page says it is offline and the app tries
    // again. The server of this check has no sign-in routes, as a development server: Playwright answers the page's question for the
    // relay (404, which the page takes for "no sign-in here: open the file as before"), so that the load is what is held.
    const stuck = await context.newPage();
    await stuck.route('**/v1/session', (route) => route.fulfill({ status: 404, contentType: 'application/json', body: '{"error":{"code":"not_found","message":"no such route","retryable":false}}' }));
    const began = Date.now();
    await stuck.goto(`http://127.0.0.1:${slow.address().port}/?${ROOTS[root].query}live=1&file=${file}`);
    await stuck.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    const left = await until('the page leaves Connecting', async () => {
        return gaveUpWords(JSON.parse(await stuck.evaluate(() => globalThis.__meldframeTree)), root) || null;
    }, 40_000).catch(() => null);
    const waited = Date.now() - began;
    check(left !== null && waited < 35_000, 'a server that never answers the first load leaves the page Offline or Reconnecting (the error page, on the editor) within 35 s, not Connecting for ever', `${left} after ${waited} ms`);
    relay.mode = 'pass';

} catch (error) {
    check(false, 'the run finished', String(error?.stack ?? error));
} finally {
    await browser?.close();
    web?.close();
    bad?.close();
    slow?.close();
    stalledProxy?.close();
    stalled?.closeAllConnections();
    stalled?.close();
    clearInterval(pings);
    observer?.close();
    relay?.cut();
    relay?.server.close();
    child.kill();
    rmSync(assets, { recursive: true, force: true });
}
console.log(failed === 0 ? 'live-e2e: ok' : `live-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
