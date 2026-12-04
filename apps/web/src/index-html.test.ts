import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { STORAGE_KEY } from '@meldframe/web-tokens/theme';

const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
// The theme script is a file of its own (public/theme-init.js), not inline: the editor is served under a policy whose script-src is
// 'self' (ADR-0022, slice 13b), and an inline script would be blocked.
const scriptFile = readFileSync(new URL('../public/theme-init.js', import.meta.url), 'utf8');

/** Runs the script of public/theme-init.js against a fake page. */
function run(localStorage: { getItem(k: string): string | null }) {
  const documentElement = { dataset: {} as Record<string, string> };
  new Function('localStorage', 'document', scriptFile)(localStorage, { documentElement });
  return documentElement.dataset.theme;
}

describe('the theme script of index.html (applies the stored theme before first paint)', () => {
  it('reads the same key as the app', () => {
    expect(scriptFile).toContain(`'${STORAGE_KEY}'`);
  });
  it('applies a stored theme', () => {
    expect(run({ getItem: () => 'light' })).toBe('light');
    expect(run({ getItem: () => 'dark' })).toBe('dark');
  });
  it('ignores an unknown or missing value and a storage that throws', () => {
    expect(run({ getItem: () => 'purple' })).toBeUndefined();
    expect(run({ getItem: () => null })).toBeUndefined();
    expect(run({ getItem: () => { throw new Error('blocked'); } })).toBeUndefined();
  });
  it('leaves nothing behind in the global scope', () => {
    const before = Object.keys(globalThis);
    new Function('localStorage', 'document', scriptFile)({ getItem: () => 'dark' }, { documentElement: { dataset: {} } });
    expect(Object.keys(globalThis)).toEqual(before);
  });
  it('is the only script outside the module entry, and uses no prefers-color-scheme', () => {
    expect(html.match(/<script/g)?.length).toBe(2);
    expect(html).not.toContain('prefers-color-scheme');
    expect(html).toContain('<script src="/theme-init.js"></script>');
  });
  it('has no inline script and no inline event handler or style (the policy of ADR-0022 has no unsafe-inline for scripts)', () => {
    for (const m of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/g)) {
      expect(m[1] ?? '', 'every script has a src').toMatch(/\bsrc=/);
      expect((m[2] ?? '').trim(), 'and no body').toBe('');
    }
    expect(html).not.toMatch(/\son[a-z]+\s*=/i);
    expect(html).not.toMatch(/<style\b/i);
    expect(html).not.toMatch(/\sstyle\s*=/i);
  });
});
