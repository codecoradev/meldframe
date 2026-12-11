// The container image of the server, in a browser: the root URL of a deployment is the sign-in gate and then the editor, not the
// standalone scene (the live default of `MELDFRAME_WEB_LIVE_DEFAULT=1`, which the Dockerfile sets for the web stage).
//
//   sh scripts/image.sh build
//   cargo build -p meldframe-fake-idp
//   node frontends/rune/apps/web-rune/scripts/image-e2e.mjs --image meldframe-server:<tag> [--idp-bin PATH] [--docker docker]
//
// Playwright comes from NODE_PATH, and Chromium only. The fake identity provider (`meldframe-fake-idp-serve`, fixed test keys)
// listens on a loopback port; the image runs with `--network host`, so the provider's loopback is the server's (the one
// arrangement in which this build, which takes an http loopback issuer only, can sign anyone in), in memory, with `open` sign-up
// and a throwaway client secret made for the run and handed to docker by the name of the variable, never in a command line.
// What it asks: `/` with no query shows the sign-in gate (a request to `/v1/session` that is answered 401, a Sign in link, no
// canvas, no app tree, no request for `scene.json` or the wasm, and no Content-Security-Policy violation); `/?live=0` is the
// standalone scene (the scene file is fetched and a frame drawn); Sign in goes through the provider and back to `/` and the
// page opens the list of the workspace's files (a frame drawn, `/v1/session` 200, `GET /v1/files` answered 200, no file opened and no
// `/v1/live` socket, no request for `scene.json`); `/?file=file_dev` signed in opens the editor on that file of the server (a frame
// drawn, the page's own `/v1/live` socket open, no request for `scene.json`), and the only Content-Security-Policy violation of the page is the known one of Rune's browser glue (its print
// stylesheet: the same one `csp-page.mjs` asserts, KNOWN_VIOLATION there), once. Not run: any browser but Chromium, TLS, Postgres.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import net from 'node:net';
import { join } from 'node:path';
import { randomBytes } from 'node:crypto';

const { chromium } = createRequire(import.meta.url)('playwright');
const root = new URL('../../../../../', import.meta.url).pathname;
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const image = arg('--image', '');
const docker = arg('--docker', 'docker');
const idpBin = arg('--idp-bin', join(process.env.CARGO_TARGET_DIR ?? join(root, 'target'), 'debug', 'meldframe-fake-idp-serve'));
if (!image) {
    console.error('image-e2e: --image <the image to run> is needed');
    process.exit(2);
}
if (!existsSync(idpBin)) {
    console.error(`image-e2e: no provider binary at ${idpBin} (cargo build -p meldframe-fake-idp, or --idp-bin)`);
    process.exit(2);
}

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const freePort = () =>
    new Promise((resolve, reject) => {
        const s = net.createServer();
        s.listen(0, '127.0.0.1', () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
        s.on('error', reject);
    });

async function until(what, fn, ms = 30_000) {
    const end = Date.now() + ms;
    while (Date.now() < end) {
        const v = await fn();
        if (v) return v;
        await sleep(150);
    }
    throw new Error(`timed out waiting for ${what}`);
}

// The known gap of Rune's glue, as `csp-page.mjs` has it (its comment says what it is and when it goes).
const KNOWN_VIOLATION = /^style-src-elem blocked inline \(enforce\) at \S*\/snippets\/rune-[0-9a-f]+\/src\/platform\/web\/bridge\.js:\d+$/;
const describe = (v) => `${v.effectiveDirective} blocked ${v.blockedURI === '' ? 'inline' : v.blockedURI.slice(0, 80)} (${v.disposition}) at ${v.sourceFile || 'the page'}:${v.lineNumber}`;

/** A page of a fresh context that records the violations, the requests, the sockets and the frames it draws. */
async function open(browser) {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    const seen = { violations: [], requests: [], statuses: new Map(), sockets: [], refused: [], errors: [], consoleErrors: [], frame: false };
    page.on('request', (r) => seen.requests.push(new URL(r.url()).pathname));
    page.on('response', (r) => {
        seen.statuses.set(new URL(r.url()).pathname, r.status());
        if (r.status() >= 400) seen.refused.push(`${new URL(r.url()).pathname} ${r.status()}`);
    });
    page.on('websocket', (w) => seen.sockets.push(new URL(w.url()).pathname));
    page.on('pageerror', (e) => seen.errors.push(e.message));
    page.on('console', (m) => {
        if (m.type() === 'error') seen.consoleErrors.push(m.text());
    });
    await page.exposeFunction('__violation', (v) => seen.violations.push(describe(v)));
    await page.addInitScript(() => {
        document.addEventListener('securitypolicyviolation', (e) =>
            globalThis.__violation({ effectiveDirective: e.effectiveDirective, blockedURI: e.blockedURI, disposition: e.disposition, sourceFile: e.sourceFile, lineNumber: e.lineNumber }),
        );
        let value;
        Object.defineProperty(globalThis, '__meldframeTree', { configurable: true, get: () => value, set: (v) => { value = v; globalThis.__frameDrawn = true; } });
    });
    return { context, page, seen };
}

const framed = (page) => page.waitForFunction(() => globalThis.__frameDrawn === true, null, { timeout: 30_000 }).then(() => true, () => false);
const treeSize = (page) => page.evaluate(() => globalThis.__meldframeTree ?? '').then((t) => { try { return JSON.parse(t).elements.length; } catch { return 0; } });

const port = await freePort();
const origin = `http://127.0.0.1:${port}`;
const secret = randomBytes(24).toString('hex');
const children = [];
let container = '';
const cleanup = () => {
    if (container) spawnSync(docker, ['rm', '-f', container], { stdio: 'ignore' });
    for (const c of children) c.kill('SIGTERM');
};
process.on('exit', cleanup);
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => process.exit(130));

