// The smoke test of the Rune web app (E8.4.1): serves the build, opens it in Chromium, and asserts what the page drew.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/smoke.mjs [--dir DIR] [--shot FILE]
//
// Playwright is found through NODE_PATH (it is a tool of the machine, not a dependency of the repository). The test
//  - waits for the first frame the page draws and reads the element tree the app publishes in `globalThis.__meldframeTree`
//    (the desktop shell's own dump, `meldframe_desktop::tree`, taken from the runtime that drew the frame);
//  - asserts that tree and the accessibility mirror of the page, for the editor, which is what opens (the cards, the toolbar, the
//    status words, the canvas), and for the bar of Move and Undo that `?root=bar` still opens (E8.3.3);
//  - clicks a box of the scene and asserts the tree grows the selection overlay: the pointer reached the app layer through wasm;
//  - fails on any console error, page error or failed request (console warnings are printed, not judged);
//  - prints the numbers: wasm size raw and gzip, time to the first frame, the graphics backend the browser gave Rune.
// It loads a scene file served beside the page. It does not load a file from a development server: the page has no connection
// to one yet (E8.4.2), so the second box of E8.4.1 is not what this proves.
import { createRequire } from 'node:module';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const shot = arg('--shot', null);
const VIEWPORT = { width: 1280, height: 800 };

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

const server = await serve(dir);
const base = `http://127.0.0.1:${server.address().port}/`;
const browser = await chromium.launch();
const by = (tr, key) => tr.elements.find((e) => e.key === key);

/** Open the page at `query`, wait for its first frame and its size to settle; the tree reader, the problems and the numbers come back. */
async function open(query) {
    const page = await (await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 2 })).newPage();
    const problems = [];
    const warnings = [];
    page.on('console', (m) => {
        if (m.type() === 'error') problems.push(`console error: ${m.text()}`);
        if (m.type() === 'warning') warnings.push(m.text());
    });
    page.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => problems.push(`request failed: ${r.url()}`));
    page.on('response', (r) => r.status() >= 400 && problems.push(`HTTP ${r.status()}: ${r.url()}`));
    // The app sets the tree property once for every frame it draws: note when the first one came.
    await page.addInitScript(() => {
        let value;
        Object.defineProperty(globalThis, '__meldframeTree', {
            configurable: true,
            get: () => value,
            set: (v) => {
                globalThis.__firstFrameAt ??= performance.now();
                value = v;
            },
        });
    });
    await page.goto(`${base}${query}`);
    await page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60000 });
    const tree = async () => JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    const first = await page.evaluate(() => globalThis.__firstFrameAt);
    // Let the canvas report its size to the app layer and the frames after it settle.
    await page.waitForTimeout(500);
    const mirror = await page.locator('[data-rune-a11y]').first().ariaSnapshot().catch((e) => `unavailable: ${e.message}`);
    return { page, tree, problems, warnings, first, mirror, t: await tree() };
}

