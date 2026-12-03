// Unit tests of the statistics and the profiles of budget-lib.mjs (E8.4.4): fake numbers, no browser, no network.
//   node --test frontends/rune/apps/web-rune/scripts/budget-lib.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { test } from 'node:test';
import { NETWORKS, PROPOSED_BAR, percentile, ratioAgainstBar, rootOption, rootUrl, summarize } from './budget-lib.mjs';

test('summarize: n, min, median, max; the median of an even count is the mean of the middle two', () => {
    assert.deepEqual(summarize([5, 1, 3]), { n: 3, min: 1, median: 3, max: 5 });
    assert.deepEqual(summarize([4, 1, 2, 3]), { n: 4, min: 1, median: 2.5, max: 4 });
    assert.deepEqual(summarize([7]), { n: 1, min: 7, median: 7, max: 7 });
});

test('summarize: an empty list, and values that are not numbers, are not counted', () => {
    assert.deepEqual(summarize([]), { n: 0, min: null, median: null, max: null });
    assert.deepEqual(summarize([NaN, undefined, 2, Infinity]), { n: 1, min: 2, median: 2, max: 2 });
});

test('percentile: nearest rank, no interpolation', () => {
    const v = Array.from({ length: 100 }, (_, i) => i + 1);
    assert.equal(percentile(v, 95), 95);
    assert.equal(percentile(v, 100), 100);
    assert.equal(percentile(v, 50), 50);
    assert.equal(percentile([10, 20, 30], 95), 30);
    assert.equal(percentile([10, 20, 30], 1), 10);
    assert.equal(percentile([], 95), null);
});

test('the 4G profile is 9 Mbit/s down, 1.5 up and 170 ms; unthrottled is no profile', () => {
    assert.equal(NETWORKS.unthrottled, null);
    assert.equal(NETWORKS['4g'].downloadThroughput, 1_125_000);
    assert.equal(NETWORKS['4g'].uploadThroughput, 187_500);
    assert.equal(NETWORKS['4g'].latency, 170);
});

test('ratioAgainstBar: the ratio next to the proposed 1.5, with no verdict of its own', () => {
    assert.equal(PROPOSED_BAR, 1.5);
    assert.deepEqual(ratioAgainstBar(1500, 1000), { ratio: 1.5, withinProposedBar: true, bar: 1.5 });
    assert.equal(ratioAgainstBar(1501, 1000).withinProposedBar, false);
    assert.equal(ratioAgainstBar(500, 1000).withinProposedBar, true);
    assert.deepEqual(ratioAgainstBar(null, 1000), { ratio: null, withinProposedBar: null, bar: 1.5 });
    assert.equal(ratioAgainstBar(1000, 0).ratio, null);
});

test('the root of a run: the editor is the page itself, the bar is ?root=bar, anything else is refused', () => {
    assert.equal(rootUrl('http://127.0.0.1:1', 'editor'), 'http://127.0.0.1:1/');
    assert.equal(rootUrl('http://127.0.0.1:1', 'bar'), 'http://127.0.0.1:1/?root=bar');
    assert.equal(rootOption('editor'), 'editor');
    assert.throws(() => rootOption('Bar'), /--root is editor or bar, not Bar/);
    assert.throws(() => rootUrl('http://x', 'toString'), /--root is/);
});

test('rootOrExit on a command line: a bad word is a message and exit code 2, a good one is the root', () => {
    const lib = new URL('./budget-lib.mjs', import.meta.url).href;
    const bad = spawnSync(process.execPath, ['--input-type=module', '-e', `import { rootOrExit } from '${lib}'; rootOrExit('nope');`], { encoding: 'utf8' });
    assert.equal(bad.status, 2);
    assert.match(bad.stderr, /^--root is editor or bar, not nope\n$/);
    const good = spawnSync(process.execPath, ['--input-type=module', '-e', `import { rootOrExit } from '${lib}'; console.log(rootOrExit('bar'));`], { encoding: 'utf8' });
    assert.equal(good.stdout, 'bar\n');
});
