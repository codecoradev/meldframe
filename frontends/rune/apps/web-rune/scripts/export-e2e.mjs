// The Export dialog of the Rune web app in Chromium (E8.3.8, web side): from a click in the editor, with the real mouse, to the file
// the browser downloaded and the text on the clipboard. The page is the build of `build.sh` on the scene file (no server).
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/export-e2e.mjs [--dir DIR]
//
// Playwright is found through NODE_PATH. What it asks, in the page and nowhere else:
//  - select the frame Page with a click on the canvas, open the File menu and its Export row: the dialog opens;
//  - Save: the browser downloads Page.html, whose bytes are the dialog's HTML, and the dialog's line says the download STARTED (the page
//    never hears that a file landed, so "saved" is never said); with the Tailwind form the stylesheet is the other file, meldframe.css;
//  - Copy: the line says the copy is under way and then that it is done only when the browser's promise settled, and the clipboard
//    holds exactly the file that was downloaded; a page that was not allowed the clipboard is told so in words and not that it copied;
//    and a page with no navigator.clipboard at all is told there is no clipboard (not that the browser refused);
//  - PNG: the section's button and the PNG tab's say there is no PNG in the browser yet, are off, and press nothing.
// The clipboard is granted to one browser context and not to the other. The events are the real ones of a mouse; no Meldframe server is used.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const dir = args.includes('--dir') ? args[args.indexOf('--dir') + 1] : join(here, '..', '.web');
const NO_PNG = 'PNG export is not available in the browser yet. Copy or save the HTML instead.';

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

const web = await serve(dir, 0);
const origin = `http://127.0.0.1:${web.address().port}/`;
const browser = await chromium.launch();

const tree = async (page) => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
const by = (t, key) => t.elements.find((e) => e.key === key);
/** Wait until the tree has an element keyed `key` (or, with `gone`, none), then give it back. */
async function waitFor(page, key, gone = false) {
    await page.waitForFunction(([k, g]) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === k) !== g, [key, gone], { timeout: 15_000 });
    return gone ? null : by(await tree(page), key);
}
/** A press with the real mouse at the middle of the element keyed `key`. */
async function click(page, key) {
    const e = await waitFor(page, key);
    await page.mouse.click(e.rect[0] + e.rect[2] / 2, e.rect[1] + e.rect[3] / 2);
}
/** Wait until a text of the tree is `words`, and say whether it came. */
async function says(page, words) {
    try {
        await page.waitForFunction((w) => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.text === w), words, { timeout: 8_000 });
        return true;
    } catch {
        return false;
    }
}
const texts = async (page) => (await tree(page)).elements.map((e) => e.text).filter(Boolean);

/** A page on the scene with the frame Page selected and the Export dialog open. */
async function opened(context) {
    const page = await context.newPage();
    await page.bringToFront();
    page.problems = [];
    page.on('console', (m) => m.type() === 'error' && page.problems.push(`console error: ${m.text()}`));
    page.on('pageerror', (e) => page.problems.push(`page error: ${e.message}`));
    await page.goto(origin);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60_000 });
    await page.waitForTimeout(500);
    const canvas = by(await tree(page), 'canvas');
    // World 500,400 is on the frame Page and on nothing in it (the card and the pill are elsewhere), at the home camera.
    await page.mouse.click(canvas.rect[0] + 500, canvas.rect[1] + 400);
    await waitFor(page, 'selection');
    await click(page, 'file-menu');
    await click(page, 'export');
    await waitFor(page, 'export-dialog');
    return page;
}

