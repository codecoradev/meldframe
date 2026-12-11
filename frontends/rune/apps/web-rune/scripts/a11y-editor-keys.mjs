// The keys section of the editor check (E8.4.5, a11y-editor.mjs): what the keyboard does today, asserted, and what it does not do,
// asserted as a gap. The page is left as it was found (Select tool, nothing selected, no overlay, both cards open).
import { mirrorItems, unnamed } from './a11y-lib.mjs';

/** Run the keys section against the page of `ctx`; `c` is the counters of a11y-lib. */
export async function keysSection({ page, t }, c) {
    const { check, gap, info } = c;
    const press = (k) => page.keyboard.press(k);
    const items = async () => mirrorItems(await t.mirror());
    const item = async (role, name) => (await items()).find((i) => i.role === role && i.name === name);
    // A button that is not in the mirror is an error, not "not pressed": a toggle that was renamed must not make a check pass by not being there.
    const pressed = async (name) => {
        const b = await item('button', name);
        if (b === undefined) throw new Error(`no button "${name}" in the accessibility mirror`);
        return b.flags.includes('pressed');
    };
    const settle = (ms = 500) => page.waitForTimeout(ms);
    // Tab until `name` is the stop (at most `max` presses); each press waits for the focus to move.
    const goTo = async (name, max = 40) => {
        for (let i = 0; i < max && (await t.stop()) !== name; i += 1) {
            const before = await t.stopId();
            await press('Tab');
            await t.until(async () => (await t.stopId()) !== before, 8000);
        }
        return (await t.stop()) === name;
    };
    const canvasRect = async () => (await t.tree()).elements.find((e) => e.key === 'canvas').rect;
    const none = async (state) => {
        const bad = unnamed(await t.ax());
        check(bad.length === 0, `${state}: every control has a name in Chromium's tree`, JSON.stringify(bad));
    };

    console.log('keys: the cards');
    await press('Alt+1');
    check(await t.until(async () => !(await t.has('layers-body'))), 'Option+1 folds the Layers panel');
    await settle();
    check(!(await pressed('Layers panel')) && (await canvasRect())[0] === 0, 'and its toggle says it is not pressed, and the canvas takes the room', JSON.stringify(await canvasRect()));
    await press('Alt+1');
    check(await t.until(() => t.has('layers-body')), 'a second Option+1 opens it again');
    await press('Alt+2');
    check(await t.until(async () => !(await t.has('design-body'))), 'Option+2 folds the right card');
    await settle();
    check(!(await pressed('Right panel')) && (await canvasRect())[2] === 1008, 'and its toggle says it is not pressed, and the canvas takes the room', JSON.stringify(await canvasRect()));
    await press('Alt+2');
    check(await t.until(() => t.has('design-body')), 'a second Option+2 opens it again');
    await settle(1000);

    console.log('keys: buttons and tabs');
    check(await goTo('button "Frame"'), 'Tab reaches Frame');
    await press('Space');
    check(await t.until(async () => (await pressed('Frame')) && !(await pressed('Select'))), 'Space presses the focused tool: Frame is pressed, Select is not');
    check(await goTo('button "Rectangle"'), 'Tab reaches Rectangle');
    await press('Enter');
    check(await t.until(async () => (await pressed('Rectangle')) && !(await pressed('Frame'))), 'Enter presses the focused tool too: Rectangle is pressed (unlike the bar of a11y.mjs, where Enter presses nothing)');
    await press('Shift+Tab');
    await press('Shift+Tab');
    await t.until(async () => (await t.stop()) === 'button "Select"');
    await press('Space');
    check(await t.until(async () => (await pressed('Select')) && !(await pressed('Rectangle'))), 'Space on Select puts the tool back');

    check(await goTo('tab "Design"'), 'Tab reaches the Design tab, the one tab stop of the group');
    await press('ArrowRight');
    const activity = 'tab "Activity batches to review: unknown"';
    check(await t.until(async () => (await item('tab', 'Activity batches to review: unknown'))?.flags.includes('selected') === true), 'ArrowRight selects the Activity tab, and the focus goes with it', String(await t.stop()));
    check((await t.stop()) === activity, 'the focus is on the Activity tab', String(await t.stop()));
    await settle(1000);
    const act = await items();
    check(act.some((i) => i.role === 'heading' && i.name === 'Recent work') && act.some((i) => i.role === 'heading' && i.name === 'Checkpoints') && act.some((i) => i.role === 'button' && i.name === 'Create checkpoint'), 'the right card shows the Activity panel: Recent work, Checkpoints and Create checkpoint');
    await none('the Activity tab');
    await press('Enter');
    await press('Space');
    await settle();
    check((await item('tab', 'Activity batches to review: unknown'))?.flags.includes('selected') === true && (await t.stop()) === activity, 'Enter and Space on a selected tab leave it as it is');
    await press('ArrowLeft');
    check(await t.until(async () => (await item('tab', 'Design'))?.flags.includes('selected') === true), 'ArrowLeft selects the Design tab again');
    await press('End');
    check(await t.until(async () => (await item('tab', 'Activity batches to review: unknown'))?.flags.includes('selected') === true), 'End selects the last tab');
    await press('Home');
    check(await t.until(async () => (await item('tab', 'Design'))?.flags.includes('selected') === true), 'and Home the first');
    await settle(1000);

    console.log('keys: the palette, the shortcut sheet and a dialog');
    await press('Control+k');
    check(await t.until(() => t.has('palette')), 'Control+K opens the command palette');
    await settle(1000);
    const f = await t.focus();
    check((await item('dialog', 'Command palette')) !== undefined && f.active === 'TEXTAREA' && f.label === 'Search commands' && f.name === 'Select tool', 'it is a dialog named Command palette; the browser focus is its search field and the highlighted entry is named', JSON.stringify(f));
    await press('ArrowDown');
    check(await t.until(async () => (await t.focus()).name === 'Frame tool'), 'ArrowDown moves the highlight to the next entry', JSON.stringify(await t.focus()));
    await press('Tab');
    await settle();
    check((await t.focus()).label === 'Search commands' && (await t.focus()).name === 'Frame tool', 'Tab goes nowhere: the focus stays in the palette', JSON.stringify(await t.focus()));
    await none('the palette');
    await page.keyboard.type('frame t');
    await settle(1000);
    await press('Enter');
    check(await t.until(async () => !(await t.has('palette'))), 'Enter runs the highlighted entry and closes the palette');
    check(await t.until(() => pressed('Frame')), 'and the entry was run: the Frame tool is pressed');
    const placed = await t.stop();
    await press('Control+k');
    await t.until(() => t.has('palette'));
    await settle(800);
    await press('Escape');
    check(await t.until(async () => !(await t.has('palette'))), 'Escape closes the palette');
    check(await t.until(async () => (await t.stop()) === placed && (await t.focus()).active === 'CANVAS'), 'and the focus is where it was before the palette opened', `${placed}, now ${await t.stop()}`);
    await press('Control+k');
    await t.until(() => t.has('palette'));
    await settle(800);
    await press('Enter');
    check(await t.until(async () => (await pressed('Select')) && !(await pressed('Frame'))), 'the first entry, Select tool, puts the tool back');

    // A card keeps the plain keys for what is in it (the web layout's `data-owns-keys`): a question mark typed with the focus on the tab
    // is the card's and opens nothing; from the page, which a click on the empty canvas leaves the focus on, it opens the sheet.
    await press('?');
    await settle(800);
    check(!(await t.has('sheet')), 'a question mark typed on a control of a card opens nothing: the card keeps the plain keys', String(await t.stop()));
    const page0 = await canvasRect();
    await page.mouse.click(page0[0] + 300, page0[1] + 600);
    await t.until(async () => (await t.stopId()) === null);
    await page.mouse.move(0, 0);
    await press('?');
    check(await t.until(() => t.has('sheet')), 'a question mark from the page opens the shortcut sheet');
    await settle(1000);
    check((await item('dialog', 'Keyboard shortcuts')) !== undefined && (await t.stop()) === 'button "Close shortcuts"', 'it is a dialog named Keyboard shortcuts and the focus is on its Close button', String(await t.stop()));
    await none('the shortcut sheet');
    await press('Escape');
    check(await t.until(async () => !(await t.has('sheet'))), 'Escape closes it');
    await press('?');
    await t.until(() => t.has('sheet'));
    await settle(800);
    await press('?');
    check(await t.until(async () => !(await t.has('sheet'))), 'a question mark inside it closes it');

    check(await goTo('button "Import variables"'), 'Tab reaches Import variables');
    await press('Space');
    check(await t.until(() => t.has('import-dialog-dialog')), 'Space opens the Import variables dialog');
    await settle(1200);
    const inside = await items();
    check(inside.some((i) => i.role === 'dialog' && i.name === 'Import variables'), 'it is a dialog named Import variables');
    const allowed = new Set(['field "CSS to import"', 'button "Choose a file…"', 'button "Clear"', 'button "Close"']);
    check(allowed.has(await t.stop()), 'the focus is inside the dialog when it opens', String(await t.stop()));
    const seen = [];
    for (let i = 0; i < 8; i += 1) {
        const before = await t.stopId();
        await press('Tab');
        await t.until(async () => (await t.stopId()) !== before, 4000);
        seen.push(await t.stop());
    }
    check(seen.every((s) => allowed.has(s)) && new Set(seen).size >= 3, 'Tab goes round the stops of the dialog (its field, Choose a file, Clear and Close) and never reaches the page behind it', seen.join(' > '));
    await none('the Import variables dialog');
    info(`observed, not asserted: the dialog has ${inside.filter((i) => i.role === 'button' && i.name === 'Close').length} buttons named Close (the header's and the footer's)`);
    await press('Escape');
    check(await t.until(async () => !(await t.has('import-dialog-dialog'))), 'Escape closes it');
    check(await t.until(async () => (await t.stop()) === 'button "Import variables"'), 'and the focus goes back to the button that opened it', String(await t.stop()));
    // Leave the focus on no control for the next section: a click on the empty canvas.
    const r = await canvasRect();
    await page.mouse.click(r[0] + 300, r[1] + 600);
    await t.until(async () => (await t.stopId()) === null);
    await page.mouse.move(0, 0);
    await settle(800);
}
