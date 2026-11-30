// The pure part of wheel-and-frames.mjs (E8.4.4, third box): what the frame times and the wheel times of a run add up to, and the
// scenes the frame runs open. No browser here, so the unit tests (frames-lib.test.mjs) feed it fake times. Times are milliseconds
// on one clock (the page's performance.now()).
import { percentile } from './budget-lib.mjs';

/** The wait from each event to the first frame after it. An event with no frame after it (the run ended) has null. */
export function latencies(eventTimes, frameTimes) {
    const frames = [...frameTimes].sort((a, b) => a - b);
    return eventTimes.map((e) => {
        const next = frames.find((f) => f > e);
        return next === undefined ? null : next - e;
    });
}

/** The gaps between presented frames, one less than the frames. */
export function intervals(frameTimes) {
    const f = [...frameTimes].sort((a, b) => a - b);
    return f.slice(1).map((t, i) => t - f[i]);
}

/**
 * The numbers C4 of docs/spikes/rune-desktop-spike.md reads, for a run: how many frame gaps, p50 and p95 (nearest rank), the longest
 * gap and how many gaps are over `limitMs`. It judges nothing: the criterion is for a real GPU path, and a software run only
 * says what it measured.
 */
export function frameStats(frameTimes, limitMs = 20) {
    const gaps = intervals(frameTimes);
    return {
        frames: frameTimes.length,
        gaps: gaps.length,
        p50: percentile(gaps, 50),
        p95: percentile(gaps, 95),
        max: gaps.length ? Math.max(...gaps) : null,
        over: gaps.filter((g) => g > limitMs).length,
        limitMs,
    };
}

/**
 * C9 of the spike note, applied to a browser: the first wheel after a rest "occurs" (the defect shows) if, in at least one cycle,
 * the first latency is over 100 ms and over three times that of the second wheel event 100 ms later. A wheel whose effect never
 * showed (latency null: no frame with a changed overlay within the script's 20 s) is the worst late frame there is, so a cycle
 * with a null first or second latency counts as the defect and is never skipped.
 */
export function defectOccurs(cycles, minMs = 100, factor = 3) {
    return cycles.some((c) => c.first === null || c.second === null || (c.first > minMs && c.first > factor * c.second));
}

/** The frames drawn in a window: how many timestamps fall in [from, to). */
export function framesIn(frameTimes, from, to) {
    return frameTimes.filter((t) => t >= from && t < to).length;
}

/**
 * A scene of `n` nodes (one page frame and `n - 1` rectangles) that all lie inside a 1280 by 800 window at the home camera, so
 * every node is visible and none is clipped: a grid of equal cells that fills the window. It is not the file of tools/hit-perf.mjs
 * (clipping frames of 100 rectangles, spread over a plane much bigger than a window), which cannot be seen whole at the home
 * camera of the web build. Returns the nodes in the order of a scene file.
 */
export function gridScene(n, width = 1280, height = 800) {
    if (!Number.isInteger(n) || n < 2) throw new Error('a scene needs at least a page and one rectangle');
    const rects = n - 1;
    const cols = Math.ceil(Math.sqrt((rects * width) / height));
    const rows = Math.ceil(rects / cols);
    const cw = width / cols;
    const ch = height / rows;
    const nodes = [{ id: 'page', type: 'frame', name: 'Page', pos: 'a0', x: 0, y: 0, w: width, h: height, clip: false, fill: '#f4f4f5' }];
    for (let i = 0; i < rects; i += 1) {
        const [c, r] = [i % cols, Math.floor(i / cols)];
        const rgb = ((Math.imul(i + 1, 2654435761) >>> 8) & 0xffffff).toString(16).padStart(6, '0');
        nodes.push({
            id: `r${i}`, type: 'rect', name: `R${i}`, parentId: 'page', pos: `a${String(i).padStart(6, '0')}`,
            x: +(c * cw + cw * 0.1).toFixed(3), y: +(r * ch + ch * 0.1).toFixed(3), w: +(cw * 0.8).toFixed(3), h: +(ch * 0.8).toFixed(3),
            fill: `#${rgb}`,
        });
    }
    return nodes;
}
