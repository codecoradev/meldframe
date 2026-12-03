// The first wheel after idle, the frames drawn at rest, and pan and zoom frame times of the Rune web build (E8.4.4, third box).
//
//   node apps/web-rune/scripts/wheel-and-frames.mjs <mode> [options]        (Playwright from NODE_PATH; a build from build.sh)
//   mode wheel   [--rests 5,30,60] [--cycles N] [--gesture pan|zoom]   anomalyco/rune#2549: rest with no input for each time, then one
//                wheel event, and the time from the event to the first frame that shows its effect; then a second wheel event 100 ms
//                after the first one's frame, timed the same way. The page selects the box of the scene first, so the effect of a wheel
//                is visible in the tree the app publishes: the `selection` element moves (pan) or scales (zoom), and the effect frame
//                is the first frame after the event whose selection rectangle differs from the one before it. The event time is the
//                page's own `event.timeStamp` and the frame time is when the app's `on_frame_drawn` hook ran, both on performance.now().
//                "Occurs" is C9 of docs/spikes/rune-desktop-spike.md: in at least one cycle the first latency is over 100 ms and over
//                three times the second, or a wheel never showed its effect within 20 s (that counts as the defect). The latency is to the
//                app's hook, which fires before the frame is presented, while the defect is a frame that PRESENTS late: a late present that
//                does not delay the hook cannot be seen by this measurement (see section 3.3 of docs/rune-web-budgets.md). The spike asks 10
//                cycles for each rest time on the 5,000-node file; the default here is 3 cycles on the 4-node scene of the page (--cycles N),
//                so a run with the defaults is weaker than the spike's and says so in the note.
//   mode rest    [--seconds 60]   frames drawn in the given time at rest after the first paint settles (the page is touched by nothing):
//                the no-frames-at-rest win (C6) and, with a heartbeat, what the mitigation costs.
//   mode frames  [--sizes 5000,20000] [--ticks 300] [--cpu-throttle 4]   pan (plain wheel events back and forth, 25% of the window width
//                in 8 events of 40 px) and zoom (Ctrl and the wheel, 10 events in and 10 out, 7% each, about twice the zoom) over a
//                grid of that many nodes that all lie in the window at the home camera. A tick is one wheel event dispatched from inside
//                the page and the wait for the next frame the app draws; the next tick follows at once (input pumped continuously). It
//                prints the gaps between frames (p50, p95, longest, how many over 20 ms) and the wait from each event to its frame, next
//                to the numbers C4 reads (no gap over 20 ms in 300 ticks, p95 at most 18 ms), and decides nothing: the criterion is for
//                a real GPU path, and this build ran on whatever GL the browser gave it (the machine line says which). A gap is the time
//                between two calls of the app's `on_frame_drawn` hook: it fires when the app has drawn, before the GPU presents, so a
//                stall after it (a read-back in software GL) shows in the next gap, and the wait from an event to its frame is to that hook,
//                not to the screen. The browser's own requestAnimationFrame gaps over the same run are printed beside them.
// Options for wheel and rest: --heartbeat MS (default off) injects a page-side heartbeat that sends the app an event every MS
//   milliseconds so that it never rests, and --beat resize|move|wheel0|pan1 picks the event (a resize of the window, a pointer move over the
//   canvas, a wheel event with no delta: these three draw no frame in the build, measured; and pan1, one pixel of pan, right and
//   then left, which does). That is an experiment of the page and not a change to the app: what it costs is the frames per
//   minute that `rest` counts with the same options. Common: --dir DIR (the build), --dpr N (device scale factor, default 1),
//   --out FILE (the results as JSON), --root editor|bar (the root the page opens: the editor, the default, or the bar of Move and Undo at `?root=bar`, which is what this script measured before the editor was the default; the numbers of the two are not the same measurement, see docs/rune-web-budgets.md). Chromium only: no result for Firefox or WebKit exists, and none is printed.
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { machineInfo, percentile, rootOrExit, rootUrl, staticServer, summarize } from './budget-lib.mjs';
import { defectOccurs, framesIn, frameStats, gridScene, latencies } from './frames-lib.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const mode = args[0];
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const dpr = Number(arg('--dpr', 1));
const heartbeat = Number(arg('--heartbeat', 0));
const beat = arg('--beat', 'resize');
const outFile = arg('--out', null);
const root = rootOrExit(arg('--root', 'editor'));
const VIEWPORT = { width: 1280, height: 800 };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
if (!['wheel', 'rest', 'frames'].includes(mode)) {
    console.error('usage: wheel-and-frames.mjs wheel|rest|frames [options] (see the top of the file)');
    process.exit(2);
}
if (!['resize', 'move', 'wheel0', 'pan1'].includes(beat)) throw new Error('--beat is resize, move, wheel0 or pan1');

