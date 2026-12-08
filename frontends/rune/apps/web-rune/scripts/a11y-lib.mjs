// Helpers of the accessibility checks of the Rune web app (E8.4.5): the counters that print ok, gap and FAIL, Chromium's accessibility
// tree over the DevTools protocol, the reader of the focus Rune keeps, the pixel diff that finds a focus ring, and the pure rules the
// checks are made of (which are unit tested in a11y-lib.test.mjs, with no browser). `a11y.mjs` (the bar) and `a11y-editor.mjs` (the
// editor) are the two scripts that use it; Playwright is the machine's, so nothing here imports it.

/** The roles of the nodes a person can reach or press, as Chromium names them: each must have a name. */
export const INTERACTIVE = new Set(['button', 'tab', 'radio', 'textbox', 'option', 'checkbox', 'switch', 'combobox', 'menuitem', 'link', 'slider', 'spinbutton']);

/** The counters: `check` is a thing that must hold, `gap` a thing that is known not to hold and fails when it starts to. */
export function counters(log = console.log) {
    let failed = 0;
    return {
        check(ok, what, detail = '') {
            log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
            if (!ok) failed += 1;
            return ok;
        },
        gap(holds, what, detail = '') {
            log(`${holds ? 'gap ' : 'FAIL'} ${what}${holds ? '' : `: the gap is closed, assert it and drop this entry. ${detail}`}`);
            if (!holds) failed += 1;
            return holds;
        },
        info: (text) => log(text),
        get failed() {
            return failed;
        },
    };
}

/** The nodes of `Accessibility.getFullAXTree` that Chromium keeps (the ignored ones left out): role, name and its properties. */
export function keptNodes(nodes) {
    return nodes
        .filter((n) => !n.ignored)
        .map((n) => ({ role: n.role?.value, name: n.name?.value ?? '', props: Object.fromEntries((n.properties ?? []).map((p) => [p.name, p.value?.value])) }));
}

/** The interactive nodes that have no name: what a screen reader would announce as just "button". */
export function unnamed(nodes) {
    return nodes.filter((n) => INTERACTIVE.has(n.role) && n.name.trim() === '');
}

/** The first node of a role and name. */
export const named = (nodes, role, name) => nodes.find((n) => n.role === role && n.name === name);

/** The live regions Chromium kept: role, the politeness it set (polite or assertive) and the name. */
export function liveRegions(nodes) {
    return nodes.filter((n) => n.props.live === 'polite' || n.props.live === 'assertive').map((n) => ({ role: n.role, live: n.props.live, name: n.name }));
}

/** The lines of a Playwright ARIA snapshot that name a role (`- button "Move" [disabled]`), as `role name flags`. */
export function mirrorItems(text) {
    return text
        .split('\n')
        .map((l) => /^\s*- '?([a-z]+)(?: "((?:[^"\\]|\\.)*)")?((?: \[[^\]]+\])*)/.exec(l))
        .filter(Boolean)
        .map(([, role, name = '', flags]) => ({ role, name, flags: [...flags.matchAll(/\[([^\]]+)\]/g)].map((m) => m[1]) }));
}

/** Where a focus walk went round: the stops from the first up to (not including) its second visit, or null while it has not come round. */
export function cycleOf(stops) {
    const again = stops.indexOf(stops[0], 1);
    return again === -1 ? null : stops.slice(0, again);
}

/** The stops of a walk that appear more than once inside the cycle: the names a screen reader user cannot tell apart without their group. */
export function repeats(cycle) {
    return [...new Set(cycle.filter((s, i) => cycle.indexOf(s) !== i))];
}

/** The colour of the focus ring: the `selection` token of the dark theme (`crates/ui/meldframe-ui/src/tokens.rs`), which the editor draws in. */
export const RING = [96, 165, 250];

/**
 * What is drawn around a control, from the share of positions along each side that have a pixel of the ring's colour just outside it:
 * `full` (all four sides), `bottom-clipped` (the three others and none below: the card the control is in cuts the ring off when it scrolls
 * the control flush with its lower edge) or `none`.
 */
export function ringKind(sides, min = 0.8) {
    const has = (k) => sides[k] >= min;
    if (['top', 'right', 'bottom', 'left'].every(has)) return 'full';
    if (has('top') && has('right') && has('left') && !(sides.bottom > 0.2)) return 'bottom-clipped';
    return 'none';
}

/**
 * Which element of the tree a stop of the walk is: by role and label, the nth time that pair is met (two radio groups both have a
 * "Fixed"; a card, a section and a button can all be named for the same word, so the role is asked too).
 */
export function elementOf(elements, role, label, seen) {
    const all = elements.filter((e) => e.role === role && e.label === label && e.rect);
    return all[Math.min(seen, all.length - 1)];
}

/** The box a text field is drawn in: the largest text box of the tree that holds the element Rune labels (the ring goes around it). */
export function outerOf(elements, el) {
    const [x, y, w, h] = el.rect;
    const inside = elements.filter((e) => e.role === 'textbox' && e.rect && e.rect[0] <= x && e.rect[1] <= y && e.rect[0] + e.rect[2] >= x + w && e.rect[1] + e.rect[3] >= y + h);
    return inside.sort((a, b) => b.rect[2] * b.rect[3] - a.rect[2] * a.rect[3])[0] ?? el;
}

/**
 * A screenshot of a page that has stopped changing: taken again until `same` in a row are equal (the page repaints once, about three
 * seconds after its first frame, and again as it settles after an input), the last one when `max` ms are up.
 */
