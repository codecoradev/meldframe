// Load times of the Rune web app next to the legacy web client (E8.4.4, second box).
//
//   node apps/web-rune/scripts/load-times.mjs [--runs N] [--only rune|legacy] [--networks unthrottled,4g] [--out FILE]
//        [--rune-dir DIR] [--legacy-dir DIR] [--server-bin FILE] [--encoding gzip|identity] [--root editor|bar]
//
// --root is the root the Rune page opens: the editor (the default, the page as a person gets it) or the bar of Move and Undo
// (`?root=bar`, what this script measured before the editor was the default, for the old numbers). Neither opens a server: the page
// reads the scene file served beside it. The editor draws the Layers panel, the Properties panel and the rest of its layout from the
// same four nodes, so its first frame and its time to a click answered are not the bar's: docs/rune-web-budgets.md says by how much.
//
// What it measures, for each client, on a cold and a warm cache, unthrottled and on throttled 4G, N runs each, in one process on
// one machine (so the two clients see the same CPU, the same Chromium and the same software GL):
//   first        Rune:   the time from navigation start to the first frame the app draws (the app sets `globalThis.__meldframeTree`
//                        after each frame it draws: `on_frame_drawn`).
//                legacy: the time to the first row of the Layers panel in the DOM (the file has come over the socket and been
//                        drawn into the page; the canvas is drawn from the same state). THE TWO ARE NOT THE SAME EVENT: a legacy
//                        page has no frame hook, so `first` is for each client's own first sign of the file and the bar below
//                        is judged on `interactive` only.
//   interactive  DEFINITION. The time from navigation start to the moment a click on a box of the canvas is answered: Rune, the first
//                frame whose tree has the selection overlay (`key: selection`); legacy, the first moment the Layers row of that node
//                has `data-selected=true`. The script clicks the box 100 ms apart from the first frame (Rune) or the first layer row
//                (legacy) on, so the figure has about 100 ms of resolution above the true earliest answer. Both pages show the same
//                four nodes (the Rune scene `tools/snap/scenes/fixture.json`; the legacy file gets them over REST) and the box is
//                the same 50 by 40 rectangle. The click point of the legacy page is found once, by colour, before the runs.
//                THE TWO ARE NOT THE SAME EVENT HERE EITHER: Rune's is a frame that has been drawn with the overlay in it; legacy's is a
//                change of the DOM, which comes before Pixi has painted the selection on the canvas. That favours the legacy client by
//                about one frame (16 ms at 60 Hz, more on software GL); no frame hook exists on the legacy side to close the gap.
//   transfer     bytes that had finished arriving over the network 300 ms after the page was interactive (encoded, so gzip counts as
//                gzip; a late font may not be in the count); a warm run that comes from the cache counts 0.
// Cold = a new browser profile on disk for each run and the cache disabled. Warm = a profile that has loaded the page once
// (unthrottled, not measured, then two seconds of idle for the cache and code cache to be written), then the same tab opens the
// page again with the cache on (a plain navigation, not a reload), and that is the measured visit.
// Network: CDP `Network.emulateNetworkConditions`; 4g = 9 Mbit/s down, 1.5 up, 170 ms (budget-lib.mjs). It does not slow a WebSocket,
// so the legacy file (over its socket) arrives faster than it would on a real 4G; the Rune page has no socket yet. No CPU throttle.
// Both clients are served by the same static server (budget-lib.mjs: gzip level 9, one hour of max-age), as a production host would
// serve them, and not by `vite preview` (no compression). The legacy page is the production bundle of `apps/web` (`vite build`, with
// MELDFRAME_WEB_FILE=file_loadtimes), its `/v1` goes through the proxy of that server to an in-memory `meldframe-server` that this
// script starts with a token it makes up (never written to a file or argv). It prints the ratio Rune over legacy of the median
// `interactive` next to the proposed bar of 1.5: the bar is for the OWNER to confirm; nothing here decides it.
// Needs: Playwright on NODE_PATH, a Rune build (build.sh), `apps/web/dist` built (cd apps/web && MELDFRAME_WEB_FILE=file_loadtimes
// npx vite build, with the wasm bridge `just wasm-build` and node_modules) and the server binary (`cargo build -p meldframe-server --features dev-tokens`,
// found in $CARGO_TARGET_DIR/debug or target/debug). Everything it starts is stopped when it ends.
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { NETWORKS, PROPOSED_BAR, machineInfo, ratioAgainstBar, rootOrExit, rootUrl, staticServer, summarize } from './budget-lib.mjs';
import { findBox, seedLegacy } from './load-times-legacy.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '../../../../..');
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const runs = Number(arg('--runs', 5));
const only = arg('--only', null);
const networks = arg('--networks', 'unthrottled,4g').split(',');
const encoding = arg('--encoding', 'gzip');
const runeDir = arg('--rune-dir', join(here, '..', '.web'));
const legacyDir = arg('--legacy-dir', join(repo, 'apps/web/dist'));
const targetDir = process.env.CARGO_TARGET_DIR ?? join(repo, 'target');
const serverBin = arg('--server-bin', join(targetDir, 'debug', 'meldframe-server'));
const outFile = arg('--out', null);
const root = rootOrExit(arg('--root', 'editor'));
const VIEWPORT = { width: 1280, height: 800 };
const RUN_TIMEOUT_MS = 120_000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
if (!Number.isInteger(runs) || runs < 1) throw new Error('--runs needs a whole number of at least 1');
for (const n of networks) if (!(n in NETWORKS)) throw new Error(`unknown network ${n}: ${Object.keys(NETWORKS).join(', ')}`);

