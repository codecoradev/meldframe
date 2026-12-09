// The polling fallback of the Rune web app (E8.4.2, box 1) in a browser: the page on `?live=1` against the real development server
// through the dev proxy, on a network that refuses the WebSocket (Playwright closes every socket the page makes at once, which is what
// a browser reports for a refused upgrade) and lets plain HTTP through. It asks:
//  - three socket attempts, and then no more: the page is Connected over polling and the status says so as it does for a socket;
//  - every poll is `GET /v1/files/<file>/changes?after=N` from the number the page holds (never 0 for a file that has ops), with no
//    token in the request;
//  - a change another client makes (the server's own REST) shows on the page without a reload, within a few polls;
//  - the page's own edit is one POST, one op in the log of the server, and the page shows it confirmed (the next poll brings its
//    event, and the app's own pending list is empty: a second edit is not blocked);
//  - a quiet file costs about one request every two seconds, not a loop;
//  - the network gets the socket back: a minute after polling came up the page tries the socket on the side, takes it when it works,
//    and polling stops; a change made after that still shows, over the socket;
//  - `?poll=off` keeps the socket only: the page stays offline (it never polls) and says so; `?poll=only` polls with no socket at all.
//
//   cargo build -p meldframe-server --features dev            (main workspace; its own CARGO_TARGET_DIR)
//   bash frontends/rune/apps/web-rune/build.sh
//   MELDFRAME_SERVER_BIN=<target>/debug/meldframe-server node frontends/rune/apps/web-rune/scripts/poll-e2e.mjs [--root editor|bar] [--dir DIR]
//
// Playwright comes from NODE_PATH. It takes about two and a half minutes (the probe that takes the socket back waits a minute).
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { counters } from './a11y-lib.mjs';
import { ROOTS, elementOf, hasStatus, opener, selectAt, startStack, statusOf } from './live-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const root = arg('--root', 'editor');
if (!Object.hasOwn(ROOTS, root)) {
    console.log(`poll-e2e: --root is editor or bar, not ${root}`);
    process.exit(2);
}
const R = ROOTS[root];
const ACTOR = 'user:dev';
// The app's own backoff after a socket that closes at once is 1 s, then 2 s, then 4 s (jittered): three attempts are a few seconds.
const POLLING_MS = 30_000;
const SHOWN_MS = 12_000;
const PROBE_MS = 60_000 + 15_000;

const c = counters();
const { check } = c;
const stack = await startStack({ dir, here, actor: ACTOR });
const { serverUrl, pageUrl, editIn, currentOf, seedBox } = stack;
console.log(`server ${serverUrl}, page ${pageUrl}`);
const browsers = [];
const open = opener({ chromium, pageUrl, root, browsers, actor: ACTOR });
const status = (p) => statusOf(p, root);
const connected = async (p, ms) => (await hasStatus(p, root, 'Connected', ms)) === 'Connected';
const pollsOf = (p) => p.requests.filter((r) => /^GET \/v1\/files\/[^/?]+\/changes\?/.test(r));
const afterOf = (r) => Number(/after=(\d+)/.exec(r)?.[1]);

