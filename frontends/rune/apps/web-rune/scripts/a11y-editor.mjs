// The accessibility check of the editor root of the Rune web app (E8.4.5, second slice): serves the build, opens the page as it opens
// by default (the editor of E8.3.3), and asks what a screen reader and the keyboard meet there. `a11y.mjs` does the same for the bar
// of Move and Undo (`?root=bar`) and stays as it is.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/a11y-editor.mjs [--dir DIR]
//
// Playwright comes from NODE_PATH, as for the other scripts. Chromium only: Chromium's tree is read over the DevTools protocol, so
// a WebKit or Safari run, and VoiceOver, are the manual script (docs/rune-web-a11y-ime-manual.md). What it asserts, in order:
//   the tree           the accessibility mirror Rune keeps beside the canvas (`[data-rune-a11y]`) as Playwright's ARIA tree, compared whole,
//                      and Chromium's own tree: the landmarks (the two cards, the tool bar, the tabs of the right card), the states
//                      (pressed, selected, disabled), the live regions of the feedback layer, a name on every control, in every state
//                      below;
//   the hidden fields  Rune's one text area and its password input: inert, one pixel, not focused and not in the tree until a field takes
//                      the focus, when the area is lent to it under the field's name;
//   the Tab walk       the real stops in order, with nothing selected and with a node selected, each named, each with a ring in the pixels,
//                      the walk coming round, Shift+Tab going back;
//   the keys           the keys that exist today: Space presses, the arrows move between tabs, Escape closes the palette, the shortcut sheet
//                      and the Import variables dialog and the focus goes back, Tab stays inside a dialog, Option+1 and Option+2 fold the cards;
//   the states         `a11y-editor-states.mjs`: the empty state and the reconnect banner of a file the server does not know, the error page.
// A known gap is asserted as a gap: the check passes while it holds and fails when it closes, so that it is moved to the asserted
// list (`gap` in the output). What the app does not have yet is printed as `not present` and cannot pass silently: the whole-tree
// comparison fails when one of those appears. Re-run it on every Rune bump (decision 46): a failure after a bump may be an intended
// change, and then the script is updated, not the build. It depends on `canvas[data-rune-canvas]`, `[data-rune-a11y]`,
// `aria-activedescendant`, `globalThis.__meldframeTree` and the text of Playwright's `ariaSnapshot()`, which is not pinned.
// Not run here, never claimed: WebKit, Safari, Firefox, a screen reader, an input method, a real window.
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { counters, liveRegions, mirrorItems, named, pageTools, repeats, unnamed } from './a11y-lib.mjs';
import { walk } from './a11y-editor-walk.mjs';
import { keysSection } from './a11y-editor-keys.mjs';
import { statesSection } from './a11y-editor-states.mjs';
import { windowedSection } from './a11y-editor-windowed.mjs';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const VIEWPORT = { width: 1280, height: 800 };
const STATUS = 'Connecting: this build has no server connection';

// The mirror at the start: nothing selected, nothing to undo, Export variables not drawn as a dialog yet (E8.3.5).
const MIRROR_START = `- document:
  - group "Canvas":
    - status
    - alert
    - status
  - complementary "Left panel":
    - button "File menu"
    - paragraph: Untitled
    - button "Layers panel" [pressed]
    - heading "Layers" [level=2]
    - list "Layers":
      - listitem:
        - button "Collapse Page" [expanded]
        - button "Page"
      - listitem:
        - button "Pill"
      - listitem:
        - button "Collapse Card" [expanded]
        - button "Card"
      - listitem:
        - button "Box"
  - complementary "Right panel":
    - button "Right panel" [pressed]
    - tablist "Panel sections":
      - tab "Design" [selected]
      - 'tab "Activity batches to review: unknown"'
    - group "Variables":
      - button "Variables" [pressed]
      - group "Variables":
        - textbox "Search variables"
        - button "Manage"
        - paragraph: 0 of 0
        - button "Import variables"
        - button "Export variables" [disabled]
        - paragraph: This file has no variables yet. An agent can import variables or add them.
    - group "Properties":
      - heading "Nothing selected" [level=2]
      - paragraph: Select a frame, a shape or text on the canvas to edit it.
  - toolbar "Tools":
    - button "Select" [pressed]
    - button "Frame"
    - button "Rectangle"
    - button "Ellipse"
    - button "Text"
    - button "New frame"
    - button "Undo" [disabled]
    - button "Redo" [disabled]
  - button "Shortcuts"
  - button "Light theme"
  - status:
    - paragraph: "${STATUS}"
  - button "Zoom 100%"`;
