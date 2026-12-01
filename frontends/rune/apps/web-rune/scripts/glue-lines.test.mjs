// Tests of the counter of JavaScript glue (E8.4.2): what a line of code is, which files are counted, and that the glue of the
// browser's own I/O stays under the limit. Run: `node --test scripts/glue-lines.test.mjs`.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, test } from 'node:test';
import { GLUE_LIMIT, countLines, glueFiles, report } from './glue-lines.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const CRATE = join(here, '..', '..', '..', 'crates', 'os', 'meldframe-browser-io');

describe('a line of code', () => {
    test('is not a blank line or a comment', () => {
        assert.equal(countLines(''), 0);
        assert.equal(countLines('\n\n  \n'), 0);
        assert.equal(countLines('// one\n  // two\n'), 0);
        assert.equal(countLines('/* a */\n/*\n b\n c\n*/\n'), 0);
        assert.equal(countLines('const a = 1;\n\n// c\nconst b = 2;\n'), 2);
    });

    test('is one when code and a comment share the line, in either order', () => {
        assert.equal(countLines('const a = 1; // why\n'), 1);
        assert.equal(countLines('/* x */ const a = 1;\n'), 1);
        assert.equal(countLines('/* x\n y */ const a = 1;\n'), 1);
        assert.equal(countLines('const a = 1; /* x\n y */\nconst b = 2;\n'), 2);
    });

    test('is not made a comment by a slash in a string or a regular expression', () => {
        assert.equal(countLines("const u = 'http://x';\n"), 1);
        assert.equal(countLines('const u = "// not a comment";\n'), 1);
        assert.equal(countLines('const u = `a // b`;\n'), 1);
        assert.equal(countLines("const s = 'it\\'s // here';\n"), 1);
        // A `/*` in a string opens no block that would hide the lines after it.
        assert.equal(countLines("const a = '/*';\nconst b = 2;\nconst c = 3;\n"), 3);
    });
});

describe('the files', () => {
    test('every .js and .mjs file under the crate counts, whatever its folder, and a build folder does not', () => {
        const root = mkdtempSync(join(tmpdir(), 'glue-'));
        mkdirSync(join(root, 'js', 'deep'), { recursive: true });
        mkdirSync(join(root, 'target'));
        mkdirSync(join(root, 'node_modules'));
        for (const f of ['js/a.js', 'js/deep/b.mjs', 'c.js']) writeFileSync(join(root, f), 'const x = 1;\n');
        for (const f of ['target/d.js', 'node_modules/e.js', 'js/notes.md']) writeFileSync(join(root, f), 'const x = 1;\n');
        assert.deepEqual(glueFiles(root).map((f) => f.slice(root.length + 1)).sort(), ['c.js', 'js/a.js', 'js/deep/b.mjs']);
    });

    test('are summed, and the report fails over the limit and not at it', () => {
        const root = mkdtempSync(join(tmpdir(), 'glue-'));
        writeFileSync(join(root, 'a.js'), 'x;\n'.repeat(GLUE_LIMIT - 2));
        writeFileSync(join(root, 'b.js'), 'y;\n');
        assert.deepEqual(report(root), { total: GLUE_LIMIT - 1, ok: true, files: report(root).files });
        writeFileSync(join(root, 'c.js'), 'z;\n');
        assert.equal(report(root).ok, false);
        assert.equal(report(root).total, GLUE_LIMIT);
    });
});

describe('the glue of the browser I/O crate', () => {
    test('has code, and under 40 lines of it, in all the files of the crate', () => {
        const { total, ok, files } = report(CRATE);
        assert.ok(files.length >= 1, 'the counter found the glue');
        assert.ok(total > 0);
        assert.ok(ok, `${total} lines of code in ${files.join(', ')}; the limit is under ${GLUE_LIMIT}`);
        assert.equal(GLUE_LIMIT, 40);
    });
});