async function run() {
    const file = `poll_e2e_${Date.now()}`;
    await seedBox(file);
    const seq0 = (await currentOf(file)).seq;

    const page = await open(file, { outage: true });
    const startedAt = page.startedAt;
    const ok = await connected(page, POLLING_MS);
    const connectedIn = Date.now() - startedAt;
    check(ok, `the page is Connected within ${POLLING_MS / 1000} s with every socket refused`, `${await status(page)} after ${connectedIn} ms`);
    console.log(`     (Connected over polling after ${connectedIn} ms)`);
    check(page.socketUrls.length === 3, 'it made three socket attempts and no more', `${page.socketUrls.length}: ${page.socketUrls.join(', ')}`);
    check(page.sockets.length === 0, 'no socket was kept', String(page.sockets.length));
    const polls = pollsOf(page);
    check(polls.length > 0 && afterOf(polls[0]) === seq0, `the first poll asks for the changes after the number of the load (${seq0}), not 0`, polls[0]);
    check(polls.every((p) => afterOf(p) >= seq0), 'no poll asks from before the number of the load', polls.join(', '));

    const before = await selectAt(page, 60, 40);
    check(before && before.rect[2] === 100 && before.rect[3] === 60, 'the seeded box is on the canvas', JSON.stringify(before?.rect));

    // A change that someone else makes reaches the page over a poll, without a reload.
    await editIn(file, 'srv-1', { type: 'updateNode', id: 'box1', patch: { x: 300 } });
    const sawAt = Date.now();
    const moved = await page
        .waitForFunction((x) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'selection' && e.rect[0] !== x), before?.rect[0] ?? 0, { timeout: SHOWN_MS })
        .then(() => true)
        .catch(() => false);
    check(moved, `a change another client made shows on the page within ${SHOWN_MS / 1000} s, over a poll`, `${await status(page)}`);
    console.log(`     (shown ${Date.now() - sawAt} ms after the change)`);
    // The poll that brought the change asked from the old number; the next one asks from the number of the change.
    for (let end = Date.now() + 6_000; !pollsOf(page).some((p) => afterOf(p) > seq0) && Date.now() < end; ) await page.waitForTimeout(100);
    check(pollsOf(page).some((p) => afterOf(p) > seq0), 'the next polls ask from a later number', pollsOf(page).slice(-3).join(', '));

    // The page's own edit: one POST, one op, and the page is not left waiting for its confirmation.
    const seq = (await currentOf(file)).seq;
    const posts = page.keys.length;
    await R.move(page);
    for (let end = Date.now() + 10_000; (await currentOf(file)).seq === seq && Date.now() < end; ) await page.waitForTimeout(100);
    check((await currentOf(file)).seq === seq + 1 && page.keys.length === posts + 1, 'the edit is one POST and one op in the log of the server', `seq ${seq} to ${(await currentOf(file)).seq}, ${page.keys.length - posts} POST(s)`);
    await page.waitForTimeout(3_000);
    await R.move(page);
    for (let end = Date.now() + 10_000; (await currentOf(file)).seq === seq + 1 && Date.now() < end; ) await page.waitForTimeout(100);
    check((await currentOf(file)).seq === seq + 2 && page.keys.length === posts + 2, 'a second edit goes out too: the first one was confirmed by a poll, nothing waits', `${page.keys.length - posts} POST(s), seq ${(await currentOf(file)).seq}`);

    // A quiet file costs about one request every two seconds.
    const n0 = pollsOf(page).length;
    await page.waitForTimeout(10_000);
    const rate = (pollsOf(page).length - n0) / 10;
    check(rate >= 0.2 && rate <= 1.0, 'a quiet file is polled about every two seconds, not in a loop', `${rate} a second`);

    // No token is in a request of the page: the proxy adds the one the server has.
    check(page.requests.every((r) => !/token|authorization/i.test(r)), 'no request of the page names a token', page.requests.filter((r) => /token/i.test(r)).join(', '));

    // The network gets the socket back: the page tries it on the side a minute after polling came up and keeps it when it works.
    const attempts = page.socketUrls.length;
    page.outage = false;
    for (let end = Date.now() + PROBE_MS; page.sockets.length === 0 && Date.now() < end; ) await page.waitForTimeout(500);
    check(page.sockets.length === 1, 'a minute on, the page tried the socket on the side and kept the one that worked', `${page.sockets.length} socket(s), ${page.socketUrls.length - attempts} new attempt(s)`);
    await page.waitForTimeout(2_000);
    const n1 = pollsOf(page).length;
    await page.waitForTimeout(6_000);
    check(pollsOf(page).length === n1, 'polling has stopped', `${pollsOf(page).length - n1} poll(s) in 6 s`);
    check(await connected(page, 2_000), 'the page is still Connected, with no word of the change', await status(page));
    await editIn(file, 'srv-2', { type: 'updateNode', id: 'box1', patch: { x: 400 } });
    const x1 = (await elementOf(page, 'selection'))?.rect[0];
    const shown = await page
        .waitForFunction((x) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'selection' && e.rect[0] !== x), x1 ?? 0, { timeout: 4_000 })
        .then(() => true)
        .catch(() => false);
    check(shown, 'a change made now shows within 4 s, over the socket', '');
    const problems = page.problems.filter((p) => !/\/v1\//.test(p));
    check(problems.length === 0, 'no console error or page error outside the refused sockets', problems.join(' | '));
}

async function off() {
    const file = `poll_e2e_off_${Date.now()}`;
    await seedBox(file);
    const page = await open(file, { outage: true, query: '&poll=off' });
    await page.waitForTimeout(15_000);
    check(pollsOf(page).length === 0, '?poll=off: the page never asks for changes', pollsOf(page).join(', '));
    check((await status(page)) !== 'Connected', '?poll=off: and it is not Connected with every socket refused', await status(page));
    check(page.socketUrls.length >= 3, '?poll=off: it goes on trying the socket', String(page.socketUrls.length));
}

async function only() {
    const file = `poll_e2e_only_${Date.now()}`;
    await seedBox(file);
    const page = await open(file, { outage: true, query: '&poll=only' });
    check(await connected(page, 10_000), '?poll=only: the page is Connected within 10 s with no socket attempt', await status(page));
    check(page.socketUrls.length === 0, '?poll=only: it made no socket attempt', String(page.socketUrls.length));
    check(pollsOf(page).length > 0, '?poll=only: it polls', page.requests.join(', '));
}

try {
    try {
        await run();
    } finally {
        await Promise.all(browsers.splice(0).map((b) => b.close()));
    }
    for (const part of [off, only]) {
        try {
            await part();
        } finally {
            await Promise.all(browsers.splice(0).map((b) => b.close()));
        }
    }
} catch (e) {
    console.log(`FAIL ${e.stack ?? e}`);
    c.check(false, 'the script ran to its end');
} finally {
    stack.stop();
}
console.log(c.failed === 0 ? 'poll-e2e: all checks passed' : `poll-e2e: ${c.failed} check(s) failed`);
process.exit(c.failed === 0 ? 0 : 1);
