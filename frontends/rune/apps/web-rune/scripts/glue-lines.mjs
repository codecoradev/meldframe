// Counts the lines of JavaScript glue of the Rune web app's browser I/O (E8.4.2): the code of every .js and .mjs file under
// `crates/os/meldframe-browser-io`, with blank lines and comments left out. The box of E8.4.2 asks for under 40: the total must be
// less than `GLUE_LIMIT`. What is counted is the glue written for the bridge; the page's own scripts (`web/support.js` and the
// boot code of the page, `web/boot.js`) and what wasm-bindgen generates (`app.js`) are not, and the page's support check is E8.4.3's.
//
// This is an honesty aid, not a proof. It counts lines of code, so it keeps a line from standing for more than it is: a line over
// `LINE_WIDTH` characters of code counts as one line for each 100 of them. It does not try to read JavaScript fully, so it fails
// closed: a file with a slash in code (a regular expression or a division: the first can hide what follows as a comment) or a
// template literal with a hole (`${`) is refused, not counted. It cannot see glue that is not in a .js file, so it also fails
// on `inline_js`, a `Function` built from a string and `eval` in the Rust files it is given, and on a `module = "..."` that is
// not a file of the crate. What it cannot know: code generated at run time from a string built in pieces, or glue in a file of
// another extension. A reviewer reads the diff of the crate's `js/` folder.
//
//   node scripts/glue-lines.mjs        prints the count of each file and the total, exits 1 over the limit or on a problem
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

export const GLUE_LIMIT = 40;
/** A line of code this wide or less is one line; wider, one line for each 100 characters. */
export const LINE_WIDTH = 100;
const SKIP = new Set(['target', 'node_modules', '.git']);

/** The number of lines of `text` that hold code (see above); throws, with `cannot count`, on what it cannot read safely. */
export function countLines(text) {
    let count = 0;
    let inBlock = false;
    for (const line of text.split('\n')) {
        let code = '';
        let quote = null;
        for (let i = 0; i < line.length; i += 1) {
            const c = line[i];
            const next = line[i + 1];
            if (inBlock) {
                if (c === '*' && next === '/') (inBlock = false), (i += 1);
            } else if (quote) {
                code += c;
                if (c === '\\') (code += next ?? ''), (i += 1);
                else if (quote === '`' && c === '$' && next === '{') throw new Error('cannot count: a template literal with a hole (${)');
                else if (c === quote) quote = null;
            } else if (c === '/' && next === '/') {
                break;
            } else if (c === '/' && next === '*') {
                (inBlock = true), (i += 1);
            } else if (c === '/') {
                throw new Error('cannot count: a slash in code (a regular expression or a division)');
            } else {
                if (c === '"' || c === "'" || c === '`') quote = c;
                code += c;
            }
        }
        if (code.trim() !== '') count += Math.ceil(code.trimEnd().length / LINE_WIDTH);
    }
    return count;
}

function walk(root, wanted) {
    const out = [];
    for (const entry of readdirSync(root, { withFileTypes: true })) {
        const path = join(root, entry.name);
        if (entry.isDirectory()) {
            if (!SKIP.has(entry.name)) out.push(...walk(path, wanted));
        } else if (wanted.test(entry.name)) out.push(path);
    }
    return out;
}

/** The .js and .mjs files under `root`, a build folder left out. */
export const glueFiles = (root) => walk(root, /\.m?js$/);

/** What in the Rust files of `dirs` is JavaScript the counter cannot see, or a module outside `crate`: one sentence each. */
function rustProblems(crate, dirs) {
    const problems = [];
    for (const dir of dirs) {
        for (const file of walk(dir, /\.rs$/)) {
            const text = readFileSync(file, 'utf8');
            const where = file.slice(dir.length + 1);
            if (/\binline_js\b/.test(text)) problems.push(`${where}: inline_js is glue the counter does not see`);
            if (/\bFunction::new\w*|\beval\s*\(/.test(text)) problems.push(`${where}: a Function built from a string, or eval, is glue the counter does not see`);
            for (const [, path] of text.matchAll(/\bmodule\s*=\s*"([^"]*)"/g)) {
                const inside = path.startsWith('/') ? normalize(join(crate, path)) : null;
                if (!inside || !inside.startsWith(crate + sep) || !/\.m?js$/.test(inside) || !existsSync(inside)) {
                    problems.push(`${where}: module = "${path}" is not a .js file of the crate, which the counter counts`);
                }
            }
        }
    }
    return problems;
}

/**
 * The lines of code of each file under `root`, their total, whether the total is under the limit and nothing was a problem, and the
 * problems. The Rust files under `root` and under `rustDirs` are searched for glue the counter cannot see.
 */
export function report(root, rustDirs = []) {
    const files = glueFiles(root);
    const problems = [];
    let total = 0;
    for (const f of files) {
        try {
            total += countLines(readFileSync(f, 'utf8'));
        } catch (error) {
            problems.push(`${f.slice(root.length + 1)}: ${error.message}`);
        }
    }
    problems.push(...rustProblems(root, [root, ...rustDirs]));
    return { total, ok: total < GLUE_LIMIT && problems.length === 0, files, problems };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const here = dirname(fileURLToPath(import.meta.url));
    const root = join(here, '..', '..', '..', 'crates', 'os', 'meldframe-browser-io');
    const { total, ok, files, problems } = report(root, [join(here, '..', 'src')]);
    for (const f of files) {
        try {
            console.log(`${countLines(readFileSync(f, 'utf8'))}\t${f.slice(root.length + 1)}`);
        } catch {
            console.log(`?\t${f.slice(root.length + 1)}`);
        }
    }
    for (const problem of problems) console.log(`problem: ${problem}`);
    console.log(`glue-lines: ${total} lines of code, the limit is under ${GLUE_LIMIT}: ${ok ? 'ok' : 'FAIL'}`);
    process.exit(ok ? 0 : 1);
}
