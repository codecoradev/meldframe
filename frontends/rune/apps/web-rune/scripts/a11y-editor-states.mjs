// The states section of the editor check (E8.4.5, a11y-editor.mjs): what a screen reader meets when the page is live and the file is
// not what it expected. There is no Meldframe server here: the page's own requests under /v1 are answered by Playwright's `route`,
// so the checks are of the page's words, roles, live regions and focus, not of a server. The same states against the real server
// (the load, an edit, a second page, a killed socket) are `smoke-live.mjs` and `live-e2e.mjs`.
//   an unknown file     the load answers 404, which the page reads as an empty file: the empty state and its button; the socket is refused, so the
//                       reconnect banner is up, in a polite live region, and the alert region is empty;
//   a failed load       the load answers 500: the error page in place of the editor, its roles, the alert, the one button, and the focus.
import { liveRegions, mirrorItems, named, ringKind, unnamed } from './a11y-lib.mjs';

/**
 * The page is live and the server answers every request under /v1 with `status`; the answers can be changed during the run. The one
 * exception is `GET /v1/session`, the sign-in gate's own question (web/boot.js): a server with no sign-in routes answers 404 to it and the
 * page then opens the file as before, whatever the file itself is answered, so the states below are the file's and not the gate's (a 500
 * there is "the server could not be reached", which is a page of its own, before the app starts).
 */
const serving = (answer) => async (page) => {
    await page.route('**/v1/**', (r) => {
        const status = new URL(r.request().url()).pathname === '/v1/session' ? 404 : answer.status;
        return r.fulfill({ status, body: '{"error":"unavailable"}', contentType: 'application/json' });
    });
};

/**
 * The console errors a refused request and a refused socket cause are the state itself, and only when they are for a URL under /v1
 * (a missing font or scene file is a problem): the console line carries its URL in brackets, a socket's own text carries it too.
 * Any other problem is one.
 */
const STATE = /^console error: Failed to load resource.* \(\S*\/v1\/[^)]*\)$|^console error: WebSocket connection to '\S*\/v1\/\S*' failed|^HTTP (404|500): \S*\/v1\/|^request failed: \S*\/v1\//;
export const unexpected = (problems) => problems.filter((p) => !STATE.test(p));

