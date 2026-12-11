// What the live scripts of the Rune web app share (E8.4.2): the real development server in memory on a free port with a token made for
// the run, the dev proxy in front of it, a page opened on `?live=1` in a browser of its own with the things a script asks of it, and
// what differs between the two roots the page can open (the editor, which is the default, and the bar of Move and Undo at
// `?root=bar`): where the connection words are, and what an edit through the real controls is. `smoke-live.mjs` runs its transport
// checks on either root and `smoke-live-editor.mjs` the checks only the editor has. Playwright is the machine's: pass its `chromium`.
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer as probeServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { repoRoot, start as startProxy } from './proxy.mjs';

export const VIEWPORT = { width: 1280, height: 800 };

/** A free port, picked before the server starts: its own line names the address it was asked for, not a `:0` it resolved. */
export const freePort = () =>
    new Promise((resolve, reject) => {
        const probe = probeServer();
        probe.once('error', reject);
        probe.listen(0, '127.0.0.1', () => {
            const { port } = probe.address();
            probe.close(() => resolve(port));
        });
    });

/** The words of the connection on a tree: the bar's `status`, or the text inside the editor's `connection` strip. */
export function connectionWords(tree, root) {
    if (root === 'bar') return tree.elements.find((e) => e.key === 'status')?.text ?? '';
    const strip = tree.elements.findIndex((e) => e.key === 'connection');
    return tree.elements.find((e) => e.parent === strip && e.role === 'text')?.text ?? '';
}

/**
 * The words that say why the server did not take the page: on the bar, the status (`Offline, the server did not accept the token
 * (401)`); on the editor the load is refused before there is a file, so it is the error page's detail ("The server answered 401." and, in
 * a build with debug assertions, the developer's hint: see `EDITOR_REFUSAL`).
 */
export function refusalWords(tree, root) {
    if (root === 'bar') return connectionWords(tree, root);
    return tree.elements.find((e) => e.key === 'detail-text')?.text ?? '';
}

/**
 * What the editor's error page says for a load the server answered 401 (`feedback-ui-rune` `failure.rs`: `load_page` and `DEV_HINT`): the
 * status, then the hint for a developer in a build with debug assertions, which the build of a release leaves out.
 */
export const EDITOR_REFUSAL = /^The server answered 401\.( The dev credential is missing or wrong: run `just dev` first, then open the app again\.)?$/;

/**
 * Whether a page has given up waiting for a first load that no answer came to, and how it says so: the bar's status turns to Offline
 * or Reconnecting; the editor has no file to show, so the error page takes its place. Empty while it is still Connecting.
 */
export function gaveUpWords(tree, root) {
    if (root === 'bar') return /^(Offline|Reconnecting)/.test(connectionWords(tree, root)) ? connectionWords(tree, root) : '';
    return tree.elements.some((e) => e.key === 'error-page') ? 'the error page' : '';
}

/**
 * The two roots: the query that opens it, and the press that edits through its real controls. The bar has a Move button; the editor
 * has none, and its keys do the same thing: Shift and the right arrow with a node selected is the coarse nudge (10 units to the right,
 * `Action::Nudge`), which the keys of the window send to the app layer.
 */
export const ROOTS = {
    bar: {
        query: 'root=bar&',
        async move(page) {
            const m = (await readTree(page)).elements.find((e) => e.key === 'move');
            await page.mouse.click(m.rect[0] + m.rect[2] / 2, m.rect[1] + m.rect[3] / 2);
        },
    },
    editor: {
        query: '',
        async move(page) {
            await page.keyboard.press('Shift+ArrowRight');
        },
    },
};

export const readTree = async (page) => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
export const elementOf = async (page, key) => (await readTree(page)).elements.find((e) => e.key === key);

/**
 * The server, the proxy and the helpers over the server's own REST routes. The token is made here and handed to the server through
 * its environment and to the proxy; it is not written anywhere. `actor` is the token's actor, and the token is a person when `person` is
 * set (the server's `MELDFRAME_REVIEWERS` names its actor: a person's delete of a file is made at once, an agent's waits for an approval). `stop` ends both.
 */
