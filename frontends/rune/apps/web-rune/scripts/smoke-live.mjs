// The live smoke of the Rune web app (E8.4.2, slice 3): the real development server (a binary of
// this revision, an in-memory store), the dev proxy, and the page with `?live=1`, driven in
// Chromium: the page loads the file, the status says Connected, an op of the page arrives in the
// log of the server (a Move through the bar), and a second connection sees the change.
//
//   cargo build -p meldframe-server && node apps/web-rune/scripts/smoke-live.mjs [--port N]
//
// Playwright is found through NODE_PATH (it is a tool of the machine, not a dependency of the
// repository). The server is started here: `just dev` is not touched, the store is in memory
// (no DATABASE_URL), and the token is generated for this run.
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './serve.mjs';
import { start as startProxy } from './proxy-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..', '..', '..', '..');
// The server binary is the main workspace's target (the Rune workspace does not build it).
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const VIEWPORT = { width: 1280, height: 800 };

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok' : 'FAIL'}  ${what}${detail ? `  (${detail})` : ''}`);
    if (!ok) failed += 1;
};

const token = randomBytes(24).toString('hex');
// A free port picked before the server starts: the server's own line names the asked address,
// not the one a `:0` bind resolved to.
const { createServer: listenProbe } = await import('node:net');
const serverPort = Number(arg('--server-port', 0)) ||
    (await new Promise((resolve, reject) => {
        const probe = listenProbe();
        probe.listen(0, '127.0.0.1', () => {
            const { port } = probe.address();
            probe.close(() => resolve(port));
        });
        probe.on('error', reject);
    }));
const webPort = Number(arg('--port', 0));
const file = `live_smoke_${Date.now()}`;

// The development server, in memory: MELDFRAME_LISTEN set, no DATABASE_URL.
console.log('starting the development server...');
const server = spawn(
    process.env.MELDFRAME_SERVER_BIN ?? join(repo, 'target', 'debug', 'meldframe-server'),
    [],
    {
        env: {
            ...process.env,
            MELDFRAME_LISTEN: `127.0.0.1:${serverPort}`,
            MELDFRAME_DEV_TOKENS: `${token}:ws_dev:user:dev`,
        },
        stdio: ['ignore', 'pipe', 'pipe'],
    },
);
const serverUp = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('the server did not print its address')), 30_000);
    server.stdout.on('data', (chunk) => {
        const line = String(chunk).split('\n').find((l) => l.includes('127.0.0.1:'));
        if (line) {
            clearTimeout(timer);
            resolve(line.match(/127\.0\.0\.1:(\d+)/)[1]);
        }
    });
    server.stderr.on('data', (chunk) => process.stderr.write(chunk));
});
const serverAddress = `127.0.0.1:${await serverUp}`;
console.log(`server on ${serverAddress}`);

const staticServer = await serve(join(here, '..', '.web'), webPort);
const webAddress = `127.0.0.1:${staticServer.address().port}`;
const proxyServer = await startProxy({
    dir: join(here, '..', '.web'),
    port: 0,
    server: `http://${serverAddress}`,
    token,
});
const pageAddress = `127.0.0.1:${proxyServer.address().port}`;
console.log(`proxy on ${pageAddress} (static ${webAddress})`);

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: VIEWPORT });
const problems = [];
const allRequests = [];
page.on('pageerror', (e) => problems.push(String(e)));
page.on('console', (m) => {
    if (m.type() === 'error') problems.push(m.text());
    if (m.type() === 'warning' && m.text().startsWith('NET:')) console.log('PAGE:', m.text());
});
page.on('request', (r) => allRequests.push(`${r.method()} ${r.url()}`));

await page.goto(`http://${pageAddress}/?live=1&file=${file}`, { waitUntil: 'domcontentloaded' });
await page
    .waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 })
    .catch(async () => {
        const text = await page
            .$eval('#status', (e) => e.textContent)
            .catch(() => '(status gone)');
        console.error('DEBUG status text:', text);
        const tree = await page.evaluate(() => JSON.stringify(globalThis.__meldframeTree).slice(0, 600)).catch(() => '(none)');
        console.error('DEBUG tree:', tree);
        console.error('DEBUG problems:', problems.join('; ').slice(0, 800));
    });

