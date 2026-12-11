// The file list page of the Rune web app (ADR-0029, slice 2) against the real development server (a binary of this revision, in memory,
// the token a person's: `MELDFRAME_REVIEWERS` names its actor, so a delete is made at once), the dev proxy and Chromium. A page opened
// on `?live=1` with no `?file=` is the list of the workspace's files; the checks:
//  - the list: the files the server holds are rows (a title, or the id of a file with none), `GET /v1/files` is answered 200, no file is
//    opened (no request for a file, no live socket) and no editor is drawn;
//  - Create file is one `POST /v1/files` and a new row; Rename of a row (Return in the field) is one `PATCH` and the title is the server's;
//  - a file made outside the page (over REST) shows after Refresh and not before;
//  - Open on a row navigates the page to `?file=<id>`: the editor opens on that file over its own live socket; the File menu's Files entry
//    shows the list again with no reload, and Open on the file that is open goes back to the editor with no reload either;
//  - Delete asks first: the question names the file, Cancel (and Escape) sends nothing, the confirmation is one `DELETE` and the row goes;
//  - a file deleted on one page while another page has it open: the other page shows "This file was deleted." and the list, does not
//    subscribe again (the live socket was closed with 4404 and no new one is opened in the seconds after), and the list does not hold it;
//  - every write the page made carries `application/json`, no request carries an `Authorization` header, and no console error;
//  - a screenshot of the list page at deviceScaleFactor 2 (`--shot FILE`, a temporary file by default).
//
//   bash apps/web-rune/build.sh && cargo build -p meldframe-server --features dev && node apps/web-rune/scripts/files-e2e.mjs [--dir DIR] [--shot FILE]
//
// Playwright is found through NODE_PATH. The server binary is the main workspace's (`target/debug/meldframe-server`, or
// `MELDFRAME_SERVER_BIN`). It starts the server in memory on a free port with a token made for this run: `just dev` is not touched. Each
// page has a browser of its own (a browser draws frames for the front page only). Not run here: a file made again under a name an open page
// holds (the marker: the app seam has it, `files_replaced.rs`), Firefox and WebKit.
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { counters } from './a11y-lib.mjs';
import { VIEWPORT, elementOf, ownProblems, readTree, startStack, until, withoutSessionFallThrough } from './live-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const shot = arg('--shot', join(tmpdir(), 'files-list.png'));
const ACTOR = 'user:dev';
const c = counters();
const { check } = c;
const stamp = Date.now();
const ALPHA = `e2e_alpha_${stamp}`;
const BETA = `e2e_beta_${stamp}`;
const OUTSIDE = `e2e_outside_${stamp}`;
const browsers = [];
let stack;

