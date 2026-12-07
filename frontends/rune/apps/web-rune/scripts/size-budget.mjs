// The wasm size check of the Rune web app (E8.4.4, first box): measures the gzip size of the wasm that build.sh wrote and fails
// above the budget of 5.5 MB (5,500,000 bytes) or when it grew more than 5% over the baseline of the base branch, unless the
// pull request description has a line "Size growth: <why>". The rules are in size-budget-lib.mjs (unit tested); this file reads
// the build, `size-budget.json` and the pull request text.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/size-budget.mjs [options]     (just web-rune-size)
//     --dir DIR          the build folder (default apps/web-rune/.web); the file measured is DIR/app_bg.wasm
//     --base-ref REF     a git ref whose copy of size-budget.json is the base (a pull request: its base commit). Without it only
//                        the budget is checked, and the output says that the growth was not
//     --body-file FILE   the pull request description, for the reason line; the PR_BODY environment variable is the other way
//     --update           write the measured size into size-budget.json as the new baseline (after an accepted size), and stop
//     --measured BYTES   use this size and do not read a build (for a dry run of the rules)
// Exit 0 when the check passes, 1 when it fails, 2 on a usage error (an unknown flag, a flag with no value or an empty one: a
// typo never turns the check off). Nothing here needs the network or a browser.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BUDGET_BYTES, gzipBytes, judge, parseArgs, readReason } from './size-budget-lib.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const app = join(here, '..');
const repo = join(app, '../../../..');
const budgetFile = join(app, 'size-budget.json');
const usage = (message) => {
    console.error(`size-budget: ${message}`);
    process.exit(2);
};
const parsed = parseArgs(process.argv.slice(2));
if (parsed.error) usage(parsed.error);
const flag = (name) => parsed.options.flags.has(name);
const arg = (name, fallback) => (parsed.options.values.has(name) ? parsed.options.values.get(name) : fallback);

const parse = (text, where) => {
    let data;
    try {
        data = JSON.parse(text);
    } catch (e) {
        usage(`${where} is not JSON: ${e.message}`);
    }
    if (!Number.isInteger(data.baselineBytes) || !Number.isInteger(data.budgetBytes) || data.baselineBytes <= 0 || data.budgetBytes <= 0) {
        usage(`${where} needs positive whole numbers baselineBytes and budgetBytes`);
    }
    return data;
};
const readHead = () => {
    try {
        return parse(readFileSync(budgetFile, 'utf8'), budgetFile);
    } catch (e) {
        if (e.code === 'ENOENT') return null;
        throw e;
    }
};
const git = (...gitArgs) => execFileSync('git', gitArgs, { cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
const readBase = (ref) => {
    try {
        git('rev-parse', '--verify', '--quiet', `${ref}^{commit}`);
    } catch {
        usage(`--base-ref ${ref} does not resolve to a commit (a shallow checkout needs fetch-depth 0)`);
    }
    try {
        return parse(git('show', `${ref}:${relative(repo, budgetFile)}`), `${ref}:${relative(repo, budgetFile)}`);
    } catch (e) {
        if (/exists on disk, but not in|does not exist|path .* in/.test(String(e.stderr))) return null;
        throw e;
    }
};

const measuredArg = arg('--measured', null);
let measured;
if (measuredArg !== null) {
    measured = Number(measuredArg);
    if (!Number.isInteger(measured) || measured <= 0) usage('--measured needs a whole number of bytes');
} else {
    const wasm = join(arg('--dir', join(app, '.web')), 'app_bg.wasm');
    try {
        measured = gzipBytes(readFileSync(wasm));
    } catch (e) {
        usage(`cannot read ${wasm} (${e.code}): run apps/web-rune/build.sh first`);
    }
}

const head = readHead();
if (flag('--update')) {
    const next = { ...(head ?? { budgetBytes: BUDGET_BYTES }), baselineBytes: measured };
    writeFileSync(budgetFile, `${JSON.stringify(next, null, 2)}\n`);
    console.log(`size-budget: baseline is now ${measured} bytes in ${relative(repo, budgetFile)}`);
    process.exit(0);
}

const baseRef = arg('--base-ref', null);
const base = baseRef ? readBase(baseRef) : null;
const bodyFile = arg('--body-file', null);
const body = bodyFile ? readFileSync(bodyFile, 'utf8') : process.env.PR_BODY;
const result = judge({ measured, base, head, reason: readReason(body) });

const lines = [
    `size-budget: app_bg.wasm gzip level 9 (node zlib): ${measured} bytes`,
    ...result.notes.map((n) => `  ${n}`),
    ...result.failures.map((f) => `FAIL ${f}`),
    result.ok ? 'size-budget: ok' : 'size-budget: failed',
];
console.log(lines.join('\n'));
if (process.env.GITHUB_ACTIONS) for (const f of result.failures) console.log(`::error::${f}`);
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Rune wasm size\n\n${lines.map((l) => `- ${l.trim()}`).join('\n')}\n`);
process.exit(result.ok ? 0 : 1);
