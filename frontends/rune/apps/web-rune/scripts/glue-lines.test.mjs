// Tests of the counter of JavaScript glue (E8.4.2): what a line of code is, which files are counted, and that the glue of the
// browser's own I/O stays under the limit. Run: `node --test scripts/glue-lines.test.mjs`.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, test } from 'node:test';
import { GLUE_LIMIT, LINE_WIDTH, countLines, glueFiles, report } from './glue-lines.mjs';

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

describe('a line that is too wide', () => {
    test('counts as one line for each 100 characters of code, so that code cannot be packed into a few lines', () => {
        const line = (n) => `x${';'.repeat(n - 1)}\n`;
        assert.equal(LINE_WIDTH, 100);
        assert.equal(countLines(line(100)), 1);
        assert.equal(countLines(line(101)), 2);
        assert.equal(countLines(line(250)), 3);
        assert.equal(countLines(line(100) + line(101)), 3);
        // A long comment is not code, and a short line with a long comment after it is one line.
        assert.equal(countLines(`const a = 1; // ${'c'.repeat(300)}\n`), 1);
    });
});

describe('what the counter cannot read safely', () => {
    const cannot = (text, why) => assert.throws(() => countLines(text), /cannot count/, why);

    test('a slash in code is refused, because it may open a regular expression that hides what follows as a comment', () => {
        cannot('const r = /[/*]/;\n' + 'x;\n'.repeat(100), 'a regular expression with a comment opener in it');
        cannot('const r = /"/;\nconst s = "a";\n', 'a regular expression with a quote');
        cannot('const half = total / 2;\n', 'a division');
    });

    test('a template with a hole is refused, because the hole holds code that may hold more strings', () => {
        cannot('const s = `a ${b} c`;\n');
        assert.equal(countLines('const s = `plain`;\n'), 1);
    });

    test('a file the counter cannot read makes the report fail and says why', () => {
        const root = mkdtempSync(join(tmpdir(), 'glue-'));
        writeFileSync(join(root, 'a.js'), 'const r = /[/*]/;\n' + 'x;\n'.repeat(100));
        const out = report(root);
        assert.equal(out.ok, false);
        assert.match(out.problems.join(' '), /a\.js.*cannot count/);
    });
});

describe('JavaScript written in Rust', () => {
    const crate = (rs) => {
        const root = mkdtempSync(join(tmpdir(), 'glue-'));
        mkdirSync(join(root, 'js'));
        mkdirSync(join(root, 'src'));
        writeFileSync(join(root, 'js', 'io.js'), 'export const a = 1;\n');
        writeFileSync(join(root, 'src', 'web.rs'), rs);
        return root;
    };

    test('is refused: inline_js, a Function built from a string and eval are glue the counter does not see', () => {
        for (const rs of ['#[wasm_bindgen(inline_js = "export function f() { return 1 }")]\nextern "C" {}\n', 'let f = js_sys::Function::new_no_args("return 1");\n', 'let v = js_sys::eval("1");\n']) {
            const out = report(crate(rs));
            assert.equal(out.ok, false, rs);
            assert.match(out.problems.join(' '), /web\.rs/);
        }
    });

    test('a module of the crate is fine, and one outside it or that is not there is refused', () => {
        assert.equal(report(crate('#[wasm_bindgen(module = "/js/io.js")]\nextern "C" {}\n')).ok, true);
        for (const path of ['/js/missing.js', '../other/x.js', '/../x.js', 'js/io.js', 'https://x.example/a.js']) {
            const out = report(crate(`#[wasm_bindgen(module = "${path}")]\nextern "C" {}\n`));
            assert.equal(out.ok, false, path);
            assert.match(out.problems.join(' '), /module/);
        }
    });

    test('a module that is a file outside the crate is refused even when the file is there', () => {
        const root = crate('');
        writeFileSync(join(dirname(root), 'outside.js'), 'export const b = 2;\n');
        writeFileSync(join(root, 'src', 'web.rs'), '#[wasm_bindgen(module = "/../outside.js")]\nextern "C" {}\n');
        const out = report(root);
        assert.equal(out.ok, false);
        assert.match(out.problems.join(' '), /module/);
    });

    test('is looked for in the other folders the report is given too', () => {
        const root = crate('');
        const elsewhere = mkdtempSync(join(tmpdir(), 'glue-'));
        writeFileSync(join(elsewhere, 'live.rs'), '#[wasm_bindgen(inline_js = "x")]\n');
        assert.equal(report(root).ok, true);
        assert.equal(report(root, [elsewhere]).ok, false);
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
        assert.deepEqual({ ...report(root), files: 0 }, { total: GLUE_LIMIT - 1, ok: true, files: 0, problems: [] });
        writeFileSync(join(root, 'c.js'), 'z;\n');
        assert.equal(report(root).ok, false);
        assert.equal(report(root).total, GLUE_LIMIT);
    });
});

describe('the glue of the browser I/O crate', () => {
    test('has code, and under 40 lines of it, in all the files of the crate', () => {
        const { total, ok, files, problems } = report(CRATE, [join(here, '..', 'src')]);
        assert.deepEqual(problems, []);
        assert.ok(files.length >= 1, 'the counter found the glue');
        assert.ok(total > 0);
        assert.ok(ok, `${total} lines of code in ${files.join(', ')}; the limit is under ${GLUE_LIMIT}`);
        assert.equal(GLUE_LIMIT, 40);
    });
});
