// Unit tests of the pure part of the wasm size check (E8.4.4, first box): the comparison and the reading of the reason line.
//   node --test frontends/rune/apps/web-rune/scripts/size-budget.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { spawnSync } from 'node:child_process';
import { gzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { BUDGET_BYTES, REASON_MIN_CHARS, gzipBytes, judge, parseArgs, readReason } from './size-budget-lib.mjs';

const BASE = { baselineBytes: 5_000_000, budgetBytes: BUDGET_BYTES };
const REASON = 'the app layer now links the variables panel';
const run = (measured, over = {}) => judge({ measured, base: BASE, head: BASE, reason: null, ...over });

test('the budget is 5,500,000 bytes: the owner raised it from 5,000,000 on 7 Dec 2026', () => {
    assert.equal(BUDGET_BYTES, 5_500_000);
    // The old budget is no longer a limit: a wasm just over it passes, one just over the new budget does not.
    const near = { baselineBytes: 5_400_000, budgetBytes: BUDGET_BYTES };
    assert.equal(run(5_000_001, { base: near, head: near }).ok, true);
    assert.equal(run(5_500_000, { base: near, head: near }).ok, true);
    assert.equal(run(5_500_001, { base: near, head: near }).ok, false);
});

test('no growth and a shrink pass, with no reason', () => {
    assert.equal(run(5_000_000).ok, true);
    assert.equal(run(4_000_000).ok, true);
});

test('growth of 4.9% passes without a reason', () => {
    const r = run(5_245_000); // +4.9%
    assert.equal(r.ok, true, r.failures.join('|'));
    assert.ok(Math.abs(r.growthPercent - 4.9) < 0.001);
});

test('growth of exactly 5% passes, one byte over fails', () => {
    assert.equal(run(5_250_000).ok, true);
    const r = run(5_250_001);
    assert.equal(r.ok, false);
    assert.match(r.failures[0], /5%/);
});

test('growth of 5.1% fails without a reason and passes with one', () => {
    const bare = run(5_255_000); // +5.1%
    assert.equal(bare.ok, false);
    assert.match(bare.failures.join('\n'), /Size growth:/);
    const excused = run(5_255_000, { reason: REASON });
    assert.equal(excused.ok, true, excused.failures.join('|'));
    assert.match(excused.notes.join('\n'), /the pull request says why/);
});

test('over the budget fails even with a reason', () => {
    const near = { baselineBytes: 5_400_000, budgetBytes: BUDGET_BYTES };
    const r = run(5_500_001, { base: near, head: near, reason: REASON });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget/);
    assert.equal(run(5_500_000, { base: near, head: near }).ok, true);
});

test('raising the baseline in the pull request needs a reason even when the build did not grow', () => {
    const head = { baselineBytes: 5_300_000, budgetBytes: BUDGET_BYTES };
    assert.equal(run(5_000_000, { head }).ok, false);
    assert.equal(run(5_000_000, { head, reason: REASON }).ok, true);
    // Lowering it is free.
    assert.equal(run(4_800_000, { head: { baselineBytes: 4_800_000, budgetBytes: BUDGET_BYTES } }).ok, true);
});

test('the base decides: a head file with a higher budget does not loosen the gate', () => {
    const head = { baselineBytes: 5_000_000, budgetBytes: 6_000_000 };
    const r = run(5_500_001, { head, reason: REASON });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget/);
});

test('a changed budget fails on its own', () => {
    const r = run(5_000_000, { head: { baselineBytes: 5_000_000, budgetBytes: 6_000_000 } });
    assert.equal(r.ok, false);
    assert.match(r.failures.join('\n'), /budget .* changed/);
});