// The provider: the client id and secret in its environment, one registered client at the origin of the server.
const idp = spawn(idpBin, ['--origin', origin], {
    env: { ...process.env, MELDFRAME_FAKE_IDP_CLIENT_ID: 'meldframe-web', MELDFRAME_FAKE_IDP_CLIENT_SECRET: secret },
    stdio: ['ignore', 'pipe', 'pipe'],
});
children.push(idp);
const idpLines = [];
for (const stream of [idp.stdout, idp.stderr]) stream.on('data', (d) => idpLines.push(...String(d).split('\n').filter(Boolean)));
const issuer = await until('the provider to say READY', () => idpLines.find((l) => l.startsWith('READY '))?.slice(6));

// The image, in memory, with the sign-in of this provider. The secret goes by the name of the variable.
const run = spawnSync(
    docker,
    [
        'run', '--detach', '--rm', '--network', 'host', '--read-only', '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges',
        '--env', `MELDFRAME_LISTEN=127.0.0.1:${port}`, '--env', `MELDFRAME_PUBLIC_ORIGIN=${origin}`, '--env', `MELDFRAME_OIDC_ISSUER=${issuer}`,
        '--env', 'MELDFRAME_OIDC_CLIENT_ID=meldframe-web', '--env', 'MELDFRAME_OIDC_CLIENT_SECRET', '--env', 'MELDFRAME_SIGNUP=open',
        '--tmpfs', '/var/lib/meldframe/assets:uid=10001,gid=10001', image,
    ],
    { env: { ...process.env, MELDFRAME_OIDC_CLIENT_SECRET: secret }, encoding: 'utf8' },
);
if (run.status !== 0) {
    console.error(`image-e2e: docker run failed: ${run.stderr}`);
    process.exit(2);
}
container = run.stdout.trim();
await until('the server to answer /v1/health', async () => (await fetch(`${origin}/v1/health`).then((r) => r.status, () => 0)) === 200);