// The Tab stops with nothing selected, in order. Undo, Redo and Export variables are disabled and are no stop; the Activity tab is
// not one either (the tabs are a roving group: the arrows move between them).
const STOPS_NONE = [
    'button "File menu"', 'button "Layers panel"', 'button "Collapse Page"', 'button "Page"', 'button "Pill"', 'button "Collapse Card"', 'button "Card"', 'button "Box"',
    'button "Right panel"', 'tab "Design"', 'button "Variables"', 'field "Search variables"', 'button "Manage"', 'button "Import variables"',
    'button "Select"', 'button "Frame"', 'button "Rectangle"', 'button "Ellipse"', 'button "Text"', 'button "New frame"',
    'button "Shortcuts"', 'button "Light theme"', 'button "Zoom 100%"',
];
// The stops whose tooltip opens above them and dims the ring's colour: the tools, the New frame menu and the corner buttons.
const TOOLTIP_ABOVE = new Set(['button "Select"', 'button "Frame"', 'button "Rectangle"', 'button "Ellipse"', 'button "Text"', 'button "New frame"', 'button "Shortcuts"', 'button "Light theme"']);
// What a selected node adds between Import variables and the tool bar: the Properties panel's fields, radio groups and buttons.
const STOPS_PROPERTIES = [
    'field "Name"', 'field "X"', 'field "Y"', 'field "Width"', 'field "Height"', 'radio "Fixed"', 'radio "Fixed"', 'field "Opacity"',
    'button "Bind Opacity to a variable"', 'field "Corner radius"', 'button "Bind Radius to a variable"', 'radio "Solid"', 'field "Fill"',
    'button "Bind Fill to a variable"', 'field "Border width"', 'field "Border colour"', 'button "Add shadow"',
];

// Sensitivity (a11y-editor-sensitivity.mjs runs these): a mutant changes what the script EXPECTS, not the page, so a run with one must
// fail on exactly the checks that read that expectation. `stop` adds a control that is not there to the Tab stops, `mirror` adds one to the
// accessibility mirror. With neither the expectations are the ones above.
const MUTANT = process.env.MELDFRAME_A11Y_MUTANT ?? '';
if (MUTANT !== '' && !['stop', 'mirror'].includes(MUTANT)) throw new Error(`MELDFRAME_A11Y_MUTANT is stop or mirror, not ${MUTANT}`);
if (MUTANT === 'stop') STOPS_NONE.splice(3, 0, 'button "Not a control"');
const MIRROR = MUTANT === 'mirror' ? MIRROR_START.replace('    - status\n    - alert', '    - status\n    - button "Not a control"\n    - alert') : MIRROR_START;
if (MUTANT !== '') console.log(`MUTANT ${MUTANT}: the expectations were changed on purpose, this run must fail`);

const c = counters();
const { check, gap } = c;
const CHANGED = 'the accessibility mirror changed, lost an item or gained one: if it is intended, assert the new tree by name here and remove what it replaces from the not-present list; if Playwright changed its text format, update the expected text';

const server = await serve(dir);
const base = `http://127.0.0.1:${server.address().port}/`;
const browser = await chromium.launch();
// A watchdog for the whole run: a build with no app, or a hung page, ends as one FAIL line and not as a stack of a Playwright timeout.
const WATCHDOG_MS = Number(arg('--timeout-ms', 600000));
const watchdog = setTimeout(() => {
    console.log(`FAIL the run did not finish in ${WATCHDOG_MS} ms (is the build in ${dir} complete? bash apps/web-rune/build.sh)`);
    console.log('a11y-editor: stopped by the watchdog');
    process.exit(1);
}, WATCHDOG_MS);

