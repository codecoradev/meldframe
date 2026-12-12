// The windowed Layers list section of the editor check (E8.3.3): a file of 5,000 nodes, of which the list draws the rows in view and a
// margin, so a row that is not drawn is in no tree. Asserted: the mirror and Chromium's tree hold a window of named rows; two gaps (the
// mirror carries no length or place for a list item, which Rune writes only for control roles, `El::position_in_set`, while its native
// tree does, see `layers-ui-rune/tests/window.rs`; and Tab passes every tenth row); Tab goes down past the rows drawn at the start with
// the list following the focus, Shift+Tab comes back; a box clicked on the canvas has its row brought into the card.
import { gridScene } from './frames-lib.mjs';
import { mirrorItems, unnamed } from './a11y-lib.mjs';

const NODES = 5000;
/** The rows below the page row that Tab walks: more than the list draws at the start (about forty with its margin). */
const STEPS = 60;

export async function windowedSection({ open, check, gap }) {
    console.log(`state: a file of ${NODES} nodes (the Layers list draws the rows in view)`);
    const nodes = gridScene(NODES, 708, 800);
    const body = JSON.stringify({ nodes });
    const e = await open('', (page) => page.route('**/scene.json', (r) => r.fulfill({ body, contentType: 'application/json' })));
    const { page, t } = e;
    const rows = async () => mirrorItems(await t.mirror()).filter((i) => i.role === 'listitem').length;
    const start = await rows();
    const elements = (await t.tree()).elements.length;
    check(start > 10 && start < 150, `the mirror holds a window of the ${NODES} rows, not all of them`, `${start} list items`);
    check(elements < 1000, 'the tree the app publishes is the window\'s: a few hundred elements, not five for every row', `${elements} elements`);
    const ax = await t.ax();
    check(unnamed(ax).length === 0, 'every control in the window has a name in Chromium\'s tree', JSON.stringify(unnamed(ax)));
    check(ax.filter((n) => n.role === 'listitem').length < 150 && ax.some((n) => n.role === 'list' && n.name === 'Layers'), 'Chromium\'s tree has the list Layers and a window of its items');
    const counts = await page.evaluate(() => document.querySelectorAll('[data-rune-a11y] #layer-list [aria-setsize], [data-rune-a11y] #layer-list [aria-posinset], [data-rune-a11y] #layer-list[aria-setsize]').length);
    gap(counts === 0, 'the mirror does not say how long the list is or where a row sits (no aria-setsize or aria-posinset on the list or its items)', `${counts} elements have one`);

    // The Tab walk: the File menu and the toggle of the card, the page row (its disclosure and its button), then the rows below it, front one first.
    const head = ['button "File menu"', 'button "Layers panel"', 'button "Collapse Page"', 'button "Page"'];
    const stops = [];
    for (let i = 0; i < STEPS + head.length; i += 1) {
        const before = await t.stopId();
        await page.keyboard.press('Tab');
        await t.until(async () => (await t.stopId()) !== before, 8000);
        stops.push(await t.stop());
    }
    // A keyboard defect, asserted as a gap: Tab passes every tenth row by (R4990, R4980, ...). The mirror keeps those rows elsewhere in its
    // DOM (measured on the build from before the windowing: R4990 was its 4,501st list item; cause not looked into, not re-run here).
    const rowsSeen = stops.slice(head.length).map((s) => Number((/^button "R(\d+)"$/.exec(s) ?? [])[1]));
    let ordered = JSON.stringify(stops.slice(0, head.length)) === JSON.stringify(head) && rowsSeen[0] === NODES - 2;
    const skipped = [];
    for (let i = 1; i < rowsSeen.length && ordered; i += 1) {
        const d = rowsSeen[i - 1] - rowsSeen[i];
        ordered = d === 1 || (d === 2 && (rowsSeen[i - 1] - 1) % 10 === 0);
        if (d === 2) skipped.push(rowsSeen[i - 1] - 1);
    }
    const lastRow = rowsSeen[rowsSeen.length - 1];
    check(ordered && Number.isInteger(lastRow) && lastRow < NODES - 1 - start, `Tab goes down ${STEPS} stops, past the ${start} rows that were drawn at the start, in the order of the list (but for the gap below)`, stops.join(' > '));
    gap(skipped.length >= 4 && skipped.every((r) => r % 10 === 0), 'Tab passes every tenth row of the list by (R4990, R4980, ...), which no row has to do with the window', `skipped: R${skipped.join(', R')}`);
    // The toolkit moves the list to the focused row in the frame after the one that moved the focus: the published tree catches up then.
    const inCard = async () => {
        const tree = await t.tree();
        const card = tree.elements.find((x) => x.key === 'layers-body')?.rect;
        const last = tree.elements.find((x) => x.key === `pick-r${lastRow}`)?.rect;
        return card && last && last[1] >= card[1] && last[1] + last[3] <= card[1] + card[3] + 0.5 ? { card, last } : null;
    };
    check(await t.until(async () => (await inCard()) !== null, 5000), 'the row that has the focus is drawn and inside the card (the list followed the focus)', `R${lastRow}`);
    const tree = await t.tree();
    const before = await t.stopId();
    await page.keyboard.press('Shift+Tab');
    await t.until(async () => (await t.stopId()) !== before, 8000);
    check((await t.stop()) === stops[stops.length - 2], 'Shift+Tab goes back one row', await t.stop());

    // A box clicked on the canvas: its row is near the end of the list, far from where the walk left it.
    const box = nodes[11];
    const canvas = tree.elements.find((x) => x.key === 'canvas').rect;
    await page.mouse.click(canvas[0] + box.x + box.w / 2, canvas[1] + box.y + box.h / 2);
    check(await t.until(async () => (await t.has('selection')) && (await t.has(`pick-${box.id}`)), 10000), `a box clicked on the canvas has its row drawn in the list (${box.name}, row ${NODES - 1 - 11} of ${NODES})`);
    const after = await t.tree();
    const row = after.elements.find((x) => x.key === `pick-${box.id}`)?.rect;
    const body2 = after.elements.find((x) => x.key === 'layers-body')?.rect;
    check(row && body2 && row[1] >= body2[1] && row[1] + row[3] <= body2[1] + body2[3] + 0.5, 'and the row is inside the card', JSON.stringify({ row, body2 }));
    check(e.problems.length === 0, 'no console error, page error or failed request', e.problems.join(' | '));
}
