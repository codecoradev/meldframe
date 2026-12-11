// The live smoke of the editor root of the Rune web app (E8.4.2): what only the editor has, against the real development server (a
// binary of this revision, in memory), the dev proxy and the page opened as it opens by default with `?live=1`, in Chromium. The
// transport checks (the load, the socket, the edit as one POST, a second page, a killed socket, a file the server does not know, a
// failed first load) are `smoke-live.mjs`, which runs them on this root too; this script asks about the editor's own parts:
//  - the load: the Layers panel lists the nodes the server sent, by name, the file's name is in the Layers header, a click on the
//    canvas selects a node and the Layers row and the Properties panel follow;
//  - the Activity tab displays a UTC timestamp in the browser's time zone;
//  - an edit through the real controls: Shift and the right arrow is one POST and one op (the node 10 to the right, as the page's
//    actor), and a number typed in the X field of the Properties panel is one POST and one op too;
//  - a second page shows the edits on its canvas and in its Properties panel, and a node an agent adds over REST shows in its Layers
//    panel with no reload;
//  - the feedback layer: a killed socket the server then refuses shows the banner with Retry now in a polite status; Retry now, pressed
//    just after an automatic attempt (the next one is seconds away, from the app's own backoff), makes a new attempt within a second;
//    with the server still refusing the page stays offline; and with the server back, Retry now pressed just after a refused attempt
//    makes it Connected within two seconds, the banner goes and what was added meanwhile is in the Layers panel;
//  - a file the server does not know: the empty state, Add a frame is one POST and one op (a frame in the file), and the empty state goes;
//  - a load the server answers 500: the error page in place of the editor; Try again, pressed just after the page's own retry, asks again
//    at once; its own answer (a 500 again) leaves the error page up; and, with the server back, Try again opens the editor within two
//    seconds, where the page's own retry is seconds away.
// What each timing check rules out was shown by a mutant of this script: with the click taken out, the check fails (see AGENTS.md).
//
//   bash apps/web-rune/build.sh && cargo build -p meldframe-server --features dev && node apps/web-rune/scripts/smoke-live-editor.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH. The server binary is the main workspace's (`target/debug/meldframe-server`, or
// `MELDFRAME_SERVER_BIN`). It starts the server in memory on a free port with a token made for this run: `just dev` is not touched. It
// takes about a minute. Each page has a browser of its own (a browser draws frames for the front page only).
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { counters } from './a11y-lib.mjs';
import { elementOf, hasStatus, opener, ownProblems, readTree, selectAt, startStack, statusOf, until } from './live-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const ACTOR = 'user:dev';
const c = counters();
const { check } = c;
// The mutants of the timing checks (MELDFRAME_MUTANT=no-retry-click|no-try-click): the click is taken out, and the check must fail.
const MUTANT = process.env.MELDFRAME_MUTANT ?? '';
if (!['', 'no-retry-click', 'no-try-click'].includes(MUTANT)) throw new Error(`MELDFRAME_MUTANT is no-retry-click or no-try-click, not ${MUTANT}`);
if (MUTANT) console.log(`MUTANT ${MUTANT}: a click is taken out on purpose, the check after it must fail`);

// The fixture is read before the server starts: a missing file must not leave a server behind.
const scene = JSON.parse(readFileSync(join(here, '..', '..', '..', 'tools', 'snap', 'scenes', 'fixture.json'), 'utf8'));
const stamp = Date.now();
const browsers = [];
let stack;
const has = async (page, key) => (await elementOf(page, key)) !== undefined;
const rowNames = async (page) => (await readTree(page)).elements.filter((e) => /^pick-/.test(e.key ?? '')).map((e) => e.label);
const fieldText = async (page, label) => (await readTree(page)).elements.find((e) => e.role === 'textbox' && e.label === label)?.text;
// A button can be absent for a moment (Retry now is gone while an attempt is made, about a tenth of a second): wait for it.
const click = async (page, key) => {
    const el = await until(page, () => elementOf(page, key), 3_000);
    const r = el.rect;
    await page.mouse.click(r[0] + r[2] / 2, r[1] + r[3] / 2);
};
const own = ownProblems;

