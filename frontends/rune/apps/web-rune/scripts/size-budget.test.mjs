// Unit tests of the pure part of the wasm size check (E8.4.4, first box): the comparison and the reading of the reason line.
//   node --test frontends/rune/apps/web-rune/scripts/size-budget.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { BUDGET_BYTES, judge, readReason } from './size-budget-lib.mjs';

const BASE = { baselineBytes: 4_500_000, budgetBytes: BUDGET_BYTES };
const REASON = 'the app layer now links the variables panel';
const run = (measured, over = {}) => judge({ measured, base: BASE, head: BASE, reason: null, ...over });

test('the budget is 5,000,000 bytes: the decimal megabyte, the stricter reading of 5.0 MB', () => {
    assert.equal(BUDGET_BYTES, 5_000_000);
});

test('no growth and a shrink pass, with no reason', () => {
    assert.equal(run(4_500_000).ok, true);
    assert.equal(run(4_000_000).ok, true);
});

test('growth of 4.9% passes without a reason', () => {
    const r = run(4_720_500); // +4.9%
    assert.equal(r.ok, true, r.failures.join('|'));
    assert.ok(Math.abs(r.growthPercent - 4.9) < 0.001);
});

test('growth of exactly 5% passes, one byte over fails', () => {
    assert.equal(run(4_725_000).ok, true);
    const r = run(4_725_001);
    assert.equal(r.ok, false);
    assert.match(r.failures[0], /5%/);
});

test('growth of 5.1% fails without a reason and passes with one', () => {
    const bare = run(4_729_500); // +5.1%
    assert.equal(bare.ok, false);
    assert.match(bare.failures.join('\n'), /Size growth:/);
    const excused = run(4_729_500, { reason: REASON });
    assert.equal(excused.ok, true, excused.failures.join('|'));
    assert.match(excused.notes.join('\n'), /the pull request says why/);
});

test('over the budget fails even with a reason', () => {
    const r = run(5_000_001, { base: { baselineBytes: 4_990_000, budgetBytes: BUDGET_BYTES }, head: { baselineBytes: 4_990_000, budgetBytes: BUDGET_BYTES }, reason: REASON });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget/);
    assert.equal(run(5_000_000, { base: { baselineBytes: 4_990_000, budgetBytes: BUDGET_BYTES }, head: { baselineBytes: 4_990_000, budgetBytes: BUDGET_BYTES } }).ok, true);
});

test('raising the baseline in the pull request needs a reason even when the build did not grow', () => {
    const head = { baselineBytes: 4_800_000, budgetBytes: BUDGET_BYTES };
    assert.equal(run(4_500_000, { head }).ok, false);
    assert.equal(run(4_500_000, { head, reason: REASON }).ok, true);
    // Lowering it is free.
    assert.equal(run(4_300_000, { head: { baselineBytes: 4_300_000, budgetBytes: BUDGET_BYTES } }).ok, true);
});

test('the base decides: a head file with a higher budget does not loosen the gate', () => {
    const head = { baselineBytes: 4_500_000, budgetBytes: 6_000_000 };
    const r = run(5_500_000, { head, reason: REASON });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget/);
});

test('a changed budget fails on its own', () => {
    const r = run(4_500_000, { head: { baselineBytes: 4_500_000, budgetBytes: 6_000_000 } });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget .* changed/);
});

test('no baseline on the base (the first pull request): the budget is checked, the growth is not', () => {
    const head = { baselineBytes: 4_525_585, budgetBytes: BUDGET_BYTES };
    const r = judge({ measured: 4_525_585, base: null, head, reason: null });
    assert.equal(r.ok, true, r.failures.join('|'));
    assert.match(r.notes.join('\n'), /no baseline on the base/);
    assert.equal(judge({ measured: 5_100_000, base: null, head, reason: null }).ok, false);
});

test('no baseline anywhere: it fails and says to create the file', () => {
    const r = judge({ measured: 4_000_000, base: null, head: null, reason: null });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /--update/);
});

test('the reason line: found, trimmed, and only when it says something', () => {
    assert.equal(readReason(`## Why\nbecause\n\nSize growth: ${REASON}\n`), REASON);
    assert.equal(readReason(`size growth:   ${REASON}  \r\n`), REASON);
    assert.equal(readReason('## Why\nno line here'), null);
    assert.equal(readReason('Size growth:'), null);
    assert.equal(readReason('Size growth: ok'), null, 'too short to be a reason');
    assert.equal(readReason('Size growth: <why the wasm grew, at least a sentence>'), null, 'the template placeholder is not a reason');
    assert.equal(readReason(`<!-- Size growth: ${REASON} -->`), null, 'a comment of the template does not count');
    assert.equal(readReason(`<!--\nSize growth: ${REASON}\n-->`), null, 'a multi-line comment does not count');
    assert.equal(readReason(`text Size growth: ${REASON}`), null, 'it must start its line');
    assert.equal(readReason(undefined), null);
});
