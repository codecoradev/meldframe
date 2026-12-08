// The Tab walk of the editor check (E8.4.5, a11y-editor.mjs): press Tab until the focus comes round, name each stop as Rune and
// Chromium report it, and look in the pixels for the ring around it. Nothing here decides: it returns what it saw and the script
// asserts it. The ring is looked for by its colour just outside the control, not by a change from a picture without it: the right
// card scrolls to show the stop it moves to, and a picture taken before that is no longer the page.
import { cycleOf, elementOf, outerOf, ringKind, stableShot } from './a11y-lib.mjs';

const WINDOW_HEIGHT = 800;

/**
 * Walk the Tab stops from where the focus is (it should have none, so that the first press shows) until the first
 * stop comes again, at most `limit` presses. Each stop is `{ stop, ring, rect, field }`: its name, what was drawn around
 * it (`full`, `bottom-clipped`, `none`, or `null` when the control is not inside the window and so cannot be judged), the rectangle looked at, and
 * whether the browser's own focus was on a text area. A stop named in `dimmed` has a tooltip over the ring's neighbourhood (the focus
 * opened it), whose shadow dims the ring's colour: its ring is looked for within `dimmedTolerance` per channel and not 40.
 */
export async function walk({ page, t }, { limit = 70, ringMs = 6000, dimmed = new Set(), dimmedTolerance = 70 } = {}) {
    const stops = [];
    const names = [];
    const seen = new Map();
    let previous = await t.stopId();
    let last = await stableShot(page);
    for (let i = 0; i < limit; i += 1) {
        await page.keyboard.press('Tab');
        // The focus moved when what Rune names changed, or, for two controls it describes the same (the first radio of two groups),
        // when the pixels changed from the picture of the last stop (the ring moved).
        const moved = await t.until(async () => (await t.stopId()) !== previous || (await t.diffBox(last, await page.screenshot())).n > 0, 10000);
        previous = await t.stopId();
        const name = await t.stop();
        const f = await t.focus();
        // The walk is round when the first stop comes again, told by name (the ids of Rune's focus are only two values taken in turn).
        names.push(name);
        if (!moved) {
            stops.push({ stop: name, moved: false });
            break;
        }
        const field = f.active === 'TEXTAREA';
        const label = field ? f.label : f.name;
        const n = seen.get(label) ?? 0;
        seen.set(label, n + 1);
        // The card may still be scrolling to the stop: read the rectangle again until it is inside the window, then look for the ring.
        let el;
        let ring = null;
        await t.until(async () => {
            const tree = await t.tree();
            el = elementOf(tree.elements, field ? 'textbox' : f.role, label, n);
            if (el && field) el = outerOf(tree.elements, el);
            if (!el || el.rect[1] < 0 || el.rect[1] + el.rect[3] > WINDOW_HEIGHT) return false;
            last = await page.screenshot();
            ring = ringKind(await t.ringSides(last, el.rect, dimmed.has(name) ? dimmedTolerance : 40));
            return ring !== 'none';
        }, ringMs);
        last = await page.screenshot();
        stops.push({ stop: name, ring, rect: el?.rect ?? null, field, moved: true });
        if (cycleOf(names)) break;
    }
    const cycle = cycleOf(names);
    // The last press landed on the first stop again: drop it from the list.
    return { stops: cycle ? stops.slice(0, cycle.length) : stops, cycle: cycle !== null };
}