export async function startStack({ dir, here, actor = 'user:dev', workspace = 'ws_dev', person = false }) {
    const token = randomBytes(24).toString('hex');
    const serverPort = await freePort();
    // The binary: MELDFRAME_SERVER_BIN, else the main workspace's target directory, which CARGO_TARGET_DIR moves (as load-times.mjs reads it).
    const targetDir = process.env.CARGO_TARGET_DIR ?? join(repoRoot(here), 'target');
    const serverBin = process.env.MELDFRAME_SERVER_BIN ?? join(targetDir, 'debug', 'meldframe-server');
    // The server of a run is in memory with one token: a DATABASE_URL or a MELDFRAME_REVIEWERS exported in the shell must not reach it.
    const env = { ...process.env, MELDFRAME_LISTEN: `127.0.0.1:${serverPort}`, MELDFRAME_DEV_TOKENS: `${token}:${workspace}:${actor}` };
    delete env.DATABASE_URL;
    delete env.MELDFRAME_REVIEWERS;
    if (person) env.MELDFRAME_REVIEWERS = actor;
    const server = spawn(serverBin, [], {
        env,
        // The server makes a folder for uploaded assets where it runs: a scratch folder, not the checkout.
        cwd: tmpdir(),
        stdio: ['ignore', 'pipe', 'inherit'],
    });
    // The child ends with the script, whatever ends the script.
    let killed = false;
    const killServer = () => {
        if (!killed) server.kill('SIGTERM');
        killed = true;
    };
    process.once('exit', killServer);
    try {
        await new Promise((resolve, reject) => {
            const timer = setTimeout(() => reject(new Error(`${serverBin} did not print its address`)), 30_000);
            server.once('error', (e) => (clearTimeout(timer), reject(e)));
            server.once('exit', (code, signal) => (clearTimeout(timer), reject(new Error(`${serverBin} exited (${code ?? signal}) before it printed its address`))));
            server.stdout.on('data', (chunk) => {
                if (String(chunk).includes(`listening on 127.0.0.1:${serverPort}`)) {
                    clearTimeout(timer);
                    resolve();
                }
            });
        });
    } catch (e) {
        killServer();
        throw e;
    }
    const serverUrl = `http://127.0.0.1:${serverPort}`;
    let proxy;
    try {
        proxy = await startProxy({ dir, port: 0, server: serverUrl, token });
    } catch (e) {
        killServer();
        throw e;
    }
    const pageUrl = `http://127.0.0.1:${proxy.address().port}`;
    const asServer = (path, init = {}) => fetch(`${serverUrl}${path}`, { ...init, headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' } });
    const editIn = (name, key, command) => asServer(`/v1/files/${name}/tools/example_edit`, { method: 'POST', body: JSON.stringify({ ops: [{ key, command }] }) });
    return {
        serverUrl,
        pageUrl,
        asServer,
        editIn,
        currentOf: (name) => asServer(`/v1/files/${name}`).then((r) => r.json()),
        seedBox: (name) => editIn(name, 'seed', { type: 'addNode', node: { id: 'box1', type: 'rect', x: 10, y: 10, w: 100, h: 60, fill: '#3366cc' } }),
        stop() {
            proxy.close();
            killServer();
        },
    };
}

/**
 * The opener of pages for one run: `open(name, options)` is a page on `?live=1` for the file `name` on `root`, with what it got wrong
 * (`problems`), what it asked of the server (`calls`), the keys of the ops it posted, its live sockets (all through Playwright, which
 * can close them or refuse the next ones: set `page.outage`), a count of the timers it sets, and the time of its first request for
 * the file and of its first frame. `outage` starts the page with every socket refused, `query` appends to the page's address (`&poll=off`). Each page has a browser of its own: a browser draws frames for the front page only, and a page that
 * draws none handles no change from its socket.
 */
export function opener({ chromium, pageUrl, root, browsers, actor = 'user:dev' }) {
    return async function open(name, { failFirstLoad = false, failWebSocket = false, actor: as = actor, loadStatus, outage = false, query = '', timezoneId } = {}) {
        const browser = await chromium.launch();
        browsers.push(browser);
        const page = await browser.newPage({ viewport: VIEWPORT, timezoneId });
        page.problems = [];
        page.calls = [];
        page.keys = [];
        page.loads = 0;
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
        // A server that is down when the page starts: the first load of the file is cut, the next ones go through. `loadStatus` is an
        // object whose `status` the load is answered with while it is a number (a server that answers an error), `null` lets it through.
        if (failFirstLoad || loadStatus) {
            let cut = false;
            await page.route(`**/v1/files/${name}`, (route) => {
                page.loads += 1;
                if (loadStatus && typeof loadStatus.status === 'number') return route.fulfill({ status: loadStatus.status, body: '{"error":"unavailable"}', contentType: 'application/json' });
                return cut || !failFirstLoad ? route.continue() : ((cut = true), route.abort());
            });
        }
        page.sockets = [];
        page.socketUrls = [];
        page.socketAt = []; // when each attempt was made, for the one at the same index of socketUrls
        page.outage = outage; // every socket the page makes is closed at once (a network that refuses the upgrade), until it is set to false
        page.requests = []; // every request under /v1, as `METHOD path?query`
        page.on('request', (r) => r.url().includes('/v1/') && page.requests.push(`${r.method()} ${r.url().replace(/^https?:\/\/[^/]+/, '')}`));
        if (!failWebSocket) {
            await page.routeWebSocket(/\/v1\/live\//, (ws) => {
                page.socketUrls.push(ws.url());
                page.socketAt.push(Date.now());
                if (page.outage) return void ws.close({ code: 1006 });
                page.sockets.push(ws);
                ws.connectToServer();
            });
        }
        page.on('console', (m) => m.type() === 'error' && page.problems.push(`console error: ${m.text()} (${m.location().url})`));
        page.on('pageerror', (e) => page.problems.push(`page error: ${e.message}`));
        const session404 = new WeakSet();
        page.on('requestfailed', (r) => {
            // Chromium can report a failed body read after it already received the expected 404.
            if (!session404.has(r)) page.problems.push(`request failed: ${r.url()}`);
        });
        page.on('response', (r) => {
            if (r.url() === `${pageUrl}/v1/session` && r.status() === 404) session404.add(r.request());
            if (r.url().includes('/v1/')) page.calls.push(`${r.request().method()} ${new URL(r.url()).pathname} ${r.status()}`);
        });
        // The first request for the file, and the first frame, so that the gap between them does not depend on how long a cold page took.
        page.on('request', (r) => {
            if (page.firstLoad === undefined && r.method() === 'GET' && r.url().endsWith(`/v1/files/${name}`)) page.firstLoad = Date.now();
        });
        page.startedAt = Date.now();
        await page.goto(`${pageUrl}/?${ROOTS[root].query}live=1&file=${name}&actor=${as}${query}`);
        await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
        page.drawnAt = Date.now();
        return page;
    };
}

/**
 * The problems a page logged that are not the refusals a state is made of: a console error, a failed request or a socket that is for
 * a URL under /v1 is the refused load or socket the script asked for; the same for any other URL (a font, the scene) is a problem.
 */
export const ownProblems = (page) => page.problems.filter((m) => !/^console error: Failed to load resource.* \(\S*\/v1\/[^)]*\)$|^console error: WebSocket connection to '\S*\/v1\/\S*' failed|^request failed: \S*\/v1\//.test(m));

/**
 * The console lines a page of a server with no sign-in routes writes, twice, when it starts: the page asks `GET /v1/session` twice, once
 * in the sign-in gate (`web/boot.js`) and once as the app's own check of who is signed in when its network half starts
 * (`AccessOp::CheckSession`, `link_web.rs`). The development-token server has no such route and answers 404, which the gate documents as
 * "no sign-in on this server: open the file as before", and the browser logs each 404 as an error. Only a 404 of exactly that path on
 * this machine is excused, and `withoutSessionFallThrough` excuses at most `times` of them for a page (two by default: a third stays).
 */
export const SESSION_FALL_THROUGH = /^console error: Failed to load resource: the server responded with a status of 404 \(Not Found\) \(http:\/\/127\.0\.0\.1:\d+\/v1\/session\)$/;

/** `problems` without the first `times` lines that are the session fall-through. */
export function withoutSessionFallThrough(problems, times = 2) {
    let left = times;
    return problems.filter((m) => !(left > 0 && SESSION_FALL_THROUGH.test(m) && left--));
}

/** The connection words of a page. */
export const statusOf = async (page, root) => connectionWords(await readTree(page), root);

/** Wait up to `ms` for the connection words of the page to be `words`; the words it has either way. */
export async function hasStatus(page, root, words, ms = 20_000) {
    for (const end = Date.now() + ms; Date.now() < end; ) {
        if ((await statusOf(page, root)) === words) return words;
        await page.waitForTimeout(50);
    }
    return statusOf(page, root);
}

/**
 * Click the canvas at the point (x, y) of the home camera until a selection overlay shows (a frame after the first clicks can
 * be slow on software GL, and a change from the socket may not be drawn yet), for `seconds` at most; the overlay, if any.
 */
export async function selectAt(page, x, y, { seconds = 10, settle = 250 } = {}) {
    const canvas = await elementOf(page, 'canvas');
    for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
        await page.mouse.click(canvas.rect[0] + x, canvas.rect[1] + y);
        await page.waitForTimeout(settle);
        const selection = await elementOf(page, 'selection');
        if (selection) return selection;
    }
    return undefined;
}

/** Poll `fn` every 50 ms until it answers something true, up to `ms`; the answer, or false. */
export async function until(page, fn, ms = 10_000) {
    for (const end = Date.now() + ms; Date.now() < end; ) {
        const v = await fn();
        if (v) return v;
        await page.waitForTimeout(50);
    }
    return false;
}
