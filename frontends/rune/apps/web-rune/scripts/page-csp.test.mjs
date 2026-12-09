// The pages of the Rune web build are served by `meldframe-server` under the editor's Content-Security-Policy
// (`crates/integrations/meldframe-http-web`, `CSP`: `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; ...`, no
// `style-src`, so styles fall back to `default-src 'self'`). Under it a page may have no inline script, no inline event handler,
// no `<style>` element, no `style` attribute and no `javascript:` URL: each is refused by the browser, and the page then does not
// start. Every .html file of `web/` is read here, so a new page or a new inline piece fails before a browser sees it.
// Run: `node --test frontends/rune/apps/web-rune/scripts/page-csp.test.mjs`. The page under the real policy in a browser is
// `scripts/csp-page.mjs`.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, test } from 'node:test';

const here = dirname(fileURLToPath(import.meta.url));
const web = join(here, '..', 'web');
const headers = join(here, '..', '..', '..', '..', '..', 'crates', 'integrations', 'meldframe-http-web', 'src', 'headers.rs');

/** What the policy refuses in `html`, one sentence for each; an empty list is a page the policy lets run. Comments are left out. */
export function refusedBy(html) {
    const text = html.replace(/<!--[\s\S]*?-->/g, '');
    const found = [];
    for (const m of text.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)) {
        if (!/\bsrc\s*=/i.test(m[1])) found.push('an inline script');
        else if (m[2].trim() !== '') found.push('a script with a src and a body');
    }
    // A script or a sheet from another origin is refused by `script-src 'self'` and `default-src 'self'`; a link to follow is not a load.
    if (/<script\b[^>]*?\bsrc\s*=\s*["']?\s*(?:https?:)?\/\//i.test(text)) found.push('an off-origin script');
    if (/<link\b[^>]*?\bhref\s*=\s*["']?\s*(?:https?:)?\/\//i.test(text)) found.push('an off-origin link');
    if (/<style\b/i.test(text)) found.push('a style element');
    if (/<[a-z][^>]*\sstyle\s*=/i.test(text)) found.push('a style attribute');
    if (/<[a-z][^>]*\son[a-z]+\s*=/i.test(text)) found.push('an inline event handler');
    if (/\b(?:href|src|action|formaction)\s*=\s*["']?\s*javascript:/i.test(text)) found.push('a javascript: URL');
    if (/\bsrcdoc\s*=/i.test(text)) found.push('a srcdoc');
    return found;
}

describe('the finder', () => {
    test('sees each thing the policy refuses', () => {
        assert.deepEqual(refusedBy('<script type="module">x()</script>'), ['an inline script']);
        assert.deepEqual(refusedBy('<script>\n</script>'), ['an inline script']);
        assert.deepEqual(refusedBy('<script src="a.js">x()</script>'), ['a script with a src and a body']);
        assert.deepEqual(refusedBy('<style>a{}</style>'), ['a style element']);
        assert.deepEqual(refusedBy('<div style="margin:0">'), ['a style attribute']);
        assert.deepEqual(refusedBy('<body onload="go()">'), ['an inline event handler']);
        assert.deepEqual(refusedBy('<a href=" javascript:alert(1)">'), ['a javascript: URL']);
        assert.deepEqual(refusedBy('<iframe srcdoc="x">'), ['a srcdoc']);
        assert.deepEqual(refusedBy('<script type="module" src="https://cdn.example/a.js"></script>'), ['an off-origin script']);
        assert.deepEqual(refusedBy('<script src=//cdn.example/a.js></script>'), ['an off-origin script']);
        assert.deepEqual(refusedBy('<link rel="stylesheet" href="http://x.example/a.css">'), ['an off-origin link']);
        assert.deepEqual(refusedBy("<link href='//x.example/a.css' rel=stylesheet>"), ['an off-origin link']);
    });
    test('lets a page of files through, and leaves comments alone', () => {
        assert.deepEqual(refusedBy('<link rel="stylesheet" href="page.css"><script type="module" src="boot.js"></script>'), []);
        assert.deepEqual(refusedBy('<!-- <script>x()</script> <style></style> -->'), []);
        assert.deepEqual(refusedBy('<script src="./boot.js"></script><link rel="stylesheet" href="unsupported.css"><a href="https://example.org/">a link</a>'), []);
        assert.deepEqual(refusedBy('<p>the words style= and onclick= in text</p>'), []);
    });
});

describe('the pages of the web build', () => {
    const pages = readdirSync(web).filter((n) => n.endsWith('.html'));
    test('there are the page and the two refusal pages', () => {
        assert.deepEqual([...pages].sort(), ['index.html', 'unsupported-firefox.html', 'unsupported-mobile.html']);
    });
    for (const name of pages) {
        test(`${name} has nothing the policy refuses`, () => {
            assert.deepEqual(refusedBy(readFileSync(join(web, name), 'utf8')), []);
        });
    }
    test('index.html loads its boot code and its sheet from files beside it', () => {
        const html = readFileSync(join(web, 'index.html'), 'utf8');
        assert.match(html, /<script type="module" src="boot\.js"><\/script>/);
        assert.match(html, /<link rel="stylesheet" href="page\.css">/);
    });
});

describe('the policy these pages are held to', () => {
    test('is still the one without unsafe-inline for scripts or styles', () => {
        const csp = readFileSync(headers, 'utf8').match(/default-src 'self'[^"]*/)?.[0];
        assert.ok(csp, 'the policy text is in headers.rs');
        assert.ok(!csp.includes("'unsafe-inline'"), csp);
        assert.ok(!/style-src/.test(csp), 'a style-src would change what the page may carry: read this test again');
    });
});
