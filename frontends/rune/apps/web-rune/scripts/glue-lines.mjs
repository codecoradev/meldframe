// Counts the lines of JavaScript glue of the Rune web app's browser I/O (E8.4.2): the code of every .js and .mjs file under
// `crates/os/meldframe-browser-io`, with blank lines and comments left out. The box of E8.4.2 asks for under 40: the total must be
// less than `GLUE_LIMIT`. What is counted is the glue written for the bridge; the page's own scripts (`web/support.js` and the
// inline script of `web/index.html`) and what wasm-bindgen generates (`app.js`) are not, and the page's support check is
// E8.4.3's.
//
//   node scripts/glue-lines.mjs        prints the count of each file and the total, exits 1 over the limit
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const GLUE_LIMIT = 40;
const SKIP = new Set(['target', 'node_modules', '.git']);

/** The number of lines of `text` that hold code: not blank, not only a comment (a comment that shares a line with code leaves the line). */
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
                else if (c === quote) quote = null;
            } else if (c === '/' && next === '/') {
                break;
            } else if (c === '/' && next === '*') {
                (inBlock = true), (i += 1);
            } else {
                if (c === '"' || c === "'" || c === '`') quote = c;
                code += c;
            }
        }
        if (code.trim() !== '') count += 1;
    }
    return count;
}

/** The .js and .mjs files under `root`, a build folder left out. */
export function glueFiles(root) {
    const out = [];
    for (const entry of readdirSync(root, { withFileTypes: true })) {
        const path = join(root, entry.name);
        if (entry.isDirectory()) {
            if (!SKIP.has(entry.name)) out.push(...glueFiles(path));
        } else if (/\.m?js$/.test(entry.name)) out.push(path);
    }
    return out;
}

/** The lines of code of each file under `root`, their total, and whether the total is under the limit. */
export function report(root) {
    const files = glueFiles(root);
    const total = files.reduce((sum, f) => sum + countLines(readFileSync(f, 'utf8')), 0);
    return { total, ok: total < GLUE_LIMIT, files };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const here = dirname(fileURLToPath(import.meta.url));
    const root = join(here, '..', '..', '..', 'crates', 'os', 'meldframe-browser-io');
    const { total, ok, files } = report(root);
    for (const f of files) console.log(`${countLines(readFileSync(f, 'utf8'))}\t${f.slice(root.length + 1)}`);
    console.log(`glue-lines: ${total} lines of code, the limit is under ${GLUE_LIMIT}: ${ok ? 'ok' : 'FAIL'}`);
    process.exit(ok ? 0 : 1);
}
