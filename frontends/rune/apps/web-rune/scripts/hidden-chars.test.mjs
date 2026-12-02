// A hidden character in the source of the Rune web app's scripts, page files and browser I/O crate: a right-to-left override or a
// zero-width space in a string reads as something else than it is. The hostile text the checks use is written with `\u{...}`
// escapes, and this test fails on a literal control, format or line-separator character (a newline and a tab are the only ones
// allowed). Run: `node --test scripts/hidden-chars.test.mjs`.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, test } from 'node:test';

const here = dirname(fileURLToPath(import.meta.url));
const rune = join(here, '..', '..', '..');
const HIDDEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u;
const SOURCE = /\.(mjs|js|html|css|rs|toml)$/;

function files(dir) {
    const out = [];
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) {
            if (!['target', 'node_modules', '.web', 'snippets'].includes(entry.name)) out.push(...files(path));
        } else if (SOURCE.test(entry.name)) out.push(path);
    }
    return out;
}

/** The hidden characters of `text` as `line:column U+XXXX`, newline and tab allowed. */
export function hiddenIn(text) {
    const found = [];
    text.split('\n').forEach((line, i) => {
        let column = 0;
        for (const c of line) {
            column += 1;
            if (c !== '\t' && c !== '\r' && HIDDEN.test(c)) found.push(`${i + 1}:${column} U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}`);
        }
    });
    return found;
}

describe('the finder', () => {
    test('sees a right-to-left override, a zero-width space, a control character and a line separator, and not a newline or a tab', () => {
        assert.deepEqual(hiddenIn('a\u202eb\n\tc\u200bd\u0007\u2028'), ['1:2 U+202E', '2:3 U+200B', '2:5 U+0007', '2:6 U+2028']);
        assert.deepEqual(hiddenIn('plain ✓ text\n\tindented\n'), []);
    });
});

describe('the source', () => {
    test('has no hidden character, in the scripts, the page files, the glue or the Rust of the browser shell', () => {
        const roots = [here, join(here, '..', 'web'), join(here, '..', 'src'), join(rune, 'crates', 'os', 'meldframe-browser-io'), join(rune, 'apps', 'desktop', 'src')];
        const bad = [];
        for (const root of roots) {
            for (const file of files(root)) {
                const found = hiddenIn(readFileSync(file, 'utf8'));
                if (found.length) bad.push(`${file.slice(rune.length + 1)} ${found.join(', ')}`);
            }
        }
        assert.deepEqual(bad, [], 'write such text with an escape');
    });
});