/** A page of a browser of its own, with what it asked of the server and the writes it made. */
async function openPage(pageUrl, query, { scale = 1 } = {}) {
    const browser = await chromium.launch();
    browsers.push(browser);
    const page = await browser.newPage({ viewport: VIEWPORT, deviceScaleFactor: scale });
    Object.assign(page, { problems: [], requests: [], writes: [], headers: [], sockets: [], navigations: 0 });
    page.on('request', (r) => {
        if (!r.url().includes('/v1/')) return;
        const path = r.url().replace(/^https?:\/\/[^/]+/, '');
        page.requests.push(`${r.method()} ${path}`);
        page.headers.push({ method: r.method(), path, headers: r.headers() });
        if (r.method() !== 'GET') page.writes.push(`${r.method()} ${path}`);
    });
    page.on('websocket', (w) => page.sockets.push(new URL(w.url()).pathname));
    page.on('framenavigated', (f) => f === page.mainFrame() && (page.navigations += 1));
    page.on('console', (m) => m.type() === 'error' && page.problems.push(`console error: ${m.text()} (${m.location().url})`));
    page.on('pageerror', (e) => page.problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => page.problems.push(`request failed: ${r.url()}`));
    page.calls = [];
    page.on('response', (r) => r.url().includes('/v1/') && page.calls.push(`${r.request().method()} ${new URL(r.url()).pathname} ${r.status()}`));
    await page.goto(`${pageUrl}/${query}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    return page;
}

/** The element, or nothing while the page is being navigated (its tree is gone for a moment). */
const look = async (page, key) => elementOf(page, key).catch(() => undefined);
const has = async (page, key) => (await look(page, key)) !== undefined;
const textOf = async (page, key) => (await look(page, key))?.text;
const click = async (page, key) => {
    const el = await until(page, () => look(page, key), 5_000);
    if (!el) throw new Error(`no element keyed ${key}`);
    await page.mouse.click(el.rect[0] + el.rect[2] / 2, el.rect[1] + el.rect[3] / 2);
};
const wait = (page, fn, ms = 10_000) => until(page, fn, ms);
const row = (kind, id) => `file-${kind}-${id}`;

try {
    stack = await startStack({ dir, here, actor: ACTOR, person: true });
    const { pageUrl, asServer, seedBox } = stack;
    console.log(`server ${stack.serverUrl}, page ${pageUrl}`);
    const make = (file, title) => asServer('/v1/files', { method: 'POST', body: JSON.stringify(title ? { file, title } : { file }) });
    const files = async () => (await (await asServer('/v1/files?limit=100')).json()).files;
    const byId = async (id) => (await files()).find((f) => f.id === id);
    check((await make(ALPHA, 'Alpha')).status === 201 && (await make(BETA)).status === 201, 'the server made the two files the page will list');
    await seedBox(ALPHA);

    // The list: a page with no file.
    const list = await openPage(pageUrl, `?live=1&actor=${ACTOR}`, { scale: 2 });
    check(await wait(list, () => has(list, 'files-page'), 30_000), 'a page with no ?file= opens the list of files');
    check(await wait(list, () => has(list, row('open', ALPHA))), 'the list has a row for each file the server holds', (await readTree(list)).elements.filter((e) => /^file-name-/.test(e.key ?? '')).map((e) => e.text).join(', '));
    check((await textOf(list, 'files-title')) === 'Files' && (await textOf(list, row('name', ALPHA))) === 'Alpha' && (await textOf(list, row('name', BETA))) === BETA, 'the heading is Files, a row shows its title or, with none, its id');
    check(list.calls.includes('GET /v1/files 200'), 'the list was read: GET /v1/files answered 200', list.calls.join(', '));
    check(!list.requests.some((r) => r.startsWith('GET /v1/files/')) && list.sockets.length === 0, 'no file was opened and no live socket was made', `${list.requests.join(' | ')}; sockets ${list.sockets.join(' ')}`);
    check(!(await has(list, 'right-card')) && !(await has(list, 'canvas')), 'no editor is drawn');
    await list.waitForTimeout(500);
    await list.screenshot({ path: shot });
    console.log(`screenshot at deviceScaleFactor 2: ${shot}`);

    // Create file.
    const before = new Set((await files()).map((f) => f.id));
    await click(list, 'files-create');
    check(await wait(list, async () => (await files()).length === before.size + 1), 'Create file makes a file on the server');
    const made = (await files()).find((f) => !before.has(f.id));
    check(list.writes.filter((w) => w === 'POST /v1/files').length === 1, 'and it is one POST /v1/files', list.writes.join(' | '));
    check(await wait(list, () => has(list, row('open', made.id))), 'the new file is a row (no title: its id is shown)', made.id);

    // Rename.
    await click(list, row('rename', BETA));
    check(await wait(list, () => has(list, 'file-title')), 'Rename opens the field of the title in the row');
    const field = await elementOf(list, 'file-title');
    await list.mouse.click(field.rect[0] + field.rect[2] / 2, field.rect[1] + field.rect[3] / 2);
    await list.waitForTimeout(300);
    await list.keyboard.press('ControlOrMeta+a');
    await list.keyboard.type('Beta renamed');
    await list.keyboard.press('Enter');
    check(await wait(list, async () => (await byId(BETA))?.title === 'Beta renamed'), 'Return in the field sets the title on the server');
    check(list.writes.filter((w) => w.startsWith('PATCH ')).length === 1, 'as one PATCH', list.writes.join(' | '));
    check(await wait(list, async () => (await textOf(list, row('name', BETA))) === 'Beta renamed'), 'and the row shows it');

    // A file made outside the page shows after Refresh.
    await make(OUTSIDE, 'Made by an agent');
    await list.waitForTimeout(1500);
    check(!(await has(list, row('open', OUTSIDE))), 'a file made outside the page is not shown until the list is read again');
    await click(list, 'files-refresh');
    check(await wait(list, () => has(list, row('open', OUTSIDE))), 'Refresh reads the list and it shows');

    // Delete asks first.
    await click(list, row('delete', OUTSIDE));
    check(await wait(list, () => has(list, 'delete-file-yes')), 'Delete opens a question');
    const asked = await readTree(list);
    check(asked.elements.some((e) => (e.text ?? '').includes('Made by an agent') || (e.label ?? '').includes('Made by an agent')), 'which names the file');
    check(!list.writes.some((w) => w.startsWith('DELETE ')), 'and nothing was sent by that press');
    await click(list, 'delete-file-cancel');
    check(await wait(list, async () => !(await has(list, 'delete-file-yes'))) && !list.writes.some((w) => w.startsWith('DELETE ')) && (await byId(OUTSIDE)) !== undefined, 'Cancel closes it and the file is still there');
    await click(list, row('delete', OUTSIDE));
    await wait(list, () => has(list, 'delete-file-yes'));
    await list.keyboard.press('Escape');
    check(await wait(list, async () => !(await has(list, 'delete-file-yes'))) && !list.writes.some((w) => w.startsWith('DELETE ')), 'Escape closes it the same way');
    await click(list, row('delete', OUTSIDE));
    await wait(list, () => has(list, 'delete-file-yes'));
    await click(list, 'delete-file-yes');
    check(await wait(list, async () => (await byId(OUTSIDE)) === undefined), 'the confirmation deletes the file on the server');
    check(list.writes.filter((w) => w.startsWith('DELETE ')).length === 1, 'as one DELETE', list.writes.join(' | '));
    check(await wait(list, async () => !(await has(list, row('open', OUTSIDE)))), 'and the row goes');

    // Open: the page goes to ?file=<id>.
    await click(list, row('open', ALPHA));
    check(await wait(list, () => has(list, 'right-card'), 30_000), 'Open makes the page start on that file: the editor is drawn');
    check(new URL(list.url()).searchParams.get('file') === ALPHA && new URL(list.url()).searchParams.get('live') === '1', 'the address is ?file=<id> and keeps the rest of the query', list.url());
    check(await wait(list, async () => list.sockets.some((s) => s === `/v1/live/${ALPHA}`)), 'over its own live socket', list.sockets.join(' '));
    check(await wait(list, async () => (await readTree(list)).elements.some((e) => /^layer-/.test(e.key ?? ''))), 'with the Layers panel of the file');

    // The File menu's Files entry: the list again, no reload; Open on the open file goes back, no reload.
    const navigations = list.navigations;
    await click(list, 'file-menu');
    await click(list, 'files');
    check(await wait(list, async () => (await has(list, 'files-page')) && !(await has(list, 'right-card'))), 'the File menu\'s Files entry shows the list in place of the editor');
    check(await wait(list, () => has(list, row('open', ALPHA))), 'with the rows read again');
    await click(list, row('open', ALPHA));
    check(await wait(list, () => has(list, 'right-card')) && list.navigations === navigations, 'Open on the file that is open goes back to the editor with no reload', `${list.navigations - navigations} navigation(s)`);

    // A file deleted while another page has it open.
    const sockets = list.sockets.filter((s) => s === `/v1/live/${ALPHA}`).length;
    const admin = await openPage(pageUrl, `?live=1&actor=${ACTOR}`);
    await wait(admin, () => has(admin, row('open', ALPHA)));
    await click(admin, row('delete', ALPHA));
    await wait(admin, () => has(admin, 'delete-file-yes'));
    await click(admin, 'delete-file-yes');
    check(await wait(admin, async () => (await byId(ALPHA)) === undefined), 'a second page deletes the file the first one has open');
    check(await wait(list, () => has(list, 'files-gone'), 15_000), 'the first page shows that the file is gone', (await readTree(list)).elements.filter((e) => /^files-/.test(e.key ?? '')).map((e) => e.key).join(' '));
    check((await textOf(list, 'files-gone-text'))?.includes('This file was deleted.'), 'in the words "This file was deleted."', await textOf(list, 'files-gone-text'));
    check(await wait(list, async () => (await has(list, 'files-page')) && !(await has(list, row('open', ALPHA)))), 'it is on the list, which does not hold the file');
    await list.waitForTimeout(8_000);
    check(list.sockets.filter((s) => s === `/v1/live/${ALPHA}`).length === sockets, 'and it did not subscribe again (the socket was closed with 4404 and no other was opened in the next 8 seconds)', list.sockets.join(' '));
    check(!list.requests.slice(-40).some((r) => /^GET \/v1\/files\/[^/]+\/changes/.test(r)), 'nor poll the file');

    // What every write carried, and what no request carried.
    for (const p of [list, admin]) {
        const writes = p.headers.filter((h) => h.method !== 'GET');
        check(writes.length > 0 && writes.every((h) => /^application\/json(;|$)/.test(h.headers['content-type'] ?? '')), 'every write of the page is application/json', writes.filter((h) => !/^application\/json/.test(h.headers['content-type'] ?? '')).map((h) => `${h.method} ${h.path}`).join(' | '));
        check(p.headers.every((h) => h.headers.authorization === undefined), 'no request of the page carries an Authorization header (the proxy adds the credential)');
        check(withoutSessionFallThrough(ownProblems(p)).length === 0, 'no console error or page error but the refusals the stack makes', withoutSessionFallThrough(ownProblems(p)).join(' | '));
    }
} finally {
    await Promise.all(browsers.map((b) => b.close()));
    stack?.stop();
}
console.log(c.failed === 0 ? 'files-e2e: ok' : `files-e2e: ${c.failed} check(s) failed`);
process.exit(c.failed === 0 ? 0 : 1);