// The probes, run in the page before any of its script. Times are performance.now(), which starts at navigation start.
const RUNE_PROBE = () => {
    globalThis.__t = {};
    let value;
    Object.defineProperty(globalThis, '__meldframeTree', {
        configurable: true,
        get: () => value,
        set: (v) => {
            value = v;
            globalThis.__t.first ??= performance.now();
            if (!globalThis.__t.sel && /"key"\s*:\s*"selection"/.test(v)) globalThis.__t.sel = performance.now();
        },
    });
};
const LEGACY_PROBE = () => {
    globalThis.__t = {};
    new MutationObserver(() => {
        if (!globalThis.__t.first && document.querySelector('[data-testid=layer]')) globalThis.__t.first = performance.now();
        if (globalThis.__t.first && !globalThis.__t.sel && document.querySelector('[data-testid=layer][data-selected=true]')) globalThis.__t.sel = performance.now();
    }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-selected'] });
};

/** Where to click to select the box, in page pixels: Rune from its first tree, legacy from the colour found before the runs. */
const clickPoint = {
    rune: async (page) => {
        const tree = JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
        const canvas = tree.elements.find((e) => e.key === 'canvas');
        return { x: canvas.rect[0] + 135, y: canvas.rect[1] + 130 }; // the box of the scene: world 110,110, 50 by 40, home camera
    },
    legacy: async () => legacyPoint,
};
let legacyPoint = null;

/** One visit: navigate, wait for the first sign, click until the click is answered. Returns { first, interactive, transfer }. */
async function visit(ctx, kind, url, network) {
    const page = await ctx.newPage();
    const cdp = await ctx.newCDPSession(page);
    await cdp.send('Network.enable');
    await cdp.send('Network.setCacheDisabled', { cacheDisabled: network.cold });
    if (network.profile) await cdp.send('Network.emulateNetworkConditions', network.profile);
    let transfer = 0;
    cdp.on('Network.loadingFinished', (e) => (transfer += e.encodedDataLength));
    const problems = [];
    page.on('pageerror', (e) => problems.push(e.message));
    await page.addInitScript(kind === 'rune' ? RUNE_PROBE : LEGACY_PROBE);
    await page.goto(url, { waitUntil: 'commit', timeout: RUN_TIMEOUT_MS });
    await page.waitForFunction(() => globalThis.__t?.first !== undefined, null, { timeout: RUN_TIMEOUT_MS, polling: 'raf' });
    const point = await clickPoint[kind](page);
    const deadline = Date.now() + RUN_TIMEOUT_MS;
    while (!(await page.evaluate(() => globalThis.__t.sel))) {
        if (Date.now() > deadline) throw new Error(`the click was never answered (${problems.join('; ')})`);
        await page.mouse.click(point.x, point.y);
        await sleep(100);
    }
    const t = await page.evaluate(() => globalThis.__t);
    await sleep(300); // let the last transfers finish before the count
    await page.close();
    return { first: t.first, interactive: t.sel, transfer, problems };
}

/** One measured run: a new profile; cold = cache disabled, warm = primed first. */
async function measure(browserArgs, kind, url, cache, networkName) {
    const dir = mkdtempSync(join(tmpdir(), 'e844-profile-'));
    const ctx = await chromium.launchPersistentContext(dir, { viewport: VIEWPORT, deviceScaleFactor: 2, ...browserArgs });
    try {
        if (cache === 'warm') {
            await visit(ctx, kind, url, { cold: false, profile: null }); // the prime: unthrottled, not measured
            await sleep(2000);
        }
        return await visit(ctx, kind, url, { cold: cache === 'cold', profile: NETWORKS[networkName] });
    } finally {
        await ctx.close();
        rmSync(dir, { recursive: true, force: true });
    }
}

const stops = [];
const stopAll = () => stops.splice(0).forEach((f) => f());
process.on('exit', stopAll);
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => process.exit(130));

const clients = [];
const rune = await staticServer(runeDir, { encoding });
stops.push(() => rune.close());
if (only !== 'legacy') clients.push({ kind: 'rune', url: rootUrl(rune.url, root) });