// Runs in the page before its own script. frames: when each frame was drawn; rects: the selection rectangle in that frame's tree.
const PROBE = () => {
    const t = (globalThis.__t = { frames: [], rects: [], wheels: [], onFrame: null });
    let value;
    Object.defineProperty(globalThis, '__meldframeTree', {
        configurable: true,
        get: () => value,
        set: (v) => {
            value = v;
            t.frames.push(performance.now());
            let rect = null;
            if (v.includes('"selection"')) {
                try { rect = JSON.parse(v).elements.find((e) => e.key === 'selection')?.rect ?? null; } catch { rect = null; }
            }
            t.rects.push(rect);
            t.onFrame?.();
        },
    });
    window.addEventListener('wheel', (e) => t.wheels.push(e.timeStamp), { capture: true, passive: true });
};

async function openPage(browser, url) {
    const ctx = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: dpr });
    const page = await ctx.newPage();
    const problems = [];
    page.on('pageerror', (e) => problems.push(e.message));
    page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
    await page.addInitScript(PROBE);
    await page.goto(url);
    await page.waitForFunction(() => globalThis.__t.frames.length > 0, null, { timeout: 120_000, polling: 'raf' });
    return { ctx, page, problems };
}

/** Click the point and wait until the app draws the selection overlay for it. */
async function select(page, point) {
    await page.mouse.move(point.x, point.y);
    for (let i = 0; i < 100; i += 1) {
        await page.mouse.click(point.x, point.y);
        await sleep(100);
        if (await page.evaluate(() => globalThis.__t.rects.at(-1) !== null)) return;
    }
    throw new Error('the click never selected a node');
}
const canvasOrigin = async (page) => {
    const tree = JSON.parse(await page.evaluate(() => globalThis.__meldframeTree));
    return tree.elements.find((e) => e.key === 'canvas').rect;
};

function startHeartbeat(page, ms, kind) {
    return page.evaluate(({ ms, kind }) => {
        const canvas = document.querySelector('canvas[data-rune-canvas]');
        const at = { clientX: 200, clientY: 300, bubbles: true };
        const send = {
            resize: () => window.dispatchEvent(new Event('resize')),
            move: () => canvas.dispatchEvent(new PointerEvent('pointermove', { ...at, pointerType: 'mouse' })),
            wheel0: () => canvas.dispatchEvent(new WheelEvent('wheel', { ...at, deltaX: 0, deltaY: 0, deltaMode: 0, cancelable: true })),
            // One pixel of pan, right and then left: a real change of the camera, so the app draws a frame, and the view is back where it was.
            pan1: () => canvas.dispatchEvent(new WheelEvent('wheel', { ...at, deltaX: globalThis.__beats % 2 ? -1 : 1, deltaY: 0, deltaMode: 0, cancelable: true })),
        }[kind];
        globalThis.__beats = 0;
        setInterval(() => { send(); globalThis.__beats += 1; }, ms);
    }, { ms, kind });
}

/** One real wheel event (Chromium's input pipeline, trusted) and the frame that shows it. */
async function wheelOnce(page, gesture) {
    const before = await page.evaluate(() => ({ rect: JSON.stringify(globalThis.__t.rects.at(-1)), n: globalThis.__t.wheels.length }));
    if (gesture === 'zoom') await page.keyboard.down('Control');
    await page.mouse.wheel(0, gesture === 'zoom' ? -7 : 40);
    if (gesture === 'zoom') await page.keyboard.up('Control');
    try {
        const handle = await page.waitForFunction(({ before }) => {
            const t = globalThis.__t;
            if (t.wheels.length <= before.n) return false;
            const at = t.wheels[before.n];
            for (let i = 0; i < t.frames.length; i += 1) if (t.frames[i] > at && JSON.stringify(t.rects[i]) !== before.rect) return { at, frame: t.frames[i] };
            return false;
        }, { before }, { timeout: 20_000, polling: 'raf' });
        const { at, frame } = await handle.jsonValue();
        return { at, frame, latency: frame - at };
    } catch {
        return { at: null, frame: null, latency: null };
    }
}

async function boxPoint(page) {
    const c = await canvasOrigin(page);
    return { x: c[0] + 135, y: c[1] + 130 }; // the box of tools/snap/scenes/fixture.json at the home camera
}