/** Open the page at `query`: the context, the page, its tools and the problems it logged. `setup` runs before the first load. */
async function open(query, setup) {
    const page = await (await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1 })).newPage();
    const problems = [];
    page.on('console', (m) => m.type() === 'error' && problems.push(`console error: ${m.text()} (${m.location().url})`));
    page.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => problems.push(`request failed: ${r.url()}`));
    page.on('response', (r) => r.status() >= 400 && problems.push(`HTTP ${r.status()}: ${r.url()}`));
    if (setup) await setup(page);
    await page.goto(`${base}${query}`);
    const drew = await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: Number(arg('--first-frame-ms', 60000)) }).then(() => true, () => false);
    if (!drew) {
        check(false, 'the app drew a first frame (globalThis.__meldframeTree is set)', `nothing in ${dir}/ answered as the app${problems.length ? `: ${problems.slice(0, 3).join(' | ')}` : ''}`);
        throw new Error('no app');
    }
    await page.waitForTimeout(800);
    return { page, t: await pageTools(page, browser), problems };
}

/** Every control in Chromium's tree has a name, and the roles of the landmarks are as asked: the invariant each state is held to. */
async function named_all(t, state) {
    const bad = unnamed(await t.ax());
    check(bad.length === 0, `${state}: every button, tab, radio, text box and option has a name in Chromium's tree`, JSON.stringify(bad));
}