const browser = await chromium.launch();
try {
    // 1. `/`: the gate. Nothing of the app, the scene or the editor is loaded.
    {
        const { context, page, seen } = await open(browser);
        const response = await page.goto(`${origin}/`);
        const gate = await page.getByRole('link', { name: 'Sign in' }).waitFor({ timeout: 15_000 }).then(() => true, () => false);
        check(gate, '/: the sign-in gate is shown');
        await sleep(1500);
        const csp = response?.headers()['content-security-policy'] ?? '';
        check(csp.includes("script-src 'self' 'wasm-unsafe-eval'") && !csp.includes('unsafe-inline'), '/: the page came with the real policy', csp);
        check(seen.statuses.get('/v1/session') === 401, '/: the page asked /v1/session and the server said 401', String(seen.statuses.get('/v1/session')));
        const text = await page.locator('#status').innerText().catch(() => '');
        check(/Sign in to open your designs/.test(text), '/: the gate says what it is for', text);
        const href = await page.getByRole('link', { name: 'Sign in' }).getAttribute('href', { timeout: 2000 }).catch(() => null);
        check(href === '/v1/auth/login?return_to=%2F', '/: Sign in goes to the login route and returns to /', String(href));
        check(!seen.requests.includes('/scene.json'), '/: no request for scene.json (it is not the standalone scene)', seen.requests.join(' '));
        check(!seen.requests.includes('/app_bg.wasm'), '/: the wasm is not fetched before a person is signed in', seen.requests.join(' '));
        check((await page.locator('canvas').count()) === 0 && (await treeSize(page)) === 0 && !seen.frame, '/: no canvas, no app tree and no frame: no editor');
        check(!seen.requests.some((p) => p.startsWith('/v1/live') || p.startsWith('/v1/files')) && seen.sockets.length === 0, '/: no file request and no socket');
        check(seen.violations.length === 0, '/: no Content-Security-Policy violation at the gate', seen.violations.join(' | '));
        check(seen.errors.length === 0, '/: no script error', seen.errors.join(' | '));
        await context.close();
    }

    // 2. `/?live=0`: the standalone scene is still there for whoever asks.
    {
        const { context, page, seen } = await open(browser);
        await page.goto(`${origin}/?live=0`);
        const drew = await framed(page);
        check(drew && seen.requests.includes('/scene.json') && !seen.requests.includes('/v1/session'), '/?live=0: the scene file is fetched, no session is asked and a frame is drawn');
        await context.close();
    }

    // 3. Sign in: the provider signs the scripted person in and sends the page back to `/`; the editor opens on the server's file.
    {
        const { context, page, seen } = await open(browser);
        await page.goto(`${origin}/`);
        await page.getByRole('link', { name: 'Sign in' }).click({ timeout: 15_000 }).catch(() => {});
        const drew = await framed(page);
        check(drew, 'signed in: the app drew a frame at / (the list of files, behind the gate)');
        await sleep(1500);
        check(new URL(page.url()).pathname === '/' && seen.statuses.get('/v1/session') === 200, 'signed in: back at /, and /v1/session says 200', `${page.url()} ${seen.statuses.get('/v1/session')}`);
        check(!seen.requests.includes('/scene.json'), 'signed in: the scene file was never requested');
        check(seen.statuses.get('/v1/files') === 200, 'signed in: the page read the list of files (GET /v1/files answered 200)', String(seen.statuses.get('/v1/files')));
        check(!seen.requests.some((p) => p.startsWith('/v1/files/')) && seen.sockets.length === 0, 'signed in: no file was opened and no socket (the page is the list, not an editor)', seen.requests.join(' '));
        check((await treeSize(page)) > 5, 'signed in: the element tree is the list page\'s', String(await treeSize(page)));
        const listViolations = seen.violations.length;
        // The link of a row, opened by hand: the editor on that file, over its own socket.
        await page.goto(`${origin}/?file=file_dev`);
        check(await framed(page), 'signed in: /?file=file_dev drew a frame (the editor)');
        await sleep(1500);
        check(seen.sockets.some((p) => p.startsWith('/v1/live/')), 'signed in: the editor opened its own /v1/live socket', seen.sockets.join(' '));
        check((await treeSize(page)) > 5, 'signed in: the element tree is the editor\'s', String(await treeSize(page)));
        const unknown = seen.violations.filter((v) => !KNOWN_VIOLATION.test(v));
        check(unknown.length === 0, 'signed in: no Content-Security-Policy violation but the known one of Rune\'s glue', unknown.join(' | '));
        check(listViolations === 1 && seen.violations.length - unknown.length === 2, 'signed in: the known violation is there once for each page that started (the list and the editor)', seen.violations.join(' | '));
        const cookies = await context.cookies(origin);
        check(cookies.length === 1 && cookies[0].httpOnly, 'signed in: one cookie, and the page cannot read it', JSON.stringify(cookies.map((c) => [c.name, c.httpOnly])));
        // The browser logs each answer of 400 or more as a console error; those are judged by their own list: the 401 of the session
        // before the sign-in, and the 404 of a file the server does not know yet (it opens empty), and nothing else.
        const allowed = new Set(['/v1/session 401', '/v1/files/file_dev 404', '/favicon.ico 404']);
        const odd = seen.refused.filter((r) => !allowed.has(r));
        check(odd.length === 0, 'signed in: every request was answered but the session before the sign-in and the file the server does not know', odd.join(' | '));
        const loud = seen.consoleErrors.filter((l) => !/Content Security Policy|Applying inline style|Failed to load resource/.test(l));
        check(loud.length === 0 && seen.errors.length === 0, 'signed in: no console error and no script error besides the known one', [...loud, ...seen.errors].join(' | '));
        await context.close();
    }
} finally {
    await browser.close();
}

console.log(failed === 0 ? 'image-e2e: all checks passed' : `image-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
