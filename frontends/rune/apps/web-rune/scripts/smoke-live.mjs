// The live smoke of the Rune web app (E8.4.2, slice 3): the real development server (a binary of this revision, an in-memory
// store), the dev proxy and the page with `?live=1`, driven in Chromium:
//  - the page asks for the file (a GET of /v1/files/<file>, answered 200) and the status says Connected;
//  - the seeded box is on the canvas (a click selects it; the overlay has its rectangle);
//  - Move sends an op the server applies (the log grows, the node moved by one coarse step), over a POST the proxy forwarded;
//  - a second page, already connected, shows that change over its own live socket, with no reload;
//  - the socket is killed from the page's side (Playwright): the page opens another, is Connected again and shows what the server
//    got meanwhile (replayed from the cursor it had);
//  - a file the server does not know yet opens empty and Connected (the load answers 404);
//  - no console error, page error or failed request on the two pages of the first checks.
//
//   bash apps/web-rune/build.sh && cargo build -p meldframe-server && node apps/web-rune/scripts/smoke-live.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH (it is a tool of the machine, not a dependency of the repository). The server binary is
// the main workspace's (`target/debug/meldframe-server`, or `MELDFRAME_SERVER_BIN`); the Rune workspace does not build it. It
// is started here, in memory (no DATABASE_URL), on a free port, with a token made for this run: `just dev` is not touched.
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer as probeServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { repoRoot, start as startProxy } from './proxy.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const repo = repoRoot(here);
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const VIEWPORT = { width: 1280, height: 800 };
const ACTOR = 'user:dev';

// What the bounds below pin, with room for a slow machine, measured on one machine (Chromium 158 headless, software GL, loopback).
// The page connects in 0.4 s (5.0 s once, on a cold start after other checks, which is why the bound on the whole connect is wide).
// Without the first load the file is asked for only after the app's own backoff, about 3 s after the page has drawn: the bound on
// that gap (the first request for the file, from the first frame) catches it and does not move with a cold start. Six changes show on a second page within 0.1 s of their click (read without any call into it that
// could wake its loop), and 0.8 to 1 s when a socket frame does not wake the loop. An idle page sets two timers a second, 240 when
// the loop's sleep is computed backwards, and 0.3 when the machine's timers run on a clock that steps back an hour.
const CONNECT_MS = 5_000;
const FIRST_LOAD_MS = 1_500;
const SHOWN_MS = 500;
const MOVES = 6;
const STEPPED_TIMERS_PER_S = 1.2;
const IDLE_TIMERS_PER_S = 10;

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

/** A free port, picked before the server starts: its own line names the address it was asked for, not a `:0` it resolved. */
const freePort = () =>
    new Promise((resolve, reject) => {
        const probe = probeServer();
        probe.once('error', reject);
        probe.listen(0, '127.0.0.1', () => {
            const { port } = probe.address();
            probe.close(() => resolve(port));
        });
    });

const token = randomBytes(24).toString('hex');
const serverPort = await freePort();
const serverBin = process.env.MELDFRAME_SERVER_BIN ?? join(repo, 'target', 'debug', 'meldframe-server');
const server = spawn(serverBin, [], {
    env: { ...process.env, MELDFRAME_LISTEN: `127.0.0.1:${serverPort}`, MELDFRAME_DEV_TOKENS: `${token}:ws_dev:${ACTOR}` },
    // The server makes a folder for uploaded assets where it runs: a scratch folder, not the checkout.
    cwd: tmpdir(),
    stdio: ['ignore', 'pipe', 'inherit'],
});
await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`${serverBin} did not print its address`)), 30_000);
    server.once('error', reject);
    server.stdout.on('data', (chunk) => {
        if (String(chunk).includes(`listening on 127.0.0.1:${serverPort}`)) {
            clearTimeout(timer);
            resolve();
        }
    });
});
const serverUrl = `http://127.0.0.1:${serverPort}`;
const proxy = await startProxy({ dir, port: 0, server: serverUrl, token });
const pageUrl = `http://127.0.0.1:${proxy.address().port}`;
console.log(`server ${serverUrl}, page ${pageUrl}`);