try {
    console.log('page: the default root, the editor');
    const ctx = await open('');
    const { page, t } = ctx;

    // The tree of the page, at the start.
    const m0 = (await t.mirror()).trim();
    check(m0 === MIRROR, 'the accessibility mirror is the two cards, the tool bar, the corner buttons, the status and the Canvas group, whole', m0 === MIRROR ? '' : `${CHANGED}\n${m0}`);
    const ax0 = await t.ax();
    check(ax0[0]?.role === 'RootWebArea' && ax0[0].name.startsWith('Meldframe'), 'the page is named Meldframe', JSON.stringify(ax0[0]));
    for (const [role, name] of [['complementary', 'Left panel'], ['complementary', 'Right panel'], ['toolbar', 'Tools'], ['tablist', 'Panel sections'], ['list', 'Layers'], ['group', 'Canvas'], ['group', 'Variables'], ['group', 'Properties']])
        check(named(ax0, role, name) !== undefined, `Chromium's tree has the ${role} ${name}`);
    check(ax0.filter((n) => n.role === 'heading' && n.props.level === 2 && n.name === 'Layers').length === 1, 'the Layers panel has its heading, level 2');
    check(ax0.some((n) => n.role === 'StaticText' && n.name === STATUS), 'the status words are text in the tree', STATUS);
    const pressed = Object.fromEntries(ax0.filter((n) => n.role === 'button' && Object.hasOwn(n.props, 'pressed')).map((n) => [n.name, n.props.pressed]));
    check(pressed.Select === 'true' && pressed.Frame === 'false' && pressed['Layers panel'] === 'true' && pressed['Right panel'] === 'true', 'the tool and the card toggles say whether they are pressed', JSON.stringify(pressed));
    check(named(ax0, 'button', 'Undo')?.props.disabled === true && named(ax0, 'button', 'Redo')?.props.disabled === true && named(ax0, 'button', 'Export variables')?.props.disabled === true, 'Undo, Redo and Export variables are disabled while the app layer would refuse them');
    check(named(ax0, 'tab', 'Design')?.props.selected === true && named(ax0, 'tab', 'Activity batches to review: unknown')?.props.selected === false, 'the Design tab is selected; the Activity tab says its count is not known', JSON.stringify(ax0.filter((n) => n.role === 'tab')));
    check(named(ax0, 'textbox', 'Search variables') !== undefined, 'the one text field is a text box named Search variables');
    await named_all(t, 'the start');
    // The feedback layer: three polite regions (the connection words, the toast, the banners) and one assertive (the alerts).
    const live = liveRegions(ax0).map((r) => `${r.role}:${r.live}`).sort();
    check(JSON.stringify(live) === JSON.stringify(['alert:assertive', 'status:polite', 'status:polite', 'status:polite']), 'the status words, the toast and the banners are polite live regions and the alerts an assertive one', live.join(' '));

    // The hidden fields: Rune's one text area and its password input.
    const field = await page.evaluate(() => {
        const a = document.querySelector('textarea');
        const p = document.querySelector('input[type=password]');
        const r = a?.getBoundingClientRect();
        return {
            textareas: document.querySelectorAll('textarea').length, label: a?.getAttribute('aria-label'), password: p?.getAttribute('aria-label'),
            inert: a?.inert === true && p?.inert === true, tabindex: a?.getAttribute('tabindex'), size: r ? [r.width, r.height] : null,
            opacity: a ? getComputedStyle(a).opacity : null, focused: document.activeElement === a || document.activeElement === p,
        };
    });
    check(field.textareas === 1 && field.label === 'Text input' && field.password === 'Password input' && field.inert && field.tabindex === '-1' && field.opacity === '0' && JSON.stringify(field.size) === '[1,1]', 'the hidden text area and password input: one of each, inert, one pixel, transparent, no Tab stop', JSON.stringify(field));
    check(!field.focused, 'neither hidden field has the focus at the start');
    check(!ax0.some((n) => /^(Text input|Password input)$/.test(n.name)), 'neither is in the accessibility tree while no field has the focus');
    check((await t.stopId()) === null, 'no control has the focus before a key or a click');

    // The Tab walk with nothing selected.
    const w0 = await walk(ctx, { dimmed: TOOLTIP_ABOVE });
    const names0 = w0.stops.map((s) => s.stop);
    check(w0.cycle, 'Tab comes round to the first stop', names0.join(' > '));
    check(JSON.stringify(names0) === JSON.stringify(STOPS_NONE), 'the Tab stops with nothing selected are, in order, the Layers card, the right card, Variables, the tool bar and the corner controls', names0.join(' > '));
    check(repeats(names0).length === 0, 'no two stops have the same name');
    // The tool bar and the corner buttons have a tooltip that a keyboard focus opens at once, above the control. It touches the ring and its
    // shadow dims the ring's colour on those stops (about 50 off the token on a channel where the others are within 40), so they are
    // looked at with a wider tolerance (TOOLTIP_ABOVE); the ring is whole on every one.
    const notFull = w0.stops.filter((s) => s.ring !== 'full').map((s) => `${s.stop} (${s.ring})`);
    check(notFull.length === 0, `the focus ring is drawn whole around each of the ${w0.stops.length} stops (the colour of those with a tooltip above is judged within a wider tolerance)`, notFull.join(', '));
    check(w0.stops.filter((s) => s.field).map((s) => s.stop).join() === 'field "Search variables"', 'the browser focus is on the text area only while the Variables search is the stop; on every other stop it is on the canvas');
    await page.keyboard.press('Shift+Tab');
    check(await t.until(async () => (await t.stop()) === 'button "Zoom 100%"'), 'Shift+Tab from the first stop goes to the last (Undo and Redo are skipped while disabled)', String(await t.stop()));

    await keysSection(ctx, c);

    // A node selected: the Properties panel is there, and the walk goes through it.
    console.log('state: a node selected');
    const canvas = (await t.tree()).elements.find((e) => e.key === 'canvas').rect;
    await page.mouse.click(canvas[0] + 135, canvas[1] + 130);
    check(await t.until(async () => (await t.has('selection'))), 'a click on a box selects it (the overlay is in the tree)');
    await page.waitForTimeout(1500);
    const m1 = mirrorItems(await t.mirror());
    const textboxes = m1.filter((i) => i.role === 'textbox').map((i) => i.name);
    check(JSON.stringify(textboxes) === JSON.stringify(['Search variables', 'Name', 'X', 'Y', 'Width', 'Height', 'Opacity', 'Corner radius', 'Fill', 'Border width', 'Border colour']), 'the Properties panel has its text boxes by name', textboxes.join(', '));
    check(m1.filter((i) => i.role === 'radiogroup').map((i) => i.name).join() === 'Width sizing,Height sizing,Fill type' && m1.filter((i) => i.role === 'radio' && i.flags.includes('checked')).length === 3, 'and its radio groups, each with one checked radio');
    await named_all(t, 'a node selected');
    // The gap is about the row of the node that is selected: first be sure the selected node is the Box (the Name field says so).
    const nameField = (await t.tree()).elements.find((e) => e.role === 'textbox' && e.label === 'Name');
    check(nameField?.text === 'Box', 'the node the click selected is the Box: the Name field of the Properties panel says Box', String(nameField?.text));
    const selectedLayer = m1.find((i) => i.role === 'button' && i.name === 'Box');
    gap(nameField?.text === 'Box' && selectedLayer !== undefined && selectedLayer.flags.length === 0, 'the row of the selected node in the Layers panel is not marked: its button has no selected, pressed or current state in the mirror', JSON.stringify(selectedLayer));
    await page.mouse.click(canvas[0] + 300, canvas[1] + 500);
    await t.until(async () => !(await t.has('selection')));
    await page.mouse.click(canvas[0] + 135, canvas[1] + 130);
    check(await t.until(async () => (await t.has('selection'))), 'a second click on the box selects it again (the overlay is back) before the walk');
    await page.waitForTimeout(800);
    const w1 = await walk(ctx, { dimmed: TOOLTIP_ABOVE });
    const names1 = w1.stops.map((s) => s.stop);
    const expected1 = [...STOPS_NONE.slice(0, 14), ...STOPS_PROPERTIES, ...STOPS_NONE.slice(14)];
    check(w1.cycle && JSON.stringify(names1) === JSON.stringify(expected1), 'with a node selected the walk goes through the Properties panel, between Import variables and the tool bar', names1.join(' > '));
    const none1 = w1.stops.filter((s) => s.ring === 'none' || s.ring === null).map((s) => `${s.stop} (${s.ring})`);
    check(none1.length === 0, `the focus ring is drawn around each of the ${w1.stops.length} stops`, none1.join(', '));
    // The right card scrolls to the stop it moves to and puts the control flush with its lower edge, which cuts the ring's lower side.
    const clipped = w1.stops.filter((s) => s.ring === 'bottom-clipped').map((s) => s.stop);
    gap(clipped.length > 0 && w1.stops.filter((s) => s.ring === 'full').length > 0, `the card cuts off the lower side of the focus ring on the ${clipped.length} stops it scrolls to the bottom (${clipped.slice(0, 3).join(', ')} and on); the other sides are drawn`, 'every ring is whole now (or none is): assert whole rings for the Properties panel and drop this entry');
    check(repeats(names1).join() === 'radio "Fixed"', 'the only two stops that share a name are the Fixed radios of the width and the height (told apart by their group)', repeats(names1).join());
    check(ctx.problems.length === 0, 'no console error, page error or failed request', ctx.problems.join(' | '));

    await statesSection({ open, check, gap });
    await windowedSection({ open, check, gap });

    console.log('not present:');
    for (const what of [
        'a selected state on the rows of the Layers panel (asserted above as a gap)',
        'the Export variables dialog and the Export section of a frame: the button is drawn disabled and a frame is not in the scene of this build (E8.3.5, E8.3.7)',
        'a text field that a browser or a password manager could fill in: the text area is lent to one field at a time and is not a form control of the page',
        'a heading for the page itself: the first heading is the Layers panel (level 2); only the error page has a level 1',
        'the rows of the Layers panel as a tree (role tree and treeitem): they are a list of buttons',
    ])
        console.log(`  not yet: ${what}`);
    console.log(`chromium ${browser.version()}; webkit: not run; firefox: not run; screen reader: not run; input method: not run`);
} catch (e) {
    if (e.message !== 'no app') check(false, 'the run stopped on an error', String(e.stack ?? e.message).split('\n').slice(0, 3).join(' / '));
} finally {
    clearTimeout(watchdog);
    await browser.close();
    server.close();
}
console.log(c.failed === 0 ? 'a11y-editor: ok' : `a11y-editor: ${c.failed} check(s) failed`);
process.exit(c.failed === 0 ? 0 : 1);
