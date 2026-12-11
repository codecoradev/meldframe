// MELDFRAME_WEB_LIVE_DEFAULT=1 of build.sh (the image of the server sets it): `/` opens the live file behind the sign-in gate instead
// of the standalone scene file. `scripts/live-default.py` rewrites the one line of the copied boot.js that decides it, and must stop
// when that line is not there exactly once, so an edit of `web/boot.js` cannot drop the default without the build failing.
// Run: `node --test frontends/rune/apps/web-rune/scripts/live-default.test.mjs` (needs python3, no browser, no build).
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, describe, test } from 'node:test';

const here = dirname(fileURLToPath(import.meta.url));
const script = join(here, 'live-default.py');
const boot = readFileSync(join(here, '..', 'web', 'boot.js'), 'utf8');
const work = mkdtempSync(join(tmpdir(), 'live-default-'));
after(() => rmSync(work, { recursive: true, force: true }));

/** Runs the script over a file holding `text`; the status, the standard error and the file as it is after come back. */
function run(text, name = 'boot.js') {
    const file = join(work, name);
    writeFileSync(file, text);
    const r = spawnSync('python3', ['-I', script, file], { encoding: 'utf8' });
    return { status: r.status, stderr: r.stderr, after: readFileSync(file, 'utf8') };
}

describe('the rewrite of the live check', () => {
    test('the real boot.js has the line, and the copy then opens the live file unless the query says live=0', () => {
        const r = run(boot);
        assert.equal(r.status, 0, r.stderr);
        assert.ok(r.after.includes("const live = params.get('live') !== '0';"));
        assert.ok(!r.after.includes("params.get('live') === '1'"));
        // Nothing else of the page changed: the two texts differ in that one line.
        const was = boot.split('\n');
        const now = r.after.split('\n');
        assert.equal(was.length, now.length);
        assert.equal(was.filter((line, i) => line !== now[i]).length, 1);
    });

    test('the page of the scene is untouched in the source: the check stays `=== 1` there', () => {
        assert.ok(boot.includes("const live = params.get('live') === '1';"));
    });

    test('a boot.js without the line stops the build with a message that names it', () => {
        const without = boot.replace("const live = params.get('live') === '1';", "const live = params.has('live');");
        const r = run(without);
        assert.equal(r.status, 1);
        assert.match(r.stderr, /expected the line .* once, found it 0 times/);
        assert.equal(r.after, without, 'a failed rewrite leaves the file as it was');
    });

    test('a boot.js with the line twice is as wrong as one with none', () => {
        const line = "const live = params.get('live') === '1';";
        const r = run(`${line}\n${line}\n`);
        assert.equal(r.status, 1);
        assert.match(r.stderr, /found it 2 times/);
        assert.equal(r.after, `${line}\n${line}\n`);
    });

    test('a file that is not there, and a call with no file, are errors', () => {
        assert.equal(spawnSync('python3', ['-I', script, join(work, 'absent.js')], { encoding: 'utf8' }).status, 1);
        assert.equal(spawnSync('python3', ['-I', script], { encoding: 'utf8' }).status, 2);
    });
});

describe('build.sh', () => {
    const build = readFileSync(join(here, '..', 'build.sh'), 'utf8');
    test('applies the rewrite to the copy only, on `1`, and refuses any other value', () => {
        assert.match(build, /MELDFRAME_WEB_LIVE_DEFAULT-/);
        assert.match(build, /1\) python3 "\$here\/scripts\/live-default\.py" "\$out\/boot\.js"/);
        assert.match(build, /\*\) echo "build\.sh: MELDFRAME_WEB_LIVE_DEFAULT is 1 or unset" >&2; exit 2/);
        assert.ok(!build.includes('web/boot.js'), 'the source page is never the file that is rewritten');
    });
    test('the Dockerfile of the image sets it for the web stage, and nothing else sets it', () => {
        const docker = readFileSync(join(here, '..', '..', '..', '..', '..', 'Dockerfile'), 'utf8');
        assert.match(docker, /^ENV MELDFRAME_WEB_LIVE_DEFAULT=1$/m);
    });
});