export async function statesSection({ open, check }) {
    console.log('state: ?live=1, a file the server does not know (the load is answered 404, the socket is refused)');
    const answer = { status: 404 };
    const e = await open('?live=1', serving(answer));
    const { page, t } = e;
    await t.until(async () => (await t.has('empty-state')) && (await t.has('banner-connection')), 20000);
    const tree = await t.tree();
    const empty = tree.elements.find((x) => x.key === 'empty-state');
    check(empty?.role === 'region' && empty.label === 'No frames yet', 'the empty state is a region named No frames yet', JSON.stringify(empty));
    const items = mirrorItems(await t.mirror());
    check(items.some((i) => i.role === 'heading' && i.name === 'No frames yet' && i.flags.includes('level=2')), 'with a heading, level 2');
    check(items.some((i) => i.role === 'button' && i.name === 'Add a frame' && i.flags.includes('disabled')), 'and the button Add a frame, disabled while the connection is not live (the app layer refuses a new frame then)');
    const mirrorText = await t.mirror();
    check(/status:\n\s+- paragraph: (Reconnecting to the server\. Attempt \d+\.|Offline\. Can't reach the server\.)/.test(mirrorText), 'the reconnect banner is a status whose text says it is reconnecting (with the attempt) or offline', mirrorText.split('\n').filter((l) => /Reconnecting|Offline|status|alert/.test(l)).join(' | '));
    const ax = await t.ax();
    const live = liveRegions(ax).map((r) => `${r.role}:${r.live}`).sort().join(' ');
    check(live === 'alert:assertive status:polite status:polite status:polite status:polite' || live === 'alert:assertive status:polite status:polite status:polite', 'the banner, the toast and the connection words are polite live regions and the alert region is assertive', live);
    check(items.filter((i) => i.role === 'alert').length === 1 && !/alert:\n\s+- /.test(mirrorText), 'the alert region is empty: nothing in this state is an alert');
    check(unnamed(ax).length === 0, 'every control has a name in Chromium\'s tree', JSON.stringify(unnamed(ax)));
    check(named(ax, 'button', 'Add a frame')?.props.disabled === true, "Chromium's tree has the button Add a frame, disabled");
    check(!(await t.focus()).name && (await t.focus()).active === 'CANVAS', 'no control has the focus when the empty state appears (the page opens with the focus on the canvas)');
    let stop = null;
    for (let i = 0; i < 30 && stop !== 'button "Retry now"'; i += 1) {
        const before = await t.stopId();
        await page.keyboard.press('Tab');
        await t.until(async () => (await t.stopId()) !== before, 6000);
        stop = await t.stop();
    }
    check(stop === 'button "Retry now"', 'Tab reaches Retry now of the banner once it says offline, and never the disabled Add a frame', String(stop));
    check(unexpected(e.problems).length === 0, 'no console error, page error or failed request but the refusals this state is made of', unexpected(e.problems).join(' | '));

    console.log('state: ?live=1, a load that fails (the load is answered 500): the error page');
    const down = { status: 500 };
    const f = await open('?live=1', serving(down));
    const { page: p, t: u } = f;
    const asked = [];
    p.on('request', (r) => r.url().includes('/v1/files/') && asked.push(Date.now()));
    await u.until(() => u.has('error-page'), 20000);
    await p.waitForTimeout(1000);
    const el = (await u.tree()).elements;
    const by = (k) => el.find((x) => x.key === k);
    check(by('error-page')?.role === 'main' && by('error-alert')?.role === 'alert' && by('error-title')?.role === 'heading' && by('error-again')?.role === 'button', 'the error page is a main, with an alert, a heading and one button');
    check(by('editor') === undefined, 'the editor is not drawn behind it');
    const fm = await u.mirror();
    const expected = `- document:
  - main:
    - alert:
      - heading "The server could not open the file" [level=1]
      - paragraph: Nothing was changed. Try again in a moment.
    - paragraph: The server answered 500.
    - button "Try again"`;
    check(fm.trim() === expected, 'the accessibility mirror is that and nothing else, whole', fm.trim() === expected ? '' : fm);
    const fax = await u.ax();
    check(named(fax, 'main', '') !== undefined && fax.some((n) => n.role === 'heading' && n.props.level === 1) && named(fax, 'button', 'Try again') !== undefined, "Chromium's tree has the main, the heading at level 1 and the button Try again");
    check(liveRegions(fax).some((r) => r.role === 'alert' && r.live === 'assertive'), 'the alert is an assertive live region');
    check(unnamed(fax).length === 0, 'every control has a name in Chromium\'s tree');
    // The page that replaces the editor takes the focus to its title (the shell asks once each time the page shows), so the alert's
    // words are read where the focus is and Try again is one Tab away. The title is not a Tab stop of its own.
    check(await u.until(async () => (await u.stop()) === 'heading "The server could not open the file"'), 'the error page takes the focus to its title', JSON.stringify(await u.focus()));
    await p.keyboard.press('Tab');
    check(await u.until(async () => (await u.stop()) === 'button "Try again"'), 'one Tab from the title reaches Try again, the only stop', String(await u.stop()));
    const again = by('error-again').rect;
    const ringed = await u.until(async () => ringKind(await u.ringSides(await p.screenshot(), again)) === 'full', 8000);
    check(ringed, 'the focus ring is drawn around Try again in the pixels', `${JSON.stringify(again)} sides ${JSON.stringify(await u.ringSides(await p.screenshot(), again))}`);
    await p.keyboard.press('Tab');
    await p.waitForTimeout(600);
    check((await u.stop()) === 'button "Try again"', 'Tab again stays on it');
    // A press: wait for the page's own retry to have just gone out, so the next one is seconds away, then press and look for a request.
    await p.waitForRequest((r) => r.url().includes('/v1/files/'), { timeout: 20000 });
    const mark = Date.now();
    const pressedAt = asked.length;
    await p.keyboard.press('Space');
    await u.until(async () => asked.length > pressedAt, 1500);
    check(asked.length > pressedAt && asked[asked.length - 1] - mark < 1500, 'Space on Try again asks the server again at once', `${asked.length - pressedAt} request(s) in the next 1.5 s`);
    down.status = 404;
    await p.waitForRequest((r) => r.url().includes('/v1/files/'), { timeout: 20000 }).catch(() => {});
    check(await u.until(async () => (await u.has('editor')) && !(await u.has('error-page')), 20000), 'once the server answers, the editor takes the place of the page');
    check(unexpected(f.problems).length === 0, 'no console error, page error or failed request but the refusals this state is made of', unexpected(f.problems).join(' | '));
}
