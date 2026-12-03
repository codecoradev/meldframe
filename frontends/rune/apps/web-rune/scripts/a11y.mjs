// The accessibility check of the Rune web app (E8.4.5, first slice): serves the build, opens it in Chromium, and asks what a
// screen reader and the keyboard meet. It asserts what the app publishes today and prints what it does not have yet. It opens the
// bar of Move and Undo (`?root=bar`), not the editor root; the editor's own tree, tab order and names are not asserted here, and
// `smoke.mjs` reads only its element tree and its accessibility mirror.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/a11y.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH, as for smoke.mjs. Chromium only: the Chromium accessibility tree is read through the
// DevTools protocol (`Accessibility.getFullAXTree`; Playwright 1.63 has no `page.accessibility` any more), so the checks that read it
// do not run in another engine, and a WebKit or Safari run, and VoiceOver, are the manual script (docs/rune-web-a11y-ime-manual.md).
// What it asserts, in order:
//   the tree of the page  the accessibility mirror Rune keeps beside the canvas (`[data-rune-a11y]`) as Playwright's ARIA tree, compared
//                         whole (a new, changed or missing item fails the check and says what to do), and as Chromium's own tree: the buttons Move and Undo by role
//                         and name and as disabled when the app layer would refuse them, the status words, the group named Canvas;
//   the hidden fields     Rune puts a hidden text area and a password input in the page at mount, whether or not a field exists. They are
//                         inert, one pixel, not focused, and not in the accessibility tree: nothing can be typed in this build;
//   the keyboard          with nothing selected Tab leaves `aria-activedescendant` of the canvas empty (both buttons are disabled and are no
//                         Tab stop); with a node selected Tab reaches Move, the focus Rune keeps is named in that attribute, the ring is
//                         drawn around the button (pixels of the page), Space presses it and the node moves 10 units, Tab reaches Undo,
//                         Space presses it and the node is back.
// A known gap is asserted as a gap: the check passes while it holds and fails when it is closed, so that it is moved to the asserted
// list. Today: Enter does not press a focused button (Space does). Rune gives Return to the window's default button and presses a focused
// button with Space only. Read in the source of the pinned revision (`runtime/input/focus.rs`), not tried in the shell, there are two ways
// to change that: `El::press_on_return()` on one element, or `Cx::web_focus()` for the whole view, which also changes the Tab stops and
// what a click focuses (a page's rules). The shell calls neither.
// Re-run it on every Rune bump (decision 46): a failure after a bump may be an intended change, and then the script is updated, not the
// build. It depends on `canvas[data-rune-canvas]`, `[data-rune-a11y]`, `aria-activedescendant`, the hidden `Text input` textarea,
// `globalThis.__meldframeTree` (the hook of the app's `on_frame_drawn`) and the text of Playwright's `ariaSnapshot()`, which is not
// pinned (Playwright comes from the machine): a Playwright upgrade can change the expected mirror text without any change of the app.
// What is not asserted, because the app has none of it, is printed as `not present` and cannot pass silently: if one of those appears in
// the tree the whole-tree comparison fails.
// Not run here, never claimed: WebKit, Safari, Firefox, a screen reader, an input method.
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const VIEWPORT = { width: 1280, height: 800 };
const STATUS = 'Connecting: this build has no server connection';
// The accessibility mirror as Playwright prints it at the start: nothing selected (Move is dimmed) and nothing to undo.
const MIRROR_START = `- document:
  - button "Move" [disabled]
  - button "Undo" [disabled]
  - paragraph: "${STATUS}"
  - group "Canvas"`;

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};
const gap = (holds, what, detail = '') => {
    console.log(`${holds ? 'gap ' : 'FAIL'} ${what}${holds ? '' : `: the gap is closed, assert it and drop this entry. ${detail}`}`);
    if (!holds) failed += 1;
};
const CHANGED = 'the accessibility mirror changed, lost an item or gained one: if it is intended, assert the new tree by name here and remove what it replaces from the not-present list; if Playwright changed its text format, update the expected text';

