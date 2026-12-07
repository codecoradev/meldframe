// The pure part of the wasm size check of the Rune web app (E8.4.4, first box): what a measured size, the baseline of the base
// branch and the baseline in the pull request add up to. No file, git or network access here, so that the unit tests feed it fake
// sizes (size-budget.test.mjs); size-budget.mjs reads the build, the files and the pull request text.
import { gzipSync } from 'node:zlib';

/**
 * The budget of the box: 5.5 MB of gzip, with the app layer linked. It is read as 5,500,000 bytes (the decimal megabyte of
 * network speeds and download sizes). The epic's own number was 5.0 MB (5,000,000 bytes); the owner raised it to 5,500,000 on
 * 7 Dec 2026 (decision 57 in docs/decisions.md), because `develop` had grown past 5.0 MB with the grid model and the grid,
 * access and panel slices still to come. A pull request cannot move it (a changed budget fails the check on its own).
 */
export const BUDGET_BYTES = 5_500_000;
/** The growth a pull request may add to the baseline of its base without saying why, in percent. */
export const GROWTH_LIMIT_PERCENT = 5;
/** The shortest text that counts as a reason on a `Size growth:` line. */
export const REASON_MIN_CHARS = 20;

/** The gzip size, level 9, that `smoke.mjs` prints: the same zlib call, so the two numbers are one number. */
export function gzipBytes(buffer) {
    return gzipSync(buffer, { level: 9 }).length;
}

/**
 * The reason a pull request gives for a growth: the text of a line that starts with `Size growth:` in its description. Text in
 * an HTML comment does not count (the template's comments are not content, as in `scripts/ci/pr-body.sh`), a line that is only
 * the template's `<placeholder>` or shorter than REASON_MIN_CHARS is not a reason. Returns the trimmed reason or null.
 */
export function readReason(body) {
    if (typeof body !== 'string') return null;
    const text = body.replace(/\r/g, '').replace(/<!--[\s\S]*?-->/g, '');
    const match = /^[ \t]*size growth:[ \t]*(\S.*)$/im.exec(text);
    if (!match) return null;
    const reason = match[1].trim();
    if (reason.length < REASON_MIN_CHARS || /^<[^>]*>$/.test(reason)) return null;
    return reason;
}

// Four decimals: at the edge of the limit a failing +1 byte must not print as "5.00%".
const percent = (n) => `${n.toFixed(4)}%`;

const VALUE_FLAGS = ['--dir', '--base-ref', '--body-file', '--measured'];
const BOOLEAN_FLAGS = ['--update'];

/**
 * Read the command line strictly, so that a typo cannot turn a check off: an unknown flag, a value flag with no value or an
 * empty one, and a stray word all return `{ error }` (the caller exits 2). Returns `{ options }` with a Map of the value flags
 * given and a Set of the boolean flags.
 */
export function parseArgs(argv) {
    const values = new Map();
    const flags = new Set();
    for (let i = 0; i < argv.length; i += 1) {
        const a = argv[i];
        if (BOOLEAN_FLAGS.includes(a)) flags.add(a);
        else if (VALUE_FLAGS.includes(a)) {
            const v = argv[i + 1];
            if (v === undefined || v === '' || VALUE_FLAGS.includes(v) || BOOLEAN_FLAGS.includes(v)) return { error: `${a} needs a value` };
            values.set(a, v);
            i += 1;
        } else return { error: `unknown argument ${JSON.stringify(a)} (flags: ${[...VALUE_FLAGS, ...BOOLEAN_FLAGS].join(', ')})` };
    }
    return { options: { values, flags } };
}

/**
 * Judge one measurement.
 * - `measured`: gzip bytes of the build under test.
 * - `base`: `{ baselineBytes, budgetBytes }` read from the base branch of the pull request, or null when the base has no such
 *   file (the first pull request that adds it).
 * - `head`: the same fields from the file in the pull request's own tree, or null.
 * - `reason`: the result of readReason on the pull request description (null when there is none).
 * The base decides, so that a pull request cannot loosen the gate it is judged by: the budget and the baseline of the growth
 * check come from the base when it has them. Returns `{ ok, failures, notes, growthPercent }`; `growthPercent` is null when
 * there is no baseline to compare with.
 */
export function judge({ measured, base, head, reason }) {
    const failures = [];
    const notes = [];
    const source = base ?? head;
    if (!source) {
        failures.push('there is no size-budget.json on the base or in the pull request: create it with `node scripts/size-budget.mjs --update` after a build');
        return { ok: false, failures, notes, growthPercent: null };
    }
    const budget = source.budgetBytes;
    notes.push(`measured ${measured} bytes gzip; budget ${budget} bytes`);

    if (base && head && head.budgetBytes !== base.budgetBytes) {
        failures.push(`the budget in the pull request (${head.budgetBytes}) is not the budget of the base (${base.budgetBytes}): the budget changed, and the base's one is used. The budget is the number of E8.4.4 in docs/epics.md (5.5 MB since decision 57), and moving it is the owner's decision, which a Size growth line does not make.`);
    }
    if (measured > budget) {
        failures.push(`the wasm is ${measured} bytes gzip, over the budget of ${budget}. The budget has no escape: a reason cannot excuse it.`);
    }

    let growthPercent = null;
    let needsReason = false;
    if (base) {
        growthPercent = ((measured - base.baselineBytes) / base.baselineBytes) * 100;
        notes.push(`baseline of the base ${base.baselineBytes} bytes; change ${percent(growthPercent)}`);
        // Integer arithmetic at the edge: exactly 5% passes, a byte more fails.
        if (measured * 100 > base.baselineBytes * (100 + GROWTH_LIMIT_PERCENT)) {
            needsReason = true;
            failures.push(`the wasm grew ${percent(growthPercent)} over the baseline of the base (${base.baselineBytes} to ${measured} bytes), more than ${GROWTH_LIMIT_PERCENT}%: the pull request description needs a line that starts with "Size growth:" and gives the reason (at least ${REASON_MIN_CHARS} characters, on that one line: a list item, bold text or a reason wrapped onto the next line does not count).`);
        }
        if (head && head.baselineBytes > base.baselineBytes) {
            needsReason = true;
            failures.push(`the baseline in the pull request (${head.baselineBytes}) is higher than the one of the base (${base.baselineBytes}): raising it needs a line that starts with "Size growth:" and gives the reason in the description (a list item, bold text or a wrapped line does not count), so that the baseline cannot creep up.`);
        }
    } else {
        notes.push('no baseline on the base: the growth is not checked (the first pull request that adds size-budget.json)');
    }

    if (needsReason && reason) {
        // The reason answers the growth failures only: drop them, keep the note, and keep every other failure.
        const kept = failures.filter((f) => !/Size growth:/.test(f));
        failures.length = 0;
        failures.push(...kept);
        notes.push(`the pull request says why: "${reason}"`);
    }
    return { ok: failures.length === 0, failures, notes, growthPercent };
}