export async function stableShot(page, { gap = 1000, same = 3, max = 25000 } = {}) {
    let previous = await page.screenshot();
    let equal = 0;
    const end = Date.now() + max;
    while (Date.now() < end) {
        await page.waitForTimeout(gap);
        const next = await page.screenshot();
        equal = next.equals(previous) ? equal + 1 : 0;
        previous = next;
        if (equal >= same) break;
    }
    return previous;
}

/** The browser-side helpers over one page: a poller, the focus Rune names, the tree the app publishes, the mirror, Chromium's tree. */
export async function pageTools(page, browser) {
    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    // Poll until `fn` answers true; the app draws a frame after an input, and under software GL one can take over a second.
    const until = async (fn, ms = 8000) => {
        const end = Date.now() + ms;
        while (Date.now() < end) {
            if (await fn()) return true;
            await page.waitForTimeout(40);
        }
        return false;
    };
    const has = async (key) => (await tree()).elements.some((e) => e.key === key);
    const mirror = () => page.locator('[data-rune-a11y]').first().ariaSnapshot();
    // Where the keyboard is: the browser's active element (the canvas, or the text area Rune lends to a field) and the control Rune
    // names in `aria-activedescendant` of the canvas.
    const focus = () =>
        page.evaluate(() => {
            const a = document.activeElement;
            const id = document.querySelector('canvas[data-rune-canvas]')?.getAttribute('aria-activedescendant');
            const el = id ? document.getElementById(id) : null;
            // The labels of the groups the control is in, innermost first: two radios both named Fixed are told apart by their group.
            const groups = [];
            for (let n = el?.parentElement; n; n = n.parentElement) if (n.getAttribute('aria-label')) groups.push(n.getAttribute('aria-label'));
            return {
                id,
                groups: groups.join('<'),
                active: a?.tagName ?? null,
                label: a?.getAttribute?.('aria-label') ?? null,
                role: el?.getAttribute('role') ?? null,
                name: el?.getAttribute('aria-label') ?? null,
            };
        });
    // The name of the stop: the text field that has the real focus (the area Rune lends to it), or the control Rune names.
    const stop = async () => {
        const f = await focus();
        return f.active === 'TEXTAREA' ? `field "${f.label}"` : f.name !== null ? `${f.role} "${f.name}"` : null;
    };
    // The id Rune gives its focus alternates between two values, so the id with the groups the control is in says that the focus moved
    // (two radio groups both have a "Fixed", so the name alone does not).
    const stopId = async () => {
        const f = await focus();
        return f.active === 'TEXTAREA' ? `field:${f.label}` : f.name !== null ? `${f.id}@${f.groups}` : null;
    };
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Accessibility.enable');
    const ax = async () => keptNodes((await cdp.send('Accessibility.getFullAXTree')).nodes);
    // The pictures are decoded in a blank page: no image library is a dependency. `pixels` turns a base64 PNG into ImageData.
    const decoder = await (await browser.newContext()).newPage();
    await decoder.evaluate(() => {
        globalThis.pixels = async (s) => {
            const bm = await createImageBitmap(await (await fetch(`data:image/png;base64,${s}`)).blob());
            const c = new OffscreenCanvas(bm.width, bm.height);
            const g = c.getContext('2d');
            g.drawImage(bm, 0, 0);
            return g.getImageData(0, 0, bm.width, bm.height);
        };
    });
    // The box of the pixels that differ between two PNGs.
    const diffBox = (a, b) =>
        decoder.evaluate(
            async ([x, y]) => {
                const p = await globalThis.pixels(x);
                const q = await globalThis.pixels(y);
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
    // For each side of `rect` ([x, y, w, h], in pixels), the share of the positions along the middle half of the side that have a pixel
    // of the ring's colour (each channel within `tolerance`, 40 unless asked) in the five pixels outside it: a ring is there on all four sides, whatever else moved.
    const ringSides = (png, rect, tolerance = 40) =>
        decoder.evaluate(
            async ([s, [x, y, w, h], ring, tol]) => {
                const img = await globalThis.pixels(s);
                const at = (px, py) => {
                    if (px < 0 || py < 0 || px >= img.width || py >= img.height) return false;
                    const i = (Math.floor(py) * img.width + Math.floor(px)) * 4;
                    return [0, 1, 2].every((k) => Math.abs(img.data[i + k] - ring[k]) <= tol);
                };
                const share = (len, from, test) => {
                    let hit = 0;
                    let n = 0;
                    for (let t = Math.floor(len / 4); t < Math.ceil((len * 3) / 4); t += 1) {
                        n += 1;
                        if ([1, 2, 3, 4, 5].some((d) => test(from + t, d))) hit += 1;
                    }
                    return n === 0 ? 0 : hit / n;
                };
                return {
                    top: share(w, x, (u, d) => at(u, y - d)),
                    bottom: share(w, x, (u, d) => at(u, y + h + d - 1)),
                    left: share(h, y, (v, d) => at(x - d, v)),
                    right: share(h, y, (v, d) => at(x + w + d - 1, v)),
                };
            },
            [png.toString('base64'), rect, RING, tolerance],
        );
    return { tree, until, has, mirror, focus, stop, stopId, cdp, ax, diffBox, ringSides };
}

/**
 * Judge the run of a mutant (a11y-editor.mjs with `MELDFRAME_A11Y_MUTANT`): it is caught when the script exited 1 and every check named
 * in `mustFail` printed FAIL. Also says which FAIL lines it did not expect, so that a mutant that breaks more than it should is seen.
 */
export function judgeMutant(output, exitCode, mustFail) {
    const failed = output.split('\n').filter((line) => line.startsWith('FAIL'));
    const missing = mustFail.filter((text) => !failed.some((line) => line.includes(text)));
    const extra = failed.filter((line) => !mustFail.some((text) => line.includes(text)));
    return { caught: exitCode === 1 && missing.length === 0, missing, extra, failed: failed.length };
}
