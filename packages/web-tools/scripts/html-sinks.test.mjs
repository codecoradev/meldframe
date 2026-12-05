// The rule of html-sinks-lib.mjs on the tree, and on three fixtures that break it on purpose (so the rule is shown to fail). It runs with
// `npm test` (so with `npm run check` and the `checks (web)` job) and needs no step of its own. The allow-list names what is left, with its
// reason; an entry must equal its count, so entries only go down. Today it is empty.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { checkSinks, sinkLines } from './html-sinks-lib.mjs';
import { isProductSource } from './text-rules-lib.mjs';

const root = fileURLToPath(new URL('../../..', import.meta.url));
const SKIP = new Set(['node_modules', 'dist', '.wasm', 'target', 'rust']);

/** What is allowed today: nothing. Entries only go down. */
const ALLOW = [];

function* walk(dir) {
  for (const e of readdirSync(join(root, dir), { withFileTypes: true })) {
    const path = `${dir}/${e.name}`;
    if (e.isDirectory()) {
      if (!SKIP.has(e.name)) yield* walk(path);
    } else yield path;
  }
}
const tree = () => ['packages', 'apps/web'].flatMap((d) => [...walk(d)]).filter(isProductSource).map((path) => ({ path, text: readFileSync(join(root, path), 'utf8') }));
const fixture = (name) => readFileSync(new URL(`./fixtures/${name}.fixture`, import.meta.url), 'utf8');

describe('sinkLines', () => {
  it('finds the raw-HTML tag of Svelte, with or without space inside the brace', () => {
    expect(sinkLines('<div>{@html note}</div>')).toEqual([{ line: 1, name: 'the raw-HTML tag of Svelte' }]);
    expect(sinkLines('a\n<div>{ @html note }</div>').map((f) => f.line)).toEqual([2]);
    expect(sinkLines('{@html\n note}').map((f) => f.line)).toEqual([1]);
  });
  it('finds the other ways to turn a string into markup', () => {
    for (const bad of [
      '<div dangerouslySetInnerHTML={{ __html: s }} />',
      'el.innerHTML = s;',
      'el.innerHTML=s',
      'el .innerHTML += s;',
      'el.outerHTML = s;',
      "el['innerHTML'] = s;",
      'el["outerHTML"] += s;',
      "el.insertAdjacentHTML('afterbegin', s);",
      'document.write(s)',
      'document . writeln(s)',
    ]) {
      expect(sinkLines(bad), bad).toHaveLength(1);
    }
  });
  it('lets pass reading markup, comparing it, a name that only looks alike and the text sinks', () => {
    for (const ok of [
      'const copy = el.innerHTML;',
      'if (el.innerHTML == s) return;',
      'if (el.innerHTML === s) return;',
      'const f = () => el.innerHTML;',
      'el.textContent = s;',
      'el.setAttribute("aria-label", s);',
      'const html = "x"; html.length;',
      'writeHtml(s)',
      'document.writer(s)',
      'el.innerText = s;',
    ]) {
      expect(sinkLines(ok), ok).toEqual([]);
    }
  });
  it('counts a comment too: it should name the tag in words', () => {
    expect(sinkLines('// never use {@html here')).toHaveLength(1);
    expect(sinkLines('<!-- {@html x} -->')).toHaveLength(1);
  });
});

describe('checkSinks', () => {
  const file = (path, text) => ({ path, text });
  it('fails a use in a package, naming the file, the line and the sink', () => {
    const problems = checkSinks([file('packages/web-panels/src/A.svelte', 'ok\n<p>{@html x}</p>')], []);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/packages\/web-panels\/src\/A\.svelte:2: the raw-HTML tag of Svelte/);
  });
  it('passes a clean file, and an allowed file at its count', () => {
    expect(checkSinks([file('packages/web-a/src/a.ts', 'const x = 1;')], [])).toEqual([]);
    expect(checkSinks([file('packages/web-a/src/a.ts', 'el.innerHTML = x;')], [{ file: 'packages/web-a/src/a.ts', count: 1, reason: 'x' }])).toEqual([]);
  });
  it('fails an allowed file that has more lines than its entry says, or none: entries only go down', () => {
    const entry = [{ file: 'packages/web-a/src/a.ts', count: 1, reason: 'x' }];
    expect(checkSinks([file('packages/web-a/src/a.ts', 'el.innerHTML = x;\nel.outerHTML = y;')], entry)[0]).toMatch(/says 1 and the file has 2/);
    expect(checkSinks([file('packages/web-a/src/a.ts', 'clean')], entry)[0]).toMatch(/allowed but clean/);
    expect(checkSinks([], entry)[0]).toMatch(/allowed but clean/);
  });
});

describe('the fixtures that break the rule on purpose', () => {
  const as = (name, path) => checkSinks([{ path, text: fixture(name) }], []);
  it('a Svelte file with the raw-HTML tag fails once for each line that has it', () => {
    const problems = as('raw-html-svelte', 'packages/web-fixture/src/Note.svelte');
    expect(problems).toHaveLength(2);
    expect(problems.every((p) => p.includes('the raw-HTML tag of Svelte'))).toBe(true);
  });
  it('a React file with dangerouslySetInnerHTML fails', () => {
    const problems = as('raw-html-react', 'packages/web-fixture/src/react/Note.tsx');
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/Note\.tsx:3: React's dangerouslySetInnerHTML/);
  });
  it('a file that assigns to innerHTML, outerHTML, writes a document or inserts HTML fails for each, and reading does not', () => {
    const problems = as('raw-html-dom', 'apps/web/src/canvas/show.ts');
    expect(problems.map((p) => p.match(/:(\d+):/)[1])).toEqual(['3', '4', '5', '6', '7']);
  });
  it('a fixture is not product source, so the tree check never reads it', () => {
    expect(isProductSource('packages/web-tools/scripts/fixtures/raw-html-svelte.fixture')).toBe(false);
  });
});

describe('the web client', () => {
  it('reads every package that has view code, and the app', () => {
    const paths = tree().map((f) => f.path);
    expect(paths.some((p) => p.endsWith('.svelte') && p.startsWith('packages/'))).toBe(true);
    expect(paths.some((p) => p.endsWith('.tsx') && p.startsWith('packages/'))).toBe(true);
    expect(paths.some((p) => p.startsWith('apps/web/src/') && p.endsWith('.svelte'))).toBe(true);
    // A package with a .svelte or .tsx file under src/ that the walk missed would be unguarded: every such package is in the set.
    const packages = readdirSync(join(root, 'packages')).filter((d) => d.startsWith('web-') && d !== 'web-tools');
    for (const pkg of packages) {
      const views = [...walk(`packages/${pkg}`)].filter((p) => /\/src\/.*\.(?:svelte|tsx)$/.test(p) && !/\.test\./.test(p));
      for (const view of views) expect(paths, view).toContain(view);
    }
  });
  it('has no raw-HTML tag, no dangerouslySetInnerHTML and no assignment of markup in any package, but the ones allowed', () => {
    expect(tree().length).toBeGreaterThan(0);
    expect(checkSinks(tree(), ALLOW)).toEqual([]);
  });
});
