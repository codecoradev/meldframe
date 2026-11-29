// The browser check of the Rune web app against the REAL server binary (E8.4.2): a file loaded from a server, an edit that goes
// out as an op and comes back as its event, a WebSocket that Playwright kills and the change another actor made meanwhile that
// arrives after the reconnect (`after=N`), and a wrong token that the app shows as a refusal.
//
//   cargo build -p meldframe-server            (main workspace, its own CARGO_TARGET_DIR)
//   bash frontends/rune/apps/web-rune/build.sh
//   MELDFRAME_SERVER_BIN=<target>/debug/meldframe-server node frontends/rune/apps/web-rune/scripts/live-e2e.mjs [--dir DIR] [--shot FILE]
//
// Without MELDFRAME_SERVER_BIN it prints SKIPPED and exits 0; MELDFRAME_REQUIRE_SERVER=1 makes that a failure. Playwright comes from
// NODE_PATH. The server runs with an empty environment apart from its own MELDFRAME_* settings, on a free port, files in memory,
// with two throwaway tokens (the page's actor, `agent:dev`, and another actor). The page is served by serve.mjs with the proxy on,
// so the page's token is the proxy's: the check also asks that no token is anywhere the page can read. A relay between the proxy and
// the server (`relayTo`) lets the check swallow the answers of the server and then cut every connection, as a server that dies mid-request
// does: an op is in flight, the edit behind it is queued, and both must reach the server once and in order after the reconnect.
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './serve.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const shot = arg('--shot', null);
const bin = process.env.MELDFRAME_SERVER_BIN;
if (!bin) {
    console.log('SKIPPED: MELDFRAME_SERVER_BIN names no server binary (cargo build -p meldframe-server in the main workspace)');
    process.exit(process.env.MELDFRAME_REQUIRE_SERVER ? 1 : 0);
}
const { chromium } = createRequire(import.meta.url)('playwright');

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, fn, ms = 30000) => {
    const end = Date.now() + ms;
    for (;;) {
        const value = await fn();
        if (value) return value;
        if (Date.now() > end) throw new Error(`timed out: ${what}`);
        await sleep(100);
    }
};