/** A click on the box `Box` of the scene (world 110,110, 50 by 40) at the home camera: canvas points are world units. */
async function clickBox({ page, tree }, canvas) {
    await page.mouse.click(canvas.rect[0] + 135, canvas.rect[1] + 130);
    await page.waitForFunction(() => JSON.parse(globalThis.__meldframeTree).elements.some((e) => e.key === 'selection'), null, { timeout: 10000 });
    const selected = await tree();
    const selection = by(selected, 'selection');
    check(selection && selection.rect[2] === 50 && selection.rect[3] === 40, 'a click selects the box: the overlay has its 50 by 40 rectangle', JSON.stringify(selection?.rect));
    return selected;
}
try {
    // The editor, which is what opens (E8.3.3): the layout of the panels over the canvas, with the feedback layer in it.
    console.log('page: the default root, the editor');
    const e = await open('');
    check(JSON.stringify(e.t.window) === JSON.stringify([VIEWPORT.width, VIEWPORT.height]), 'the tree is as big as the viewport', JSON.stringify(e.t.window));
    for (const key of ['editor', 'layers-card', 'right-card', 'canvas', 'canvas-host', 'toolbar', 'feedback']) check(by(e.t, key) !== undefined, `the tree has the element ${key}`);
    check(by(e.t, 'bar') === undefined && by(e.t, 'move') === undefined, 'the bar of Move and Undo is not there');
    check(by(e.t, 'connection') !== undefined && e.mirror.includes('Connecting: this build has no server connection'), 'the status says what this build has', e.mirror);
    const ecanvas = by(e.t, 'canvas');
    check(ecanvas && ecanvas.rect[0] === 272 && ecanvas.rect[2] === 708 && ecanvas.rect[3] === VIEWPORT.height, 'the canvas fills what the two cards leave', JSON.stringify(ecanvas?.rect));
    check(!e.t.elements.some((x) => x.key === 'selection'), 'nothing is selected at the start');
    check(/toolbar "Tools"/.test(e.mirror) && /button "Select" \[pressed\]/.test(e.mirror) && /group "Properties"/.test(e.mirror), 'the accessibility mirror has the Tools toolbar and the Properties group', e.mirror);
    const selected = await clickBox(e, ecanvas);
    check(by(selected, 'title')?.text !== 'Nothing selected', 'and the Properties panel has it', by(selected, 'title')?.text);
    // Which backend Rune got: a canvas keeps the context type it was given, and asks for another type answer null.
    const backend = await e.page.evaluate(() => {
        const gpu = document.querySelector('canvas[data-rune-canvas]');
        const kind = gpu.getContext('webgpu') ? 'webgpu' : gpu.getContext('webgl2') ? 'webgl2' : 'none';
        const cpu = document.querySelector('canvas[data-rune-cpu]') !== null;
        return { kind, cpuCanvasStillThere: cpu, navigatorGpu: 'gpu' in navigator };
    });
    check(backend.kind !== 'none' || backend.cpuCanvasStillThere, 'Rune drew on a GPU context or the CPU canvas', JSON.stringify(backend));
    if (shot) await e.page.screenshot({ path: shot });

    const wasm = readFileSync(join(dir, 'app_bg.wasm'));
    const files = readdirSync(dir).map((f) => `${f} ${statSync(join(dir, f)).size}`);
    console.log(`wasm: ${wasm.length} bytes raw, ${gzipSync(wasm, { level: 9 }).length} bytes gzip`);
    console.log(`first frame: ${Math.round(e.first)} ms after navigation start (cold, loopback, software GL, no throttling)`);
    console.log(`backend: ${backend.kind} (navigator.gpu present: ${backend.navigatorGpu}, CPU canvas still there: ${backend.cpuCanvasStillThere})`);
    console.log(`files: ${files.join(', ')}`);
    console.log(`tree: ${e.t.elements.length} elements; after the click ${selected.elements.length}`);
    for (const w of e.warnings) console.log(`warn ${w}`);
    check(e.problems.length === 0, 'no console error, page error or failed request', e.problems.join(' | '));

    // The bar of Move and Undo, which `?root=bar` still opens: the scripts that test the transport ask for it.
    console.log('page: ?root=bar, the bar');
    const b = await open('?root=bar');
    const t = b.t;
    check(JSON.stringify(t.window) === JSON.stringify([VIEWPORT.width, VIEWPORT.height]), 'the tree is as big as the viewport', JSON.stringify(t.window));
    for (const key of ['bar', 'move', 'undo', 'status', 'canvas']) check(by(t, key) !== undefined, `the tree has the element ${key}`);
    check(by(t, 'editor') === undefined, 'the editor is not there');
    check(by(t, 'status')?.text === 'Connecting: this build has no server connection', 'the status says what this build has', by(t, 'status')?.text);
    check(by(t, 'move')?.label === 'Move' && by(t, 'undo')?.label === 'Undo', 'the buttons are named Move and Undo');
    const canvas = by(t, 'canvas');
    check(canvas && canvas.rect[2] === VIEWPORT.width && canvas.rect[3] > 600, 'the canvas fills the width under the bar', JSON.stringify(canvas?.rect));
    check(!t.elements.some((x) => x.key === 'selection'), 'nothing is selected at the start');
    check(/button "Move"/.test(b.mirror) && /button "Undo"/.test(b.mirror), 'the accessibility mirror names the Move and Undo buttons', b.mirror);
    await clickBox(b, canvas);
    check(b.problems.length === 0, 'no console error, page error or failed request', b.problems.join(' | '));
} finally {
    await browser.close();
    server.close();
}
console.log(failed === 0 ? 'smoke: ok' : `smoke: ${failed} check(s) failed`);
