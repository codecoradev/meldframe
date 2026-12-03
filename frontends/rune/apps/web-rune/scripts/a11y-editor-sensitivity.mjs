// The sensitivity check of the editor accessibility script (E8.4.5): a script that cannot fail proves nothing. It runs
// `a11y-editor.mjs` twice with an expectation changed on purpose (`MELDFRAME_A11Y_MUTANT`, see that script): `stop` adds a control that
// is not on the page to the expected Tab stops, `mirror` adds one to the expected accessibility mirror. Each run must exit 1 with FAIL on the
// checks that read that expectation, and the first prints the FAIL lines it did not expect. It checks that the script reads what it says
// it reads; it does not check the page. About three minutes (two runs of the whole script).
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/a11y-editor-sensitivity.mjs [--dir DIR]
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { judgeMutant } from './a11y-lib.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const dirArgs = args.includes('--dir') ? ['--dir', args[args.indexOf('--dir') + 1]] : [];
const MUTANTS = {
    stop: ['the Tab stops with nothing selected', 'with a node selected the walk goes through the Properties panel'],
    mirror: ['the accessibility mirror is the two cards'],
};
let failed = 0;
for (const [mutant, mustFail] of Object.entries(MUTANTS)) {
    const run = spawnSync(process.execPath, [join(here, 'a11y-editor.mjs'), ...dirArgs], { env: { ...process.env, MELDFRAME_A11Y_MUTANT: mutant }, encoding: 'utf8', timeout: 300_000 });
    const verdict = judgeMutant(`${run.stdout}${run.stderr}`, run.status, mustFail);
    console.log(`${verdict.caught ? 'ok  ' : 'FAIL'} mutant ${mutant}: exit ${run.status}, ${verdict.failed} FAIL line(s)${verdict.missing.length ? `, did not fail: ${verdict.missing.join(' | ')}` : ''}${verdict.extra.length ? `; also failed: ${verdict.extra.map((l) => l.slice(0, 90)).join(' | ')}` : ''}`);
    if (!verdict.caught) failed += 1;
}
console.log(failed === 0 ? 'a11y-editor-sensitivity: ok, both mutants were caught' : `a11y-editor-sensitivity: ${failed} mutant(s) survived`);
process.exit(failed === 0 ? 0 : 1);