if (only !== 'rune') {
    for (const [what, path] of [['the server binary (cargo build -p meldframe-server --features dev-tokens)', serverBin], ['the legacy build (apps/web: MELDFRAME_WEB_FILE=file_loadtimes npx vite build)', join(legacyDir, 'index.html')]]) {
        if (!existsSync(path)) throw new Error(`missing ${what}: ${path}`);
    }
    const token = randomBytes(24).toString('hex');
    const port = 20000 + Math.floor(Math.random() * 20000);
    const server = spawn(serverBin, [], {
        env: { PATH: process.env.PATH, MELDFRAME_DEV_TOKENS: `${token}:ws_loadtimes:agent:loadtimes`, MELDFRAME_LISTEN: `127.0.0.1:${port}` },
        stdio: 'ignore',
    });
    stops.push(() => server.kill());
    const serverUrl = `http://127.0.0.1:${port}`;
    for (let i = 0; i < 100; i += 1) {
        if (await fetch(`${serverUrl}/v1/health`).then((r) => r.ok, () => false)) break;
        await sleep(100);
    }
    await seedLegacy(serverUrl, token, 'file_loadtimes', JSON.parse(readFileSync(join(repo, 'frontends/rune/tools/snap/scenes/fixture.json'), 'utf8')).nodes);
    const legacy = await staticServer(legacyDir, { encoding, proxy: { prefix: '/v1', target: serverUrl, token } });
    stops.push(() => legacy.close());
    clients.push({ kind: 'legacy', url: `${legacy.url}/` });
}

const browser = await chromium.launch();
const machine = await machineInfo(browser, await browser.newPage());
const warmupPage = await (await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 2 })).newPage();
const legacyClient = clients.find((c) => c.kind === 'legacy');
if (legacyClient) {
    await warmupPage.goto(legacyClient.url);
    await warmupPage.waitForSelector('[data-testid=layer]', { timeout: 60_000 });
    await sleep(1500);
    legacyPoint = await findBox(warmupPage, '#3366cc');
    if (!legacyPoint) throw new Error('the box of the legacy page was not found by its colour');
}
await browser.close();

console.log(`machine: ${machine.cpu}; ${machine.memoryGiB} GiB; Chromium ${machine.chromium} (headless, Playwright); GL: ${machine.glRenderer}${machine.softwareGl ? ' (software, not a real GPU)' : ''}; node ${machine.node}`);
console.log(`root: ${root}; runs: ${runs} per cell; viewport ${VIEWPORT.width}x${VIEWPORT.height} at 2x; served with ${encoding}; legacy click point ${legacyPoint ? `${Math.round(legacyPoint.x)},${Math.round(legacyPoint.y)}` : 'none'}`);

const results = {};
for (const client of clients) {
    for (const net of networks) {
        for (const cache of ['cold', 'warm']) {
            const cell = { first: [], interactive: [], transfer: [], failures: [] };
            for (let i = 0; i < runs; i += 1) {
                try {
                    const r = await measure({}, client.kind, client.url, cache, net);
                    cell.first.push(r.first);
                    cell.interactive.push(r.interactive);
                    cell.transfer.push(r.transfer);
                    if (r.problems.length) cell.failures.push(...r.problems);
                } catch (e) {
                    cell.failures.push(String(e.message ?? e).split('\n')[0]);
                }
            }
            results[`${client.kind}/${net}/${cache}`] = cell;
            const f = summarize(cell.first), t = summarize(cell.interactive);
            console.log(`${client.kind.padEnd(6)} ${net.padEnd(11)} ${cache}  first ${fmt(f)}  interactive ${fmt(t)}  transfer median ${Math.round(summarize(cell.transfer).median ?? 0)} B${cell.failures.length ? `  FAILURES: ${cell.failures.join(' | ')}` : ''}`);
        }
    }
}
function fmt(s) {
    return s.n === 0 ? 'no data' : `n=${s.n} min ${Math.round(s.min)} / median ${Math.round(s.median)} / max ${Math.round(s.max)} ms`;
}

if (clients.length === 2) {
    console.log(`\nRune over legacy, median interactive (the proposed bar is ${PROPOSED_BAR}x; the owner confirms it; this decides nothing):`);
    for (const net of networks) for (const cache of ['cold', 'warm']) {
        const a = summarize(results[`rune/${net}/${cache}`].interactive).median, b = summarize(results[`legacy/${net}/${cache}`].interactive).median;
        const r = ratioAgainstBar(a, b);
        console.log(`  ${net.padEnd(11)} ${cache}  Rune ${Math.round(a)} ms / legacy ${Math.round(b)} ms = ${r.ratio === null ? 'n/a' : `${r.ratio.toFixed(2)}x`} (${r.withinProposedBar === null ? 'n/a' : r.withinProposedBar ? 'within' : 'over'} the proposed bar)`);
    }
}
if (outFile) writeFileSync(outFile, `${JSON.stringify({ machine, runs, encoding, results }, null, 2)}\n`);
stopAll();
process.exit(0);