test('no baseline on the base (the first pull request): the budget is checked, the growth is not', () => {
    const head = { baselineBytes: 5_005_000, budgetBytes: BUDGET_BYTES };
    const r = judge({ measured: 5_005_000, base: null, head, reason: null });
    assert.equal(r.ok, true, r.failures.join('|'));
    assert.match(r.notes.join('\n'), /no baseline on the base/);
    assert.equal(judge({ measured: 5_600_000, base: null, head, reason: null }).ok, false);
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

test('the reason must be REASON_MIN_CHARS (20) characters: 19 fails, 20 and 21 pass', () => {
    assert.equal(REASON_MIN_CHARS, 20);
    for (const [n, ok] of [[19, false], [20, true], [21, true]]) {
        const reason = 'x'.repeat(n);
        assert.equal(readReason(`Size growth: ${reason}`), ok ? reason : null, `${n} characters`);
    }
});

test('gzipBytes is gzip level 9: smaller than level 1 on a fixture that tells them apart, and equal to the zlib call', () => {
    // Words drawn from a small table in a fixed pseudo-random order: level 9 finds matches that level 1 does not.
    let seed = 7;
    const words = Array.from({ length: 300 }, (_, i) => `w${(i * 2654435761) % 100000}`);
    const text = Array.from({ length: 20000 }, () => words[(seed = (seed * 1664525 + 1013904223) >>> 0) % words.length]).join(' ');
    const buf = Buffer.from(text);
    const nine = gzipSync(buf, { level: 9 }).length;
    assert.ok(nine < gzipSync(buf, { level: 1 }).length, 'the fixture must tell level 9 from level 1');
    assert.equal(gzipBytes(buf), nine);
});

test('which budget counts: the base when it has a file, the head only when the base has none', () => {
    const base = { baselineBytes: 5_400_000, budgetBytes: 5_500_000 };
    const lowerHead = { baselineBytes: 5_400_000, budgetBytes: 4_000_000 };
    const r = judge({ measured: 5_000_000, base, head: lowerHead, reason: null });
    assert.equal(r.ok, false, 'a changed budget fails on its own');
    assert.ok(!r.failures.some((f) => /over the budget/.test(f)), 'the head budget of 4,000,000 is not the one measured against');
    const loose = judge({ measured: 5_500_001, base, head: { ...base, budgetBytes: 9_000_000 }, reason: null });
    assert.match(loose.failures.join('\n'), /over the budget of 5500000/);
    const only = judge({ measured: 4_500_001, base: null, head: { baselineBytes: 4_000_000, budgetBytes: 4_500_000 }, reason: null });
    assert.match(only.failures.join('\n'), /over the budget of 4500000/, 'with no base file the head budget counts');
});

test('the percentage has four decimals: a failing byte over 5% does not print as a round 5.00%', () => {
    const r = judge({ measured: 5_250_001, base: BASE, head: BASE, reason: null });
    assert.match(r.failures[0], /5\.0000%/);
    assert.match(r.notes.join('\n'), /change 5\.0000%/);
});

test('the failure names the exact form of the reason line', () => {
    const r = judge({ measured: 5_300_000, base: BASE, head: BASE, reason: null });
    assert.match(r.failures[0], /starts with "Size growth:"/);
    assert.match(r.failures[0], /list item, bold text or a reason wrapped onto the next line does not count/);
});

test('parseArgs: known flags pass; an unknown flag, a missing or empty value and a stray word are errors', () => {
    const ok = parseArgs(['--base-ref', 'origin/develop', '--update', '--measured', '5']);
    assert.equal(ok.options.values.get('--base-ref'), 'origin/develop');
    assert.ok(ok.options.flags.has('--update'));
    assert.deepEqual(parseArgs([]).options.values.size, 0);
    for (const bad of [['--base-ref', ''], ['--base-ref'], ['--base-ref', '--update'], ['--bogus'], ['stray'], ['--dir'], ['--measured', '--dir', 'x']]) {
        assert.ok(parseArgs(bad).error, JSON.stringify(bad));
    }
});

test('the command exits 2, and says why, on a bad command line, so a typo cannot turn the check off', () => {
    const script = fileURLToPath(new URL('./size-budget.mjs', import.meta.url));
    for (const bad of [['--base-ref', ''], ['--base-ref'], ['--bogus'], ['--measured', '4500000', '--base-ref']]) {
        const r = spawnSync(process.execPath, [script, ...bad], { encoding: 'utf8' });
        assert.equal(r.status, 2, JSON.stringify(bad));
        assert.match(r.stderr, /^size-budget: /);
    }
});
