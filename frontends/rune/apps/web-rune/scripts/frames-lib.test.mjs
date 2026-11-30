// Unit tests of frames-lib.mjs (E8.4.4): fake times, no browser.
//   node --test frontends/rune/apps/web-rune/scripts/frames-lib.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { defectOccurs, frameStats, framesIn, gridScene, intervals, latencies } from './frames-lib.mjs';

test('latencies: the wait from each event to the first frame after it; null when no frame follows', () => {
    assert.deepEqual(latencies([100, 200, 900], [90, 130, 260, 300]), [30, 60, null]);
    assert.deepEqual(latencies([10], [10, 25]), [15], 'a frame at the very instant of the event is not "after" it');
    assert.deepEqual(latencies([], [1, 2]), []);
});

test('intervals and frameStats: gaps, nearest-rank p95, the longest gap and the count over the limit', () => {
    assert.deepEqual(intervals([0, 16, 33, 49]), [16, 17, 16]);
    const frames = [0];
    for (let i = 0; i < 99; i += 1) frames.push(frames.at(-1) + 16); // 99 gaps of 16 ms
    frames.push(frames.at(-1) + 25); // one gap of 25 ms
    const s = frameStats(frames);
    assert.equal(s.gaps, 100);
    assert.equal(s.p95, 16);
    assert.equal(s.max, 25);
    assert.equal(s.over, 1);
    assert.equal(frameStats([0, 20, 40]).over, 0, 'a gap of exactly 20 ms is not over 20');
    assert.deepEqual(frameStats([5]), { frames: 1, gaps: 0, p50: null, p95: null, max: null, over: 0, limitMs: 20 });
});

test('defectOccurs: over 100 ms and over three times the second wheel, in at least one cycle', () => {
    assert.equal(defectOccurs([{ first: 2100, second: 16 }]), true);
    assert.equal(defectOccurs([{ first: 90, second: 10 }]), false, 'under 100 ms');
    assert.equal(defectOccurs([{ first: 300, second: 120 }]), false, 'not three times the second');
    assert.equal(defectOccurs([{ first: 300, second: 100 }]), false, 'exactly three times is not over');
    assert.equal(defectOccurs([{ first: 20, second: 16 }, { first: 800, second: 20 }]), true, 'one cycle is enough');
    assert.equal(defectOccurs([{ first: 5000, second: null }]), true, 'a second wheel that never showed its effect counts');
    assert.equal(defectOccurs([{ first: null, second: 10 }]), true, 'a first wheel that never showed its effect counts as the defect');
    assert.equal(defectOccurs([{ first: 20, second: 16 }, { first: null, second: null }]), true, 'one cycle with no effect is enough');
    assert.equal(defectOccurs([{ first: 100, second: 10 }]), false, 'exactly 100 ms is not over 100');
    assert.equal(defectOccurs([{ first: 101, second: 10 }]), true, '101 ms and over three times the second');
    assert.equal(defectOccurs([{ first: 101, second: 34 }]), false, '101 ms but not over three times 34');
    assert.equal(defectOccurs([{ first: 101, second: 33 }]), true, '101 ms is over three times 33');
    assert.equal(defectOccurs([]), false);
});

test('framesIn: counts timestamps in a half-open window', () => {
    assert.equal(framesIn([1, 5, 10, 11], 5, 11), 2);
});

test('gridScene: n nodes, one page, every rectangle inside the window, ordered keys, the count the criterion names', () => {
    for (const n of [5000, 19999]) {
        const nodes = gridScene(n);
        assert.equal(nodes.length, n);
        assert.equal(nodes.filter((x) => x.type === 'frame').length, 1);
        for (const r of nodes.slice(1)) {
            assert.ok(r.x >= 0 && r.y >= 0 && r.x + r.w <= 1280 + 1e-6 && r.y + r.h <= 800 + 1e-6, `${r.id} is inside the window`);
            assert.ok(r.w > 0 && r.h > 0);
        }
        const pos = nodes.slice(1).map((x) => x.pos);
        assert.deepEqual([...pos].sort(), pos, 'position keys are in order');
        assert.equal(new Set(nodes.map((x) => x.id)).size, n, 'ids are unique');
    }
    assert.throws(() => gridScene(1));
});