try {
    stack = await startStack({ dir, here, actor: ACTOR });
    const { pageUrl, asServer, currentOf } = stack;
    console.log(`server ${stack.serverUrl}, page ${pageUrl}`);
    const open = opener({ chromium, pageUrl, root: 'editor', browsers, actor: ACTOR });
    const seed = (name) => asServer(`/v1/files/${name}/tools/apply_commands`, { method: 'POST', body: JSON.stringify({ ops: scene.nodes.map((node, i) => ({ key: `seed-${i}`, command: { type: 'addNode', node } })) }) });
    const nodeOf = async (name, id) => (await currentOf(name)).nodes.find((n) => n.id === id);
    // The load.
    const file = `live_editor_${stamp}`;
    await seed(file);
    // This page is the one whose sockets are refused below, to ask the app's own backoff and Retry now: it keeps the socket only
    // (`?poll=off`). With the polling fallback on (the default since #859) the page takes up polling after the third refused attempt and says
    // Connected again, which is what `poll-e2e.mjs` asks; the timing of the socket's retries is asked here.
    const page = await open(file, { query: '&poll=off', timezoneId: 'Asia/Jakarta' });
    check((await hasStatus(page, 'editor', 'Connected')) === 'Connected', 'the status strip says Connected', await statusOf(page, 'editor'));
    await until(page, async () => (await rowNames(page)).length === 4, 10_000);
    check(JSON.stringify(await rowNames(page)) === JSON.stringify(['Page', 'Pill', 'Card', 'Box']), 'the Layers panel lists the nodes the server sent, by name', (await rowNames(page)).join(', '));
    const header = (await readTree(page)).elements.find((e) => e.key === 'file-name' && e.role === 'text');
    check(header?.text === file, "the Layers header names the file", String(header?.text));
    check(!(await has(page, 'empty-state')) && !(await has(page, 'banner-connection')) && !(await has(page, 'error-page')), 'no empty state, banner or error page over a file that loaded');
    const box = await selectAt(page, 135, 130);
    check(box && box.rect[2] === 50 && box.rect[3] === 40, 'a click on the canvas selects the Box: its 50 by 40 rectangle', JSON.stringify(box?.rect));
    await until(page, async () => (await fieldText(page, 'Name')) === 'Box');
    check((await fieldText(page, 'Name')) === 'Box' && (await fieldText(page, 'X')) === '10', 'and the Properties panel shows it: name Box, X 10', `${await fieldText(page, 'Name')}, ${await fieldText(page, 'X')}`);
    const rowFill = async (id) => (await elementOf(page, `layer-${id}`))?.fill;
    check(await until(page, async () => (await rowFill('r1')) !== (await rowFill('r2')), 5_000), 'and its row in the Layers panel is drawn differently from the unselected row of the Pill', `Box ${await rowFill('r1')}, Pill ${await rowFill('r2')}`);

    // The Activity list supplies a fixed UTC instant so the browser's conversion is independent of the server clock.
    const batchPath = `**/v1/files/${file}/batches**`;
    await page.route(batchPath, (route) => route.fulfill({ json: {
        batches: [{
            n: 1, rev: 1, actor: 'agent:clock', keyPrefix: 'timezone', tool: 'apply_commands',
            commands: 1, written: 1, atomic: false, firstSeq: 1, lastSeq: 1,
            atMs: 1_700_000_000_000, review: 'unreviewed',
        }],
        hasMore: false, unreviewedCount: 1, canReview: true,
    } }));
    await click(page, 'tab-activity');
    const clock = await until(page, () => elementOf(page, 'clock@11.agent:clock.timezone'), 5_000);
    check(clock?.text === '05:13:20', 'Activity shows 22:13:20 UTC as 05:13:20 in Jakarta', clock?.text);
    await click(page, 'tab-design');
    await page.unroute(batchPath);
    await selectAt(page, 135, 130);

    // An edit through the real controls: one POST and one op each.
    const seq0 = (await currentOf(file)).seq;
    await page.keyboard.press('Shift+ArrowRight');
    await until(page, async () => (await nodeOf(file, 'r1'))?.x === 20, 10_000);
    const afterKey = await nodeOf(file, 'r1');
    check(afterKey?.x === 20 && afterKey.lastActor === ACTOR && (await currentOf(file)).seq === seq0 + 1 && page.keys.length === 1, 'Shift and the right arrow is one POST and one op: the Box is at x 20, as the page\'s actor', `x ${afterKey?.x}, seq ${seq0} to ${(await currentOf(file)).seq}, ${page.keys.length} POST(s)`);
    check(await until(page, async () => (await fieldText(page, 'X')) === '20', 10_000), 'and the Properties panel shows X 20 once the server confirmed it', String(await fieldText(page, 'X')));
    const x = (await readTree(page)).elements.find((e) => e.role === 'textbox' && e.label === 'X').rect;
    await page.mouse.click(x[0] + x[2] / 2, x[1] + x[3] / 2);
    await page.waitForTimeout(400);
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('45');
    await page.keyboard.press('Enter');
    await until(page, async () => (await nodeOf(file, 'r1'))?.x === 45, 10_000);
    const afterType = await nodeOf(file, 'r1');
    check(afterType?.x === 45 && (await currentOf(file)).seq === seq0 + 2 && page.keys.length === 2, 'a number typed in the X field is one more POST and one more op: x 45', `x ${afterType?.x}, seq ${(await currentOf(file)).seq}, ${page.keys.length} POST(s)`);

    // A second page: the edits on its canvas and in its Properties panel, and a node an agent adds in its Layers panel.
    const other = await open(file);
    check((await hasStatus(other, 'editor', 'Connected')) === 'Connected', 'a second page is Connected');
    // The Box was at x 10 and is at x 45 now: the first page clicked it at 135, so the second clicks 35 further right.
    const seen = await selectAt(other, 170, 130);
    check(seen !== undefined && seen.rect[2] === 50 && (await until(other, async () => (await fieldText(other, 'X')) === '45', 10_000)), 'the second page selects the Box where the first page left it: its Properties panel says X 45', `${JSON.stringify(seen?.rect)}, ${await fieldText(other, 'X')}`);
    await asServer(`/v1/files/${file}/tools/apply_commands`, { method: 'POST', body: JSON.stringify({ ops: [{ key: 'agent-1', command: { type: 'addNode', node: { id: 'n9', type: 'rect', name: 'Agent box', parentId: 'root', x: 20, y: 400, w: 60, h: 40, fill: '#22aa66' } } }] }) });
    check(await until(other, async () => (await rowNames(other)).includes('Agent box'), 10_000), 'a node an agent adds over REST shows in the second page\'s Layers panel with no reload', (await rowNames(other)).join(', '));

    // The feedback layer: the socket is killed and the server refuses the next ones.
    const attempts = page.socketUrls.length;
    page.outage = true;
    page.sockets.at(-1).close();
    const up = await until(page, async () => (await has(page, 'banner-connection')) && (await has(page, 'banner-retry')), 15_000);
    const words = async () => {
        const t = await readTree(page);
        const i = t.elements.findIndex((e) => e.key === 'banner-connection');
        return t.elements.find((e) => e.parent === i && e.role === 'text')?.text ?? '';
    };
    check(up && /^(Offline|Reconnecting)/.test(await words()), 'the banner is up with Retry now, in words that say offline or reconnecting', `${await words()}`);
    const mirror = await page.locator('[data-rune-a11y]').first().ariaSnapshot();
    check(mirror.includes(await words()) && /status:\n\s+- paragraph/.test(mirror), 'and its words are in a status of the accessibility mirror (a polite live region)', (await words()));
    await asServer(`/v1/files/${file}/tools/apply_commands`, { method: 'POST', body: JSON.stringify({ ops: [{ key: 'agent-2', command: { type: 'addNode', node: { id: 'n10', type: 'rect', name: 'While offline', parentId: 'root', x: 20, y: 450, w: 60, h: 40, fill: '#aa2266' } } }] }) });
    await page.waitForTimeout(1_500);
    check(!(await rowNames(page)).includes('While offline'), 'a change made while the page is offline is not shown yet');
    // Retry now is checked against the app's own backoff: after the kill the attempts come at about 1.8, 4.4, 7.1 and 13.5 s (measured
    // on this machine), so once the third has gone out the next is six seconds away. A click right after it must make an attempt within
    // a second; with no click (the mutant) there is none in that second, and the check fails.
    check(await until(page, async () => page.socketUrls.length >= attempts + 3, 25_000), 'the app tries again on its own, at its backoff (three refused attempts)', `${page.socketUrls.length - attempts} attempt(s)`);
    const asked = page.socketUrls.length;
    const clickedAt = Date.now();
    if (MUTANT !== 'no-retry-click') await click(page, 'banner-retry');
    const quick = await until(page, async () => page.socketUrls.length > asked, 1_000);
    check(quick && page.socketAt[asked] - clickedAt < 1_000, 'Retry now pressed just after an attempt makes a new one within a second, where the next of the app\'s own is seconds away', `${page.socketUrls.length - asked} new attempt(s), the first ${page.socketAt[asked] ? `${page.socketAt[asked] - clickedAt} ms after the click` : 'never came'}`);
    await page.waitForTimeout(500);
    check((await statusOf(page, 'editor')).startsWith('Offline') || (await statusOf(page, 'editor')).startsWith('Reconnecting'), 'and with the server still refusing the page stays offline', await statusOf(page, 'editor'));
    // The server is back just after a refused attempt, and Retry now is pressed: it connects within two seconds. The app's own next
    // attempt is further off (the backoff after the third is about six seconds), so with no click (the mutant) it does not.
    const refusedAt = page.socketUrls.length;
    page.outage = false;
    const connectedFrom = Date.now();
    if (MUTANT !== 'no-retry-click') {
        await click(page, 'banner-retry');
    }
    const connected = await hasStatus(page, 'editor', 'Connected', 2_000);
    check(connected === 'Connected', 'with the server back, Retry now makes it Connected within two seconds of the press, ahead of the app\'s own next attempt', `${await statusOf(page, 'editor')} after ${Date.now() - connectedFrom} ms, ${page.socketUrls.length - refusedAt} attempt(s) since the server came back`);
    check(await until(page, async () => !(await has(page, 'banner-connection')) && (await rowNames(page)).includes('While offline'), 15_000), 'the banner goes and the node added meanwhile is in the Layers panel', (await rowNames(page)).join(', '));
    check(own(page).length === 0 && own(other).length === 0, 'no console error or page error but the refused socket', [...own(page), ...own(other)].join(' | '));

    // A file the server does not know: the empty state, and Add a frame.
    const fresh = `live_editor_new_${stamp}`;
    const empty = await open(fresh);
    check((await hasStatus(empty, 'editor', 'Connected')) === 'Connected', 'a file the server does not know opens Connected');
    check(await until(empty, () => has(empty, 'empty-state'), 10_000), 'with the empty state: No frames yet and the button Add a frame');
    const before = (await currentOf(fresh)).seq ?? 0;
    await click(empty, 'add-frame');
    await until(empty, async () => ((await currentOf(fresh)).nodes ?? []).length === 1, 10_000);
    const made = await currentOf(fresh);
    check(made.nodes?.length === 1 && made.nodes[0].type === 'frame' && made.seq === before + 1 && empty.keys.length === 1, 'Add a frame is one POST and one op: a frame is in the file', `${made.nodes?.length} node(s), ${made.nodes?.[0]?.type}, seq ${before} to ${made.seq}, ${empty.keys.length} POST(s)`);
    check(await until(empty, async () => !(await has(empty, 'empty-state')) && (await rowNames(empty)).length === 1, 10_000), 'and the empty state goes, and the frame is a row of the Layers panel', (await rowNames(empty)).join(', '));
    check(own(empty).length === 0, 'no console error or page error', own(empty).join(' | '));

    // A load the server answers 500: the error page, and Try again.
    const answer = { status: 500 };
    const failed = await open(file, { loadStatus: answer });
    check(await until(failed, () => has(failed, 'error-page'), 20_000), 'a load the server answers 500 shows the error page');
    const t = await readTree(failed);
    const detail = t.elements.find((e) => e.key === 'detail-text');
    check(!(await has(failed, 'editor')) && /500/.test(detail?.text ?? '') && (await has(failed, 'error-again')), 'in place of the editor, with the status and the button Try again', String(detail?.text));
    // Press Try again just after the page's own retry went out, so that the next one is seconds away.
    const loads = failed.loads;
    await until(failed, async () => failed.loads > loads, 20_000);
    const answered = () => failed.calls.filter((x) => x === `GET /v1/files/${file} 500`).length;
    const before500 = answered();
    const mark = failed.loads;
    if (MUTANT !== 'no-try-click') await click(failed, 'error-again');
    check(await until(failed, async () => failed.loads > mark, 1_500), 'Try again asks the server again at once', `${failed.loads - mark} request(s) in the next 1.5 s`);
    // Its answer is a 500 again: wait for that answer to arrive, and the error page is what is shown (the retry did not open the editor).
    check(await until(failed, async () => answered() > before500 && (await has(failed, 'error-page')) && !(await has(failed, 'editor')), 3_000) && failed.loads > mark, 'and with the server still answering 500, the retry\'s own answer leaves the error page up', `${failed.loads - mark} retry request(s), ${answered()} answer(s) of 500`);
    // The server is back just after a retry of the page's own, so that the next is seconds away; Try again must open the editor.
    const m2 = failed.loads;
    await until(failed, async () => failed.loads > m2, 20_000);
    answer.status = null;
    const tryFrom = Date.now();
    if (MUTANT !== 'no-try-click') await click(failed, 'error-again');
    const opened = await hasStatus(failed, 'editor', 'Connected', 2_000);
    check(opened === 'Connected' && !(await has(failed, 'error-page')), 'with the server back, Try again opens the editor, Connected, within two seconds, ahead of the page\'s own next retry', `${await statusOf(failed, 'editor')} after ${Date.now() - tryFrom} ms`);
    check(await until(failed, async () => (await rowNames(failed)).includes('Box'), 10_000), 'with the Layers panel of the file', (await rowNames(failed)).join(', '));
    check(own(failed).length === 0, 'no console error or page error but the refused load', own(failed).join(' | '));
} finally {
    await Promise.all(browsers.map((b) => b.close()));
    stack?.stop();
}
console.log(c.failed === 0 ? 'smoke-live-editor: ok' : `smoke-live-editor: ${c.failed} check(s) failed`);
process.exit(c.failed === 0 ? 0 : 1);