async function wheelMode(browser, url) {
    const rests = arg('--rests', '5,30,60').split(',').map(Number);
    const cycles = Number(arg('--cycles', 3));
    const gesture = arg('--gesture', 'pan');
    const out = { gesture, heartbeat: heartbeat || null, beat: heartbeat ? beat : null, rests: {} };
    for (const rest of rests) {
        const list = [];
        for (let i = 0; i < cycles; i += 1) {
            const { ctx, page, problems } = await openPage(browser, url);
            const point = await boxPoint(page);
            await select(page, point);
            await sleep(1500);
            if (heartbeat) await startHeartbeat(page, heartbeat, beat);
            const from = await page.evaluate(() => performance.now());
            await sleep(rest * 1000);
            const rested = await page.evaluate((from) => globalThis.__t.frames.filter((f) => f >= from).length, from);
            const first = await wheelOnce(page, gesture);
            await sleep(100);
            const second = await wheelOnce(page, gesture);
            list.push({ first: first.latency, second: second.latency, framesAtRest: rested, problems });
            await ctx.close();
        }
        out.rests[rest] = list;
        const f = (k) => list.map((c) => (c[k] === null ? 'none' : `${Math.round(c[k])}`)).join(', ');
        console.log(`rest ${String(rest).padStart(2)} s  first wheel ms [${f('first')}]  second wheel ms [${f('second')}]  frames at rest [${list.map((c) => c.framesAtRest).join(', ')}]${list.some((c) => c.problems.length) ? `  PAGE ERRORS: ${list.flatMap((c) => c.problems).join(' | ')}` : ''}`);
    }
    const all = Object.values(out.rests).flat();
    out.occurs = defectOccurs(all);
    const firsts = summarize(all.map((c) => c.first)), seconds = summarize(all.map((c) => c.second));
    const r1 = (n) => (n === null ? "n/a" : n.toFixed(1));
    console.log(`first wheel: n=${firsts.n} min ${r1(firsts.min)} / median ${r1(firsts.median)} / max ${r1(firsts.max)} ms; second wheel: n=${seconds.n} median ${r1(seconds.median)} / max ${r1(seconds.max)} ms`);
    console.log(`the defect (C9 rule: first over 100 ms and over 3x the second, or no effect seen, in one cycle) ${out.occurs ? 'OCCURS' : 'was not seen'} in ${all.length} cycles on this browser and GL (latency is to the app's hook, not to presentation)`);
    return out;
}

async function restMode(browser, url) {
    const seconds = Number(arg('--seconds', 60));
    const { ctx, page, problems } = await openPage(browser, url);
    const point = await boxPoint(page);
    await select(page, point);
    await sleep(2000); // the start-up burst settles
    if (heartbeat) await startHeartbeat(page, heartbeat, beat);
    const from = await page.evaluate(() => performance.now());
    await sleep(seconds * 1000);
    const to = await page.evaluate(() => performance.now());
    const { frames, beats } = await page.evaluate(() => ({ frames: globalThis.__t.frames, beats: globalThis.__beats ?? 0 }));
    await ctx.close();
    const out = { seconds, heartbeat: heartbeat || null, beat: heartbeat ? beat : null, framesAtRest: framesIn(frames, from, to), atMs: frames.filter((f) => f >= from && f < to).map((f) => Math.round(f - from)), beats, framesBefore: framesIn(frames, 0, from), problems };
    console.log(`rest ${seconds} s${heartbeat ? ` with a ${beat} heartbeat every ${heartbeat} ms (${beats} beats)` : ' with no heartbeat'}: ${out.framesAtRest} frames drawn at rest${out.atMs.length && !heartbeat ? ` (at ${out.atMs.slice(0, 10).join(', ')} ms into the window)` : ''} (${out.framesBefore} before, in start-up and the click)${problems.length ? `  PAGE ERRORS: ${problems.join(' | ')}` : ''}`);
    return out;
}

/** The in-page pump: tick = one wheel event, then wait for the next frame; the next event goes in a new task at once. */
const PUMP = ({ ticks, gesture, x, y }) => new Promise((resolve) => {
    const t = globalThis.__t;
    const target = document.querySelector('canvas[data-rune-canvas]');
    const channel = new MessageChannel();
    const pan = gesture === 'pan';
    const sweep = pan ? 8 : 10;
    const starts = [];
    const raf = [];
    const framesFrom = t.frames.length;
    let i = 0;
    let running = true;
    // The browser's own frame cadence during the run, independent of the app's hook: a callback of requestAnimationFrame.
    const loop = (now) => { if (running) { raf.push(now); requestAnimationFrame(loop); } };
    requestAnimationFrame(loop);
    const fire = () => {
        if (i >= ticks) { running = false; return resolve({ starts, framesFrom, done: i, raf }); }
        const dir = Math.floor(i / sweep) % 2 === 0 ? 1 : -1;
        const timer = setTimeout(() => { t.onFrame = null; running = false; resolve({ starts, framesFrom, done: i, stuck: true, raf }); }, 10_000);
        t.onFrame = () => { clearTimeout(timer); t.onFrame = null; i += 1; channel.port2.postMessage(0); };
        starts.push(performance.now());
        target.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: x, clientY: y, deltaMode: 0, deltaX: pan ? dir * 40 : 0, deltaY: pan ? 0 : -dir * 7, ctrlKey: !pan }));
    };
    channel.port1.onmessage = fire;
    fire();
});