const asServer = (path, init = {}) =>
    fetch(`${serverUrl}${path}`, { ...init, headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' } });
const file = `live_smoke_${Date.now()}`;
const editIn = (name, key, command) =>
    asServer(`/v1/files/${name}/tools/example_edit`, { method: 'POST', body: JSON.stringify({ ops: [{ key, command }] }) });
const edit = (key, command) => editIn(file, key, command);
const currentOf = (name) => asServer(`/v1/files/${name}`).then((r) => r.json());
const current = () => currentOf(file);
const seedBox = (name) => editIn(name, 'seed', { type: 'addNode', node: { id: 'box1', type: 'rect', x: 10, y: 10, w: 100, h: 60, fill: '#3366cc' } });
await seedBox(file);

const browsers = [];
/**
 * A page on `?live=1` for the file `name`, with what it got wrong and what it asked of the server. Each page has a browser of its
 * own: a browser draws frames for the front page only, and a page that draws none handles no change from its socket (a second
 * page in the same browser answered a second late, or not at all).
 */
async function open(name, { failFirstLoad = false, failWebSocket = false, actor = ACTOR } = {}) {
    const browser = await chromium.launch();
    browsers.push(browser);
    const page = await browser.newPage({ viewport: VIEWPORT });
    page.problems = [];
    page.calls = [];
    // The keys of the ops the page posted (an op's key starts with the page's own random number), and how many timers it sets.
    page.keys = [];
    page.on('request', (r) => r.method() === 'POST' && page.keys.push(JSON.parse(r.postData()).ops[0].key));
    await page.addInitScript(() => {
        const set = globalThis.setTimeout;
        globalThis.__timers = 0;
        globalThis.setTimeout = (...args) => {
            globalThis.__timers += 1;
            return set(...args);
        };
    });
    // A browser whose WebSocket constructor throws (one that does not take an http:// address, or none at all).
    if (failWebSocket) {
        await page.addInitScript(() => {
            globalThis.WebSocket = function () {
                throw new SyntaxError('refused');
            };
        });
    }
    // A server that is down when the page starts: the first load of the file is cut, the next ones go through.
    if (failFirstLoad) {
        let cut = false;
        await page.route(`**/v1/files/${name}`, (route) => (cut ? route.continue() : ((cut = true), route.abort())));
    }
    // Every live socket of the page goes through Playwright, so that one can be closed from outside.
    page.sockets = [];
    if (!failWebSocket) {
        await page.routeWebSocket(/\/v1\/live\//, (ws) => {
            page.sockets.push(ws);
            ws.connectToServer();
        });
    }
    page.on('console', (m) => m.type() === 'error' && page.problems.push(`console error: ${m.text()}`));
    page.on('pageerror', (e) => page.problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => page.problems.push(`request failed: ${r.url()}`));
    page.on('response', (r) => {
        if (r.url().includes('/v1/')) page.calls.push(`${r.request().method()} ${new URL(r.url()).pathname} ${r.status()}`);
    });
    // The first request for the file, and the first frame, so that the gap between them does not depend on how long a cold page took.
    page.on('request', (r) => {
        if (page.firstLoad === undefined && r.method() === 'GET' && r.url().endsWith(`/v1/files/${name}`)) page.firstLoad = Date.now();
    });
    page.startedAt = Date.now();
    await page.goto(`${pageUrl}/?root=bar&live=1&file=${name}&actor=${actor}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    page.drawnAt = Date.now();
    return page;
}
const tree = async (page) => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
const element = async (page, key) => (await tree(page)).elements.find((e) => e.key === key);
const status = async (page) => (await element(page, 'status'))?.text ?? '';
/** Wait up to 20 s for the status to say `words`; the status it has either way. */
const hasStatus = async (page, words) => {
    await page
        .waitForFunction(
            (w) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'status' && e.text === w),
            words,
            { timeout: 20_000 },
        )
        .catch(() => {});
    return status(page);
};
/**
 * Click the canvas at the point (x, y) of the home camera until a selection overlay shows (a frame after the first clicks can
 * be slow on software GL, and a change from the socket may not be drawn yet), for `seconds` at most; the overlay, if any.
 */
async function selectAt(page, x, y, { seconds = 10, settle = 250 } = {}) {
    const canvas = await element(page, 'canvas');
    for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
        await page.mouse.click(canvas.rect[0] + x, canvas.rect[1] + y);
        await page.waitForTimeout(settle);
        const selection = await element(page, 'selection');
        if (selection) return selection;
    }
    return undefined;
}

try {
    const page = await open(file);
    const now = await hasStatus(page, 'Connected');
    check(now === 'Connected', 'the status says Connected', now);
    const connectedIn = Date.now() - page.startedAt;
    check(page.calls.includes(`GET /v1/files/${file} 200`), 'the page asked for the file and the proxy answered 200', page.calls.join(', '));
    // The page asks for the file as its first act (before or just after its first frame is seen from here); without that the app's
    // own backoff asks for it about 3 s later. A page that never asked has no gap to measure.
    const asked = page.firstLoad === undefined ? Infinity : page.firstLoad - page.drawnAt;
    check(asked <= FIRST_LOAD_MS, `the page asks for the file within ${FIRST_LOAD_MS} ms of its first frame`, `${asked} ms`);
    check(connectedIn <= CONNECT_MS, `the page is Connected within ${CONNECT_MS} ms of the navigation`, `${connectedIn} ms`);
    // A second page connects now and has the time the checks below take to settle (the first seconds of a page are busy), so
    // what it shows after the change came over its socket.
    const other = await open(file);
    const otherNow = await hasStatus(other, 'Connected');
    check(otherNow === 'Connected', 'a second page is Connected', `${otherNow}; ${other.calls.join(', ')}`);

    // One socket, opened once: a load that opened its own and then the app's subscribe another made two.
    await page.waitForTimeout(1_500);
    check(page.sockets.length === 1, 'the page opened one live socket', `${page.sockets.length}: ${page.sockets.map((w) => w.url()).join(', ')}`);
    // An idle page sets about two timers a second (the loop's tick, and the toolkit's accessibility pass), after the first seconds,
    // which are busy with the first frames. A loop that never sleeps sets hundreds.
    await page.waitForTimeout(6_000);
    const timers = await page.evaluate(() => globalThis.__timers);
    await page.waitForTimeout(3_000);
    const idle = ((await page.evaluate(() => globalThis.__timers)) - timers) / 3;
    check(idle <= IDLE_TIMERS_PER_S, `an idle page sets at most ${IDLE_TIMERS_PER_S} timers a second`, `${idle.toFixed(1)} a second`);

    const before = await selectAt(page, 60, 40);
    check(before && before.rect[2] === 100 && before.rect[3] === 60, 'the seeded box is on the canvas: a click selects its 100 by 60 rectangle', JSON.stringify(before?.rect));
    const seq = (await current()).seq;
    // The accessibility mirror's button sits under the canvas: press the bar's own, at the middle of its rectangle.
    const move = await element(page, 'move');
    await page.mouse.click(move.rect[0] + move.rect[2] / 2, move.rect[1] + move.rect[3] / 2);
    await page
        .waitForFunction(
            (x) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'selection' && e.rect[0] !== x),
            before?.rect[0] ?? 0,
            { timeout: 10_000 },
        )
        .catch(() => {});
    const after = await element(page, 'selection');
    check(after && before && after.rect[0] === before.rect[0] + 10 && after.rect[1] === before.rect[1], 'Move shifts the box 10 to the right on this page', `${JSON.stringify(before?.rect)} to ${JSON.stringify(after?.rect)}`);
    const log = await current();
    const moved = log.nodes.find((n) => n.id === 'box1');
    check(log.seq > seq && moved?.x === 20 && moved?.y === 10, 'the op is in the log of the server: the node is at x 20', `seq ${seq} to ${log.seq}, x ${moved?.x}`);
    check(moved?.lastActor === ACTOR, `the server attributes the edit to ${ACTOR}`, String(moved?.lastActor));
    // The answer reaches the page a few milliseconds after the server has applied the op, and the page's own record of it a little
    // later (the first run of four read it too early): give it two seconds.
    const posted = () => page.calls.some((c) => /^POST \/v1\/files\/[^/]+\/tools\/apply_commands 200$/.test(c));
    for (const end = Date.now() + 2_000; !posted() && Date.now() < end; ) await page.waitForTimeout(50);
    check(posted(), 'the op went out as one POST the proxy forwarded', page.calls.join(', '));

    // x 115 is inside the box only after the move (10 to 110 before, 20 to 120 after): the live socket brought the change.
    const seen = await selectAt(other, 115, 40);
    check(seen !== undefined, 'the second page shows the moved box without a reload', JSON.stringify(seen?.rect));

    // The delay of a change on the second page, with nothing to wake its loop but the socket: no click, no call into the app, only
    // the selection overlay read in the page every 20 ms. Six Moves from the first page, 190 ms apart, so that whatever the phase of
    // the loop's one-second tick, one of them lands just after a tick (and waits nearly a second where nothing wakes the loop).
    await other.evaluate((x0) => {
        globalThis.__shown = [];
        setInterval(() => {
            const selection = JSON.parse(globalThis.__meldframeTree).elements.find((e) => e.key === 'selection');
            while (selection && selection.rect[0] >= x0 + 10 * (globalThis.__shown.length + 1)) globalThis.__shown.push(Date.now());
        }, 20);
    }, seen.rect[0]);
    const clicked = [];
    for (let k = 0; k < MOVES; k += 1) {
        await page.mouse.click(move.rect[0] + move.rect[2] / 2, move.rect[1] + move.rect[3] / 2);
        clicked.push(Date.now());
        await page.waitForTimeout(190);
    }
    for (let end = Date.now() + 10_000; (await other.evaluate(() => globalThis.__shown.length)) < MOVES && Date.now() < end; ) await other.waitForTimeout(50);
    const shown = await other.evaluate(() => globalThis.__shown);
    const worst = Math.max(...shown.map((at, k) => at - clicked[k]));
    console.log(`     (${shown.length} changes seen on the second page, the slowest ${worst} ms after its click)`);
    check(shown.length === MOVES && worst <= SHOWN_MS, `each of ${MOVES} changes shows on the second page within ${SHOWN_MS} ms of the click`, `${shown.length} seen, the slowest ${worst} ms`);

    // The second page edits too: its keys start with a number of its own.
    const otherMove = await element(other, 'move');
    await other.mouse.click(otherMove.rect[0] + otherMove.rect[2] / 2, otherMove.rect[1] + otherMove.rect[3] / 2);
    for (const end = Date.now() + 10_000; other.keys.length === 0 && Date.now() < end; ) await other.waitForTimeout(100);
    const session = (key) => key?.split('-')[1] ?? '';
    check(page.keys.length > 0 && other.keys.length > 0 && session(page.keys[0]) !== session(other.keys[0]), 'two pages post keys with different numbers of their own', `${page.keys[0]} and ${other.keys[0]}`);
    check(session(page.keys[0]).length > 8 && session(other.keys[0]).length > 8, 'the number is wider than 32 bits (random, not the clock)', `${session(page.keys[0])} and ${session(other.keys[0])}`);

    // The socket dies (a network that drops it): the page opens another, from the cursor it had, and shows what came meanwhile.
    const opened = page.sockets.length;
    page.sockets.at(-1).close();
    await edit('gap', { type: 'addNode', node: { id: 'box2', type: 'rect', x: 300, y: 300, w: 100, h: 60, fill: '#cc3366' } });
    for (const end = Date.now() + 20_000; page.sockets.length === opened && Date.now() < end; ) await page.waitForTimeout(100);
    check(page.sockets.length > opened, 'the page opened a new live socket after the old one was killed', `${opened} then ${page.sockets.length}`);
    check((await hasStatus(page, 'Connected')) === 'Connected', 'the page is Connected again', await status(page));
    const gap = await selectAt(page, 350, 330);
    check(gap && gap.rect[2] === 100 && gap.rect[3] === 60, 'the box the server got while the socket was down is on the canvas', JSON.stringify(gap?.rect));

    // A file the server does not know yet: the load answers 404 and the page opens it empty.
    const fresh = await open(`${file}_new`);
    check((await hasStatus(fresh, 'Connected')) === 'Connected', 'a file the server does not know opens empty and Connected', await status(fresh));

    // The server is down when the page starts: its first load is cut, the app tries again and still opens one socket.
    const late = await open(file, { failFirstLoad: true });
    check((await hasStatus(late, 'Connected')) === 'Connected', 'a page whose first load failed is Connected after its retry', await status(late));
    await late.waitForTimeout(1_500);
    check(late.sockets.length === 1, 'and it opened one live socket, not one for the load and one for the subscribe', `${late.sockets.length}: ${late.sockets.map((w) => w.url()).join(', ')}`);

    // The clock is stepped back an hour (a person, or NTP): the machine's timers run on the monotonic clock and go on ticking.
    const timersBefore = await other.evaluate(() => globalThis.__timers);
    await other.evaluate(() => {
        const real = Date.now.bind(Date);
        Date.now = () => real() - 3_600_000;
    });
    await other.waitForTimeout(4_000);
    const rate = ((await other.evaluate(() => globalThis.__timers)) - timersBefore) / 4;
    check(rate >= STEPPED_TIMERS_PER_S, `a page whose Date.now steps back an hour still sets ${STEPPED_TIMERS_PER_S} timers a second or more`, `${rate.toFixed(1)} a second`);

    // A browser that refuses to make the socket: the page says it is offline or reconnecting, and why, instead of staying at Connecting.
    const refused = await open(`${file}_ws`, { failWebSocket: true });
    await refused.waitForFunction(() => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'status' && /did not answer/.test(e.text)), null, { timeout: 8_000 }).catch(() => {});
    check(/^(Offline|Reconnecting).*did not answer/.test(await status(refused)), 'a browser that refuses the socket gets Offline or Reconnecting and a reason, not Connecting for ever', await status(refused));

    // A wrong `?actor=`: the page is Connected all the same, and the server attributes the edit to the token's actor.
    await seedBox(`${file}_actor`);
    const wrong = await open(`${file}_actor`, { actor: 'user:other' });
    check((await hasStatus(wrong, 'Connected')) === 'Connected', 'a page opened with an actor that is not the token\'s is Connected', await status(wrong));
    await selectAt(wrong, 60, 40);
    const wrongMove = await element(wrong, 'move');
    await wrong.mouse.click(wrongMove.rect[0] + wrongMove.rect[2] / 2, wrongMove.rect[1] + wrongMove.rect[3] / 2);
    for (let end = Date.now() + 10_000; (await currentOf(`${file}_actor`)).nodes.find((n) => n.id === 'box1')?.x !== 20 && Date.now() < end; ) await wrong.waitForTimeout(100);
    const attributed = (await currentOf(`${file}_actor`)).nodes.find((n) => n.id === 'box1');
    check(attributed?.x === 20 && attributed?.lastActor === ACTOR, `the server attributes its edit to the token's actor ${ACTOR}, not to the page's`, `${attributed?.lastActor}`);

    const problems = [...page.problems, ...other.problems];
    check(problems.length === 0, 'no console error, page error or failed request on the two pages', problems.join(' | '));
    if (failed > 0) console.log(`calls of the first page: ${page.calls.join(', ')}`);
} finally {
    await Promise.all(browsers.map((b) => b.close()));
    proxy.close();
    server.kill('SIGTERM');
}
console.log(failed === 0 ? 'smoke-live: ok' : `smoke-live: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