// The page publishes the tree as a JSON string (web.rs `Reflect::set(..., from_str)`).
const treeText = () => page.evaluate(() => globalThis.__meldframeTree ?? 'null').then(JSON.parse);
const statusText = async () => {
    const tree = await treeText();
    const el = (tree.elements ?? []).find((e) => e.key === 'status');
    return el ? el.text : '';
};

// The load puts the file in the app; the connection says Live when the subscribe is answered.
await page.waitForFunction(
    () => {
        const el = (globalThis.__meldframeTree.elements ?? []).find((e) => e.key === 'status');
        return el && /\bConnected\b/.test(el.text);
    },
    null,
    { timeout: 30_000 },
).catch(() => {});
const statusNow = await statusText();
check(/\bConnected\b/.test(statusNow), 'the status says Connected', statusNow);
if (!/\bConnected\b/.test(statusNow)) {
    console.error('DEBUG problems:', problems.join('; ').slice(0, 400));
    const reqs = [];
    page.on('request', (r) => reqs.push(`${r.method()} ${r.url()}`));
    await page.waitForTimeout(3_000);
    console.error('DEBUG requests so far:', allRequests.join(' | '));
    const probe = await page
        .evaluate(() => fetch('/v1/health').then((r) => r.status).catch((e) => `failed ${e}`))
        .catch((e) => `eval failed ${e}`);
    console.error('DEBUG in-page fetch of /v1/health:', probe);
    const fromNode = await fetch(`http://${pageAddress}/v1/health`)
        .then((r) => r.status)
        .catch((e) => `failed ${e}`);
    console.error('DEBUG node fetch through proxy:', fromNode);
    const direct = await fetch(`http://${serverAddress}/v1/health`)
        .then((r) => r.status)
        .catch((e) => `failed ${e}`);
    console.error('DEBUG node fetch direct:', direct);
    for (const e of (await treeText()).elements ?? []) {
        if (e.key || e.text) {
            console.error('PAGE-EL:', e.key, '|', JSON.stringify(e.text));
        }
    }
    console.error(
        'DEBUG snapshot:',
        await fetch(`http://${serverAddress}/v1/files/${file}`, {
            headers: { authorization: `Bearer ${token}` },
        })
            .then((r) => r.text())
            .catch((e) => `failed: ${e}`),
    );
}

// A box to move, made through the server's placeholder tool; the page's socket shows it at once.
const empty = JSON.stringify((await treeText()).elements ?? []);
await fetch(`http://${serverAddress}/v1/files/${file}/tools/example_edit`, {
    method: 'POST',
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: JSON.stringify({
        ops: [
            {
                key: `seed_${Date.now()}`,
                command: {
                    type: 'addNode',
                    node: { id: 'seed1', type: 'rect', x: 10, y: 10, w: 100, h: 60, fill: '#3366cc' },
                },
            },
        ],
    }),
});
const snapshot = (base) =>
    fetch(`${base}/v1/files/${file}`, {
        headers: { authorization: `Bearer ${token}` },
    }).then((r) => r.json());
const emptyLog = await snapshot(`http://${serverAddress}`);
await page.getByRole('button', { name: 'Move' }).click();
await page.waitForTimeout(2_000);
const movedLog = await snapshot(`http://${serverAddress}`);
check(
    (movedLog.seq ?? 0) > (emptyLog.seq ?? 0),
    'the op of the page is in the log of the server',
    `seq ${emptyLog.seq} -> ${movedLog.seq}`,
);

// A second page (a second actor) sees the change over its own socket.
const page2 = await browser.newPage({ viewport: VIEWPORT });
await page2.goto(`http://${pageAddress}/?live=1&file=${file}&actor=user:second`, { waitUntil: 'domcontentloaded' });
await page2.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
const boxesOf = (page3) =>
    page3
        .evaluate(() => globalThis.__meldframeTree ?? 'null')
        .then(JSON.parse)
        .then((tree) => (tree.elements ?? []).filter((e) => e.role === 'box').length);
const boxes2 = await boxesOf(page2);
const boxes1 = await boxesOf(page);
check(boxes2 === boxes1, 'a second connection draws the same file', `${boxes2} vs ${boxes1}`);

check(problems.length === 0, 'no console or page error', problems.join('; ').slice(0, 300));

await browser.close();
staticServer.close();
proxyServer.close();
server.kill('SIGTERM');
console.log(
    failed === 0 ? 'smoke-live: ok' : `smoke-live: ${failed} check(s) failed`,
);
process.exit(failed === 0 ? 0 : 1);