/** The size of the canvas at the home camera, read from the tree of a page on the default scene: the editor's is not the window's. */
async function canvasSize(browser, url) {
    const { ctx, page } = await openPage(browser, url);
    const [, , w, h] = await canvasOrigin(page);
    await ctx.close();
    return [w, h];
}

async function framesMode(browser) {
    const sizes = arg('--sizes', '5000,20000').split(',').map(Number);
    const ticks = Number(arg('--ticks', 300));
    const throttle = Number(arg('--cpu-throttle', 1));
    const out = {};
    // The bar's canvas is the window (the grid was always laid out 1280 by 800); the editor's is what its panels leave, and a grid of
    // the window's size would lie partly outside it: the grid is laid out over the canvas the page actually has.
    const [cw, ch] = root === 'bar' ? [VIEWPORT.width, VIEWPORT.height] : await canvasSize(browser, rootUrl(served.url, root));
    console.log(`root ${root}: the grid fills the canvas, ${cw} by ${ch} points at the home camera`);
    for (const size of sizes) {
        const nodes = gridScene(size, cw, ch);
        const body = Buffer.from(JSON.stringify({ nodes }));
        const served = await staticServer(dir, { overrides: { '/scene.json': { body, type: 'application/json' } }, cache: false });
        try {
            for (const gesture of ['pan', 'zoom']) {
                const { ctx, page, problems } = await openPage(browser, rootUrl(served.url, root));
                if (throttle > 1) await (await ctx.newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: throttle });
                const c = await canvasOrigin(page);
                const box = nodes[1];
                const point = { x: c[0] + box.x + box.w / 2, y: c[1] + box.y + box.h / 2 };
                await select(page, point);
                await sleep(1000);
                const run = await page.evaluate(PUMP, { ticks, gesture, x: point.x, y: point.y });
                const { frames, rects } = await page.evaluate(() => ({ frames: globalThis.__t.frames, rects: globalThis.__t.rects }));
                await ctx.close();
                const drawn = frames.slice(run.framesFrom);
                const moved = new Set(rects.slice(run.framesFrom).map((x) => JSON.stringify(x))).size > 1;
                const wait = latencies(run.starts, drawn).filter((x) => x !== null);
                const s = frameStats(drawn);
                const r = frameStats(run.raf);
                out[`${size}/${gesture}`] = { ticks: run.done, stuck: run.stuck ?? false, effectSeen: moved, frameGaps: s, rafGaps: r, eventToFrame: { p50: percentile(wait, 50), p95: percentile(wait, 95), max: Math.max(...wait) }, problems };
                console.log(`${String(size).padStart(5)} nodes ${gesture.padEnd(4)}${throttle > 1 ? ` (CPU ${throttle}x)` : ''}: ${run.done}/${ticks} ticks${run.stuck ? ' STUCK' : ''}, ${drawn.length} frames, gaps p50 ${fmt(s.p50)} / p95 ${fmt(s.p95)} / max ${fmt(s.max)} ms, ${s.over} of ${s.gaps} over ${s.limitMs} ms; event to frame p50 ${fmt(out[`${size}/${gesture}`].eventToFrame.p50)} / p95 ${fmt(out[`${size}/${gesture}`].eventToFrame.p95)} ms; browser rAF gaps p95 ${fmt(r.p95)} / max ${fmt(r.max)} ms; the overlay moved: ${moved}${problems.length ? `  PAGE ERRORS: ${problems.join(' | ')}` : ''}`);
            }
        } finally {
            served.close();
        }
    }
    return out;
}
const fmt = (n) => (n === null || n === undefined ? 'n/a' : n.toFixed(1));

const served = await staticServer(dir, { cache: false });
const browser = await chromium.launch();
let result;
try {
    const probe = await browser.newPage();
    const machine = await machineInfo(browser, probe);
    await probe.close();
    console.log(`root: ${root}; machine: ${machine.cpu}; ${machine.memoryGiB} GiB; Chromium ${machine.chromium} (headless); GL: ${machine.glRenderer}${machine.softwareGl ? ' (software, NOT a real GPU)' : ''}; viewport ${VIEWPORT.width}x${VIEWPORT.height} at ${dpr}x`);
    result = { mode, root, machine, dir, data: mode === 'wheel' ? await wheelMode(browser, rootUrl(served.url, root)) : mode === 'rest' ? await restMode(browser, rootUrl(served.url, root)) : await framesMode(browser) };
} finally {
    await browser.close();
    served.close();
}
if (outFile) writeFileSync(outFile, `${JSON.stringify(result, null, 2)}\n`);