try {
    const granted = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true, permissions: ['clipboard-read', 'clipboard-write'] });
    const page = await opened(granted);
    check((await texts(page)).some((t) => t.includes('Page.html')) || by(await tree(page), 'export-code') !== undefined, 'the dialog is open on the frame Page');

    // Save: a real download, the bytes of the dialog's file, and the word is "started".
    const [html] = await Promise.all([page.waitForEvent('download', { timeout: 10_000 }), click(page, 'export-save')]);
    check(html.suggestedFilename() === 'Page.html', 'Save downloads Page.html', html.suggestedFilename());
    const htmlBytes = readFileSync(await html.path());
    check(/^<!doctype html>/i.test(htmlBytes.toString('utf8')) && htmlBytes.length > 200, 'the file is the exported HTML', `${htmlBytes.length} bytes`);
    check(await says(page, 'Download of Page.html started.'), 'the line says the download started');
    const said = (await texts(page)).filter((t) => /saved/i.test(t));
    check(said.length === 0, 'and nothing on the page says the file was saved', said.join(' | '));

    // The stylesheet of the Tailwind form is the other file.
    await click(page, 'export-file-css');
    const [css] = await Promise.all([page.waitForEvent('download', { timeout: 10_000 }), click(page, 'export-save')]);
    check(css.suggestedFilename() === 'meldframe.css', 'the stylesheet is downloaded as meldframe.css', css.suggestedFilename());
    const cssBytes = readFileSync(await css.path());
    check(cssBytes.length > 20 && !/^<!doctype/i.test(cssBytes.toString('utf8')), 'and holds the stylesheet, not the HTML', `${cssBytes.length} bytes`);

    // Copy: the line says what is known, and the clipboard holds the file shown.
    await click(page, 'export-file-html');
    await click(page, 'export-copy');
    check(await says(page, 'Page.html copied.'), 'Copy says the file is copied once the browser answered');
    const onClipboard = await page.evaluate(() => navigator.clipboard.readText());
    check(onClipboard === htmlBytes.toString('utf8'), 'the clipboard holds the HTML that was downloaded', `${onClipboard.length} characters against ${htmlBytes.length} bytes`);
    await click(page, 'export-file-css');
    await click(page, 'export-copy');
    check(await says(page, 'meldframe.css copied.'), 'the stylesheet is copied under its own name');
    check((await page.evaluate(() => navigator.clipboard.readText())) === cssBytes.toString('utf8'), 'and is what the clipboard holds');

    // PNG: no way to draw one here, said in fixed words in the dialog; the button is off and makes no request.
    await click(page, 'tab-png');
    check(await says(page, NO_PNG), 'the PNG tab says there is no PNG in the browser yet');
    const png = by(await tree(page), 'export-dialog-png');
    check(png && png.focusable === false, 'and its Export as PNG button is off');
    const mirror = await page.locator('[data-rune-a11y]').first().ariaSnapshot().catch((e) => `unavailable: ${e.message}`);
    check(/button "Export as PNG" \[disabled\]/.test(mirror), 'the accessibility mirror has it disabled too', mirror.split('\n').filter((l) => /PNG/.test(l)).join(' | '));
    await click(page, 'export-close');
    await waitFor(page, 'export-dialog', true);
    const section = by(await tree(page), 'export-png');
    check(section && section.focusable === false, 'the section\'s Export as PNG is off with the dialog closed');
    check(await says(page, NO_PNG), 'and its line says the same');
    check(page.problems.length === 0, 'no console error or page error', page.problems.join(' | '));

    // A page that was not allowed the clipboard is told so, not that the copy worked.
    const denied = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
    const refused = await opened(denied);
    await click(refused, 'export-copy');
    const outcome = await Promise.race([says(refused, 'The clipboard did not allow copying.').then((ok) => ok && 'refused'), says(refused, 'Page.html copied.').then((ok) => ok && 'copied')]);
    check(outcome === 'refused', 'with no clipboard permission the line says the clipboard did not allow copying', `${outcome}: ${(await texts(refused)).filter((t) => /cop/i.test(t)).join(' | ')}`);
    const never = (await texts(refused)).filter((t) => /Page\.html copied/.test(t));
    check(never.length === 0, 'and never says it copied', never.join(' | '));
    check(refused.problems.every((p) => /clipboard|Permissions|NotAllowed/i.test(p)), 'the only console error is the browser\'s own about the refused write', refused.problems.join(' | '));

    // A page with no clipboard at all (plain http on a name that is not loopback has none) is told there is none, not that the browser refused.
    const bare = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
    await bare.addInitScript(() => Object.defineProperty(Navigator.prototype, 'clipboard', { get: () => undefined }));
    const none = await opened(bare);
    check(await none.evaluate(() => navigator.clipboard === undefined), 'the page really has no navigator.clipboard');
    await click(none, 'export-copy');
    check(await says(none, 'There is no clipboard to copy to.'), 'with no clipboard the line says there is none');
    const lied = (await texts(none)).filter((t) => /copied|did not allow|did not work/.test(t));
    check(lied.length === 0, 'and says neither that it copied nor that the browser refused', lied.join(' | '));
    check(none.problems.length === 0, 'and no console error comes of it', none.problems.join(' | '));
} finally {
    await browser.close();
    web.close();
}
console.log(failed === 0 ? 'export-e2e: ok' : `export-e2e: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