const server = await serve(dir);
// The bar of Move and Undo (`?root=bar`): the accessibility of the editor root is not asserted here yet.
const url = `http://127.0.0.1:${server.address().port}/?root=bar`;
const browser = await chromium.launch();
// A watchdog for the whole run: a build with no app, or a hung page, ends as one FAIL line and not as a stack of a Playwright timeout.
const WATCHDOG_MS = Number(arg('--timeout-ms', 180000));
const watchdog = setTimeout(() => {
    console.log(`FAIL the run did not finish in ${WATCHDOG_MS} ms (is the build in ${dir} complete? bash apps/web-rune/build.sh)`);
    console.log('a11y: stopped by the watchdog');
    process.exit(1);
}, WATCHDOG_MS);
try {
    const page = await (await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1 })).newPage();
    const problems = [];
    page.on('console', (m) => m.type() === 'error' && problems.push(`console error: ${m.text()}`));
    page.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => problems.push(`request failed: ${r.url()}`));
    page.on('response', (r) => r.status() >= 400 && problems.push(`HTTP ${r.status()}: ${r.url()}`));
    await page.goto(url);
    const drew = await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: Number(arg('--first-frame-ms', 60000)) }).then(() => true, () => false);
    if (!drew) {
        check(false, 'the app drew a first frame (globalThis.__meldframeTree is set)', `nothing in ${dir}/ answered as the app${problems.length ? `: ${problems.slice(0, 3).join(' | ')}` : ''}`);
        throw new Error('no app');
    }
    await page.waitForTimeout(500);

    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    // Poll until `fn` answers true (the app draws a frame after the input, so the answer is not there at once); false on a timeout.
    const until = async (fn, ms = 10000) => {
        const end = Date.now() + ms;
        while (Date.now() < end) {
            if (await fn()) return true;
            await page.waitForTimeout(50);
        }
        return false;
    };
    const selectionX = async () => (await tree()).elements.find((e) => e.key === 'selection')?.rect[0];
    const mirror = () => page.locator('[data-rune-a11y]').first().ariaSnapshot();
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Accessibility.enable');
    // The nodes Chromium keeps in its tree (the ignored ones left out), as role, name and the properties it sets.
    const ax = async () => {
        const { nodes } = await cdp.send('Accessibility.getFullAXTree');
        return nodes
            .filter((n) => !n.ignored)
            .map((n) => ({ role: n.role?.value, name: n.name?.value ?? '', props: Object.fromEntries((n.properties ?? []).map((p) => [p.name, p.value?.value])) }));
    };
    const named = (nodes, role, name) => nodes.find((n) => n.role === role && n.name === name);
    // The element Rune names as the focus, in `aria-activedescendant` of the canvas: role and label, or null.
    const focus = () =>
        page.evaluate(() => {
            const id = document.querySelector('canvas[data-rune-canvas]')?.getAttribute('aria-activedescendant');
            const el = id ? document.getElementById(id) : null;
            return el ? `${el.getAttribute('role')} "${el.getAttribute('aria-label')}"` : null;
        });
    // The pixels of the bar, as a PNG: the ring of a focused control is drawn into them.
    const BAR = { x: 0, y: 0, width: 340, height: 40 };
    const bar = () => page.screenshot({ clip: BAR });
    // The box of the pixels that differ between two PNGs (decoded in a blank page: no image library is a dependency).
    const decoder = await (await browser.newContext()).newPage();
    const diffBox = (a, b) =>
        decoder.evaluate(
            async ([x, y]) => {
                const load = async (s) => {
                    const bm = await createImageBitmap(await (await fetch(`data:image/png;base64,${s}`)).blob());
                    const c = new OffscreenCanvas(bm.width, bm.height);
                    const g = c.getContext('2d');
                    g.drawImage(bm, 0, 0);
                    return g.getImageData(0, 0, bm.width, bm.height);
                };
                const p = await load(x);
                const q = await load(y);
                const box = { n: 0, minX: Infinity, minY: Infinity, maxX: -1, maxY: -1 };
                for (let i = 0; i < p.data.length; i += 4) {
                    if (p.data[i] === q.data[i] && p.data[i + 1] === q.data[i + 1] && p.data[i + 2] === q.data[i + 2]) continue;
                    const px = (i / 4) % p.width;
                    const py = Math.floor(i / 4 / p.width);
                    box.n += 1;
                    box.minX = Math.min(box.minX, px);
                    box.minY = Math.min(box.minY, py);
                    box.maxX = Math.max(box.maxX, px);
                    box.maxY = Math.max(box.maxY, py);
                }
                return box;
            },
            [a.toString('base64'), b.toString('base64')],
        );

    // The tree of the page, at the start.
    const m0 = (await mirror()).trim();
    check(m0 === MIRROR_START, 'the accessibility mirror is exactly the toolbar buttons, the status and the Canvas group', m0 === MIRROR_START ? '' : `${CHANGED}\n${m0}`);
    const t0 = await ax();
    check(t0[0]?.role === 'RootWebArea' && t0[0].name.startsWith('Meldframe'), 'the page is named Meldframe', JSON.stringify(t0[0]));
    for (const name of ['Move', 'Undo']) {
        const b = named(t0, 'button', name);
        check(b !== undefined && b.props.disabled === true, `Chromium's tree has the button ${name}, disabled while the app layer would refuse it`, JSON.stringify(b));
    }
    check(t0.some((n) => n.role === 'StaticText' && n.name === STATUS), 'the status words are text in the tree', STATUS);
    check(named(t0, 'group', 'Canvas') !== undefined, 'the canvas region is a group named Canvas');
    const field = await page.evaluate(() => {
        const t = document.querySelector('textarea[aria-label="Text input"]');
        const p = document.querySelector('input[type=password][aria-label="Password input"]');
        const r = t?.getBoundingClientRect();
        return {
            textarea: t !== null, password: p !== null, inert: t?.inert === true && p?.inert === true, tabindex: t?.getAttribute('tabindex'),
            size: r ? [r.width, r.height] : null, opacity: t ? getComputedStyle(t).opacity : null, focused: document.activeElement === t || document.activeElement === p,
        };
    });
    check(field.textarea && field.password && field.inert && field.tabindex === '-1' && field.opacity === '0' && JSON.stringify(field.size) === '[1,1]', 'the hidden text area and password input exist: inert, one pixel, transparent, no Tab stop', JSON.stringify(field));
    check(!field.focused, 'neither hidden field has the focus');
    check(!t0.some((n) => n.role === 'textbox' || n.role === 'TextField'), 'no text box is in the accessibility tree: nothing can be typed in this build', JSON.stringify(t0.filter((n) => /text/i.test(n.role))));
    check((await focus()) === null, 'no control has the focus before a key or a click');

    // With nothing selected both buttons are disabled: Tab has no stop, so Rune names no focus (a negative answer, after a short wait).
    await page.keyboard.press('Tab');
    await page.waitForTimeout(400);
    check((await focus()) === null, 'with nothing selected Tab reaches no control: both buttons are disabled and are no Tab stop', String(await focus()));

    // Select a box: Move is the one control the app layer takes.
    const canvas = (await tree()).elements.find((e) => e.key === 'canvas').rect;
    await page.mouse.click(canvas[0] + 135, canvas[1] + 130);
    check(await until(async () => (await selectionX()) !== undefined), 'a click on a box selects it (the overlay is in the tree)');
    await until(async () => !(await mirror()).includes('button "Move" [disabled]'));
    const m1 = (await mirror()).trim();
    check(m1 === MIRROR_START.replace('"Move" [disabled]', '"Move"'), 'with a node selected the accessibility mirror has Move enabled and Undo still disabled', m1 === MIRROR_START ? 'Move is still disabled' : m1);
    const x0 = await selectionX();
    const t1 = await ax();
    check(named(t1, 'button', 'Move')?.props.disabled !== true && named(t1, 'button', 'Undo')?.props.disabled === true, "Chromium's tree agrees: Move enabled, Undo disabled");

    // The keyboard.
    await page.waitForTimeout(300);
    const before = await bar();
    await page.keyboard.press('Tab');
    await until(async () => (await focus()) === 'button "Move"');
    check((await focus()) === 'button "Move"', 'with a node selected Tab reaches Move, the only enabled control', String(await focus()));
    check((await page.evaluate(() => document.activeElement?.getAttribute('data-rune-canvas') !== null)), 'the browser focus stays on the canvas; Rune names the control in aria-activedescendant');
    await page.waitForTimeout(300);
    const t2 = await ax();
    const app = t2.find((n) => n.role === 'application');
    check(app?.name === 'Meldframe' && app.props.focused === true, 'the canvas is an application named Meldframe once it has the focus', JSON.stringify(app));
    check(t2.filter((n) => n.role === 'button' && n.name === 'Move').length === 2, "the focused control is also a button named Move under the canvas in Chromium's tree", String(t2.filter((n) => n.role === 'button').map((n) => n.name)));
    const ring = await diffBox(before, await bar());
    // Move is at 12,6 and 72 by 28; Undo starts at 92. A ring is drawn outside the button, and none reaches the next one.
    check(ring.n > 0 && ring.minX < 12 && ring.minY < 6 && ring.maxX >= 84 && ring.maxY >= 34 && ring.maxX < 92, 'the focus ring is drawn around Move in the pixels of the page', JSON.stringify(ring));

    // A negative answer: the node must stay where it is for the whole settle time (600 ms, in steps), not only at one instant.
    const enterMoved = await (async () => {
        await page.keyboard.press('Enter');
        for (let i = 0; i < 6; i += 1) {
            await page.waitForTimeout(100);
            if ((await selectionX()) !== x0) return true;
        }
        return false;
    })();
    gap(!enterMoved, 'Enter does not press the focused Move',
        'Enter pressed it (a Rune change: El::press_on_return on the button, or Cx::web_focus, which also changes the Tab stops and click focus). Then assert Enter and drop this entry; the Space and Undo checks below start from the moved node and will fail too until you do');
    await page.keyboard.press('Space');
    await until(async () => (await selectionX()) === x0 + 10);
    check((await selectionX()) === x0 + 10, 'Space presses the focused Move: the node moves 10 units', `${x0} to ${await selectionX()}`);
    check(await until(async () => !(await mirror()).includes('button "Undo" [disabled]')), 'and Undo is enabled in the accessibility mirror');
    await page.keyboard.press('Tab');
    await until(async () => (await focus()) === 'button "Undo"');
    check((await focus()) === 'button "Undo"', 'Tab reaches Undo', String(await focus()));
    await page.keyboard.press('Space');
    await until(async () => (await selectionX()) === x0);
    check((await selectionX()) === x0, 'Space presses the focused Undo: the node is back', `${x0}, now ${await selectionX()}`);
    check(await until(async () => (await mirror()).includes('button "Undo" [disabled]')), 'and Undo is disabled again in the accessibility mirror');

    console.log('not present: panels, node list');
    for (const what of [
        'panels (Layers, Properties, Variables, Activity, Export): E8.3.3 to E8.3.7',
        'node list (the Layers panel): E8.3.3',
        'a toolbar as such: Move and Undo stand in the document, not in a role toolbar (E8.3.3 tool bar)',
        'a text field (rename, text edit): E8.3.4, E8.3.8; so no input method path to exercise, and the hidden text area is not focused in any step here',
        'dialogs, the command palette and the shortcut sheet: E8.3.1, E8.3.10',
    ])
        console.log(`  not yet: ${what}`);
    const live = await page.evaluate(() => document.querySelectorAll('[data-rune-a11y] :is([aria-live], [role=status], [role=alert], [role=log])').length);
    console.log(`observed, not asserted: the accessibility mirror has ${live} live regions (aria-live, role status, alert or log), so a change of the status words is${live === 0 ? ' not' : ''} announced by that means; the canvas element has no name until it has the focus (at the start its role is ${t0.find((n) => n.role === 'Canvas')?.role} and its name '${t0.find((n) => n.role === 'Canvas')?.name}')`);
    console.log(`chromium ${browser.version()}; webkit: not run; firefox: not run; screen reader: not run; input method: not run`);
    check(problems.length === 0, 'no console error, page error or failed request', problems.join(' | '));
} catch (e) {
    if (e.message !== 'no app') check(false, 'the run stopped on an error', String(e.message).split('\n')[0]);
} finally {
    clearTimeout(watchdog);
    await browser.close();
    server.close();
}
console.log(failed === 0 ? 'a11y: ok' : `a11y: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