// ---- the real server ---------------------------------------------------------------------------------------------------------
const hex = () => randomBytes(16).toString('hex');
const PAGE_ACTOR = 'agent:dev';
const OTHER_ACTOR = 'agent:other';
// Minted for this run only, never written anywhere.
const mint = (prefix) => [prefix, hex()].join('-');
const pageToken = mint('e2e');
const otherToken = mint('e2e');
const freePort = () =>
    new Promise((resolve, reject) => {
        const s = createServer();
        s.once('error', reject);
        s.listen(0, '127.0.0.1', () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
/**
 * A TCP relay in front of the server. `mode`: 'pass'; 'swallow' (the server gets what the page sends, nothing comes back, and
 * when the server closes the page's side closes: a server that applied an op and died before it answered); 'hold' (the same, but
 * the page's side stays open and silent until `cut()`); 'drop' (a connection is closed as soon as it is made); 'refuse' (the same for
 * a new connection, while the open ones go on: the live socket is fine and every request fails). `cut()` closes every
 * connection that is open.
 */
function relayTo(target) {
    const open = new Set();
    const relay = { mode: 'pass', cut: () => open.forEach((c) => c.destroy()) };
    relay.server = createServer((client) => {
        if (relay.mode === 'drop' || relay.mode === 'refuse') return void client.destroy();
        const server = connect(target, '127.0.0.1');
        open.add(client).add(server);
        const forget = () => [client, server].forEach((c) => (c.destroy(), open.delete(c)));
        client.on('data', (d) => relay.mode !== 'drop' && server.write(d));
        server.on('data', (d) => relay.mode === 'pass' && client.write(d));
        client.on('error', forget).on('close', forget);
        server.on('error', () => relay.mode !== 'hold' && forget()).on('close', () => relay.mode !== 'hold' && forget());
    });
    return new Promise((resolve) => relay.server.listen(0, '127.0.0.1', () => resolve(Object.assign(relay, { port: relay.server.address().port }))));
}
const port = await freePort();
const assets = mkdtempSync(join(tmpdir(), 'webrune-e2e-'));
const upstream = `http://127.0.0.1:${port}`;
const child = spawn(bin, [], {
    env: {
        MELDFRAME_LISTEN: `127.0.0.1:${port}`,
        MELDFRAME_DEV_TOKENS: `${pageToken}:ws_e2e:${PAGE_ACTOR},${otherToken}:ws_e2e:${OTHER_ACTOR}`,
        MELDFRAME_ASSETS_DIR: assets,
    },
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

const file = `e2e_${hex().slice(0, 12)}`;
let web;
let browser;
let relay;
let observer;
try {
    await until('the server', async () => (await fetch(`${upstream}/v1/health`).catch(() => null))?.ok);

    // The same scene the smoke test of the page reads: a page, a card with a box in it, and a pill.
    const scene = JSON.parse(readFileSync(join(here, '..', '..', '..', 'tools', 'snap', 'scenes', 'fixture.json'), 'utf8'));
    const seeded = await apply(otherToken, file, scene.nodes.map((node, i) => ({ key: `seed-${i}`, command: { type: 'addNode', node } })));
    check(seeded.status === 200, 'the server took the seed ops of the other actor', JSON.stringify(seeded));

    relay = await relayTo(port);
    const viaRelay = `http://127.0.0.1:${relay.port}`;
    web = await serve(dir, 0, { target: viaRelay, token: pageToken });
    // Everything the server logs, in order, as another actor sees it: what the page's ops came to, and how many times.
    const events = [];
    observer = new WebSocket(`${upstream.replace('http', 'ws')}/v1/live/${file}?after=0`, { headers: { authorization: `Bearer ${otherToken}` } });
    observer.onmessage = (m) => {
        const frame = JSON.parse(String(m.data));
        if (frame.type === 'event') events.push(frame);
    };
    const origin = `http://127.0.0.1:${web.address().port}`;
    browser = await chromium.launch();
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
    const page = await context.newPage();

    // What the page saw, to ask afterwards that no token is among it.
    const seen = [];
    const problems = [];
    let outage = false; // while true, a console error about the socket is the point of the test
    page.on('console', (m) => {
        seen.push(m.text());
        if (m.type() === 'error' && !/WebSocket|ERR_|Failed to load resource/.test(m.text())) problems.push(`console error: ${m.text()}`);
    });
    page.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
    page.on('request', (r) => seen.push(JSON.stringify(r.headers())));

    // Every socket of the page goes through Playwright, which can kill it and refuse the next ones (as a network that drops it).
    const sockets = [];
    const socketUrls = [];
    await page.routeWebSocket(/\/v1\/live\//, (ws) => {
        socketUrls.push(ws.url());
        if (outage) return void ws.close({ code: 1006 });
        ws.connectToServer();
        sockets.push(ws);
    });

    await page.goto(`${origin}/?file=${file}&actor=${encodeURIComponent(PAGE_ACTOR)}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60000 });
    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    const by = (t, key) => t.elements.find((e) => e.key === key);
    const status = async () => by(await tree(), 'status')?.text;
    // A button of the bar is a box of the canvas: click its centre (the accessibility mirror sits under the canvas).
    const press = async (key) => {
        const [x, y, w, h] = by(await tree(), key).rect;
        await page.mouse.click(x + w / 2, y + h / 2);
    };
    const canvasRect = async () => by(await tree(), 'canvas').rect;

    // 1. The file loads from the server and the socket connects.
    await until('Connected', async () => (await status()) === 'Connected');
    check(true, 'the status says Connected');
    check(socketUrls.length === 1 && /\/v1\/live\/[^?]+\?after=\d+$/.test(new URL(socketUrls[0]).pathname + new URL(socketUrls[0]).search), 'the page opened one live socket with the cursor in its address', socketUrls.join(' '));
    const cursor = Number(new URL(socketUrls[0]).searchParams.get('after'));
    check(cursor === 4, 'the cursor is the number of the snapshot the page loaded (4 seed ops)', String(cursor));

    // The nodes are the server's: a click on the box and on the pill selects each, at the size the server holds.
    const rect = await canvasRect();
    const selection = async () => by(await tree(), 'selection')?.rect;
    await page.mouse.click(rect[0] + 135, rect[1] + 130);
    const box = await until('the box selected', selection, 10000);
    check(box[2] === 50 && box[3] === 40, 'a click on the box selects the node the server sent: its 50 by 40 rectangle', JSON.stringify(box));

    // 2. An edit goes out as an op and comes back as its event: the server holds it, as the page's actor.
    const before = (await nodeOf(file, 'r1')).x;
    await press('move');
    await until('the server holds the move', async () => (await nodeOf(file, 'r1')).x === before + 10, 10000);
    const moved = await nodeOf(file, 'r1');
    check(moved.x === before + 10, 'Move sent an op the server applied (x +10)', String(moved.x));
    check(moved.lastActor === PAGE_ACTOR, 'the server records the page actor as the author', moved.lastActor);
    await until('the selection follows', async () => (await selection())?.[0] === box[0] + 10, 10000);
    check(true, 'the selection overlay follows the node');
    check((await status()) === 'Connected', 'still Connected after the op was confirmed');

    // 3. Another actor's change arrives live.
    await page.mouse.click(rect[0] + 550, rect[1] + 160);
    const pill = await until('the pill selected', async () => ((await selection())?.[2] === 200 ? selection() : null), 10000);
    check(pill[2] === 200 && pill[3] === 80, 'a click on the pill selects it', JSON.stringify(pill));
    const r2 = await nodeOf(file, 'r2');
    await apply(otherToken, file, [{ key: 'live-1', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 30 } } }]);
    await until('the live change', async () => (await selection())?.[0] === pill[0] + 30, 10000);
    check(true, 'a change of another actor arrives over the live socket (+30)');

    // 4. Kill the socket with Playwright and keep refusing new ones: the status leaves Connected.
    outage = true;
    const killedAt = Date.now();
    for (const ws of sockets.splice(0)) ws.close({ code: 1006 });
    await until('the status leaves Connected', async () => (await status()) !== 'Connected', 15000);
    const down = await status();
    check(/^(Offline|Reconnecting)/.test(down), 'the status says the socket is gone', down);

    // The other actor changes the pill meanwhile, twice; the page cannot hear it.
    await apply(otherToken, file, [{ key: 'gap-1', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 70 } } }]);
    await apply(otherToken, file, [{ key: 'gap-2', command: { type: 'updateNode', id: 'r2', patch: { x: r2.x + 100 } } }]);
    await sleep(1500);
    check((await selection())?.[0] === pill[0] + 30, 'the page has not seen the changes made while the socket was down');
    const attemptsRefused = socketUrls.length - 1;
    check(attemptsRefused >= 1, 'the app tried to reconnect (its own backoff) while it was refused', String(attemptsRefused));

    // 5. The network comes back: the app reconnects after the last number it confirmed and the replay brings the changes.
    outage = false;
    await until('Connected again', async () => (await status()) === 'Connected', 60000);
    const backAt = Date.now();
    check(true, `the status is Connected again ${backAt - killedAt} ms after the kill`);
    const resumed = new URL(socketUrls.at(-1)).searchParams.get('after');
    check(Number(resumed) >= cursor + 2 && Number(resumed) <= cursor + 5, 'the new socket resumed after the last number the app had confirmed, not from 0', `after=${resumed}`);
    await until('the replayed change', async () => (await selection())?.[0] === pill[0] + 100, 15000);
    check(true, 'the changes made while the socket was down arrived after the reconnect (+100)');

    // 6. An edit after the reconnect still goes out.
    const x2 = (await nodeOf(file, 'r2')).x;
    await press('move');
    await until('the second move', async () => (await nodeOf(file, 'r2')).x === x2 + 10, 10000);
    check(true, 'an edit after the reconnect reaches the server');

    // 7. The server dies with an op in flight, twice over. Neither edit may be lost, repeated or reordered: after the reconnect the server
    // holds both, once each, A before B (A was applied before the answer was lost, and the app sends it again with its key, which the
    // server applies once). With the answer lost and the connection kept open the second edit waits behind the first, and a
    // connection cut then must not let it out; with the answer lost by a close the first request fails at once and the second edit is
    // made while the page is offline.
    // And a third time with the live socket healthy and every request refused for longer than the app layer keeps trying a refused op
    // (its refusal handling gives up and rolls the edit back after three): the page's server says it could not reach the server, which
    // is a lost connection, so the edits are kept and sent after the reconnect. Read as refusals they would be gone.
    for (const kind of ['hold', 'close', 'refuse']) {
        const base = (await nodeOf(file, 'r2')).x;
        const mark = events.length;
        if (kind === 'refuse') {
            relay.mode = 'refuse';
            await press('move');
            await sleep(1000);
            await press('move');
            await sleep(14000);
            check((await nodeOf(file, 'r2')).x === base, `${kind}: nothing reached the server while every request was refused`);
            relay.mode = 'pass';
            await until(`${kind}: Connected after the server came back`, async () => (await status()) === 'Connected', 60000);
            await until(`${kind}: both edits reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 20, 30000);
            await sleep(1000);
            const kept = events.slice(mark).filter((e) => e.actor === PAGE_ACTOR);
            const text = JSON.stringify(kept.map((e) => [e.key, e.command.patch]));
            check(kept.length === 2 && kept[0].command.patch.x === base + 10 && kept[1].command.patch.x === base + 20, `${kind}: the server logged both edits once, in order (x +10, then +20)`, text);
            continue;
        }
        relay.mode = kind === 'hold' ? 'hold' : 'swallow';
        await press('move');
        await until(`${kind}: the first edit reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 10, 10000);
        if (kind === 'hold') {
            await press('move'); // its answer is held: this edit waits behind it
            await sleep(500);
            check((await nodeOf(file, 'r2')).x === base + 10, `${kind}: the second edit waits behind the first, whose answer has not come`);
        }
        outage = true;
        relay.cut();
        relay.mode = 'drop';
        for (const ws of sockets.splice(0)) ws.close({ code: 1006 });
        await until(`${kind}: the status leaves Connected`, async () => (await status()) !== 'Connected', 15000);
        if (kind === 'close') await press('move'); // made while the page is offline
        await sleep(1500);
        check((await nodeOf(file, 'r2')).x === base + 10, `${kind}: the second edit was not sent while the server was gone`);
        relay.mode = 'pass';
        outage = false;
        await until(`${kind}: Connected after the server came back`, async () => (await status()) === 'Connected', 60000);
        await until(`${kind}: both edits reached the server`, async () => (await nodeOf(file, 'r2')).x === base + 20, 30000);
        await sleep(1000);
        const mine = events.slice(mark).filter((e) => e.actor === PAGE_ACTOR);
        const shown = JSON.stringify(mine.map((e) => [e.key, e.command.patch]));
        check(mine.length === 2 && new Set(mine.map((e) => e.key)).size === 2, `${kind}: the server logged each edit of the page once, under its own key`, shown);
        check(mine[0]?.command.patch?.x === base + 10 && mine[1]?.command.patch?.x === base + 20 && mine[0].seq < mine[1].seq, `${kind}: in the order they were made (x +10, then +20)`, shown);
        check((await status()) === 'Connected', `${kind}: the page is Connected and shows no refusal`);
    }

    // 8. The page never held a token.
    const html = await page.evaluate(() => document.documentElement.outerHTML + JSON.stringify({ ...localStorage }) + document.cookie);
    const everything = [html, JSON.stringify(await tree()), ...seen].join('\n');
    check(!everything.includes(pageToken) && !everything.includes(otherToken), 'no token in the page, its storage, its tree, its console or its request headers');
    check(![...(await page.evaluate(() => performance.getEntriesByType('resource').map((e) => e.name)))].some((u) => u.includes(pageToken)), 'no token in a URL the page requested');

    if (shot) await page.screenshot({ path: shot });
    check(problems.length === 0, 'no page error and no console error but the socket the test killed', problems.join(' | '));

    // 9. A page whose server holds a token the server does not know: the app shows the refusal and stays off.
    const bad = await serve(dir, 0, { target: viaRelay, token: mint('wrong') });
    const wrong = await context.newPage();
    await wrong.goto(`http://127.0.0.1:${bad.address().port}/?file=${file}`);
    await wrong.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60000 });
    const refused = await until('the refusal', async () => {
        const text = by(JSON.parse(await wrong.evaluate(() => globalThis.__meldframeTree)), 'status')?.text;
        return /did not accept the token/.test(text ?? '') ? text : null;
    }, 30000);
    check(/^(Offline|Reconnecting|Connecting).*the server did not accept the token \(401\)$/.test(refused), 'a wrong token shows the app\'s own refusal', refused);
    check(!/^Connected/.test(refused), 'and the app is not connected');
    bad.close();
} catch (error) {
    check(false, 'the run finished', String(error?.stack ?? error));
} finally {
    await browser?.close();
    web?.close();
    observer?.close();
    relay?.cut();
    relay?.server.close();
    child.kill();
    rmSync(assets, { recursive: true, force: true });
}
console.log(failed === 0 ? 'live-e2e: ok' : `live-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
