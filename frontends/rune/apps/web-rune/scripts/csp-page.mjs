// The Rune web page under the editor server's real Content-Security-Policy: serves a build with `meldframe-http-web`'s `serve`
// example (the crate that `meldframe-server` mounts when MELDFRAME_WEB_DIR is set, so the same policy and headers), opens it in
// Chromium with a `securitypolicyviolation` listener in every document, and fails on one violation, one CSP line of the console,
// one request that failed or came back as an error, or a page that does not come up.
//
//   bash frontends/rune/apps/web-rune/build.sh [--dev]
//   cargo build -p meldframe-http-web --example serve
//   node frontends/rune/apps/web-rune/scripts/csp-page.mjs [--dir DIR] [--bin PATH]
//
// Playwright is found through NODE_PATH. `--bin` names the `serve` example binary (default: `serve` in `$CARGO_TARGET_DIR/debug/
// examples`, else `target/debug/examples`). What it asks: the page of the scene (`/`, the editor) and the bar (`/?root=bar`) draw
// their first frame under the policy, and the response of the page carries the policy and not a weaker one; the live page
// (`/?live=1`, a server of the sign-in or the development proxy) is not asked here, because the `serve` example has no API:
// without one the page's request to `/v1/session` is a 404 of the site and the page opens the file with the development token's
// way, which only a real server answers. A last phase serves the same build with an inline script added to the page: the
// violation must be reported, so this check can fail.
import { spawn } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..', '..', '..', '..');
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const dir = arg('--dir', join(here, '..', '.web'));
const bin = arg('--bin', join(process.env.CARGO_TARGET_DIR ?? join(repo, 'target'), 'debug', 'examples', 'serve'));

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

/** Starts the example on a free port over `root`; the origin and a stop function come back. */
function start(root) {
    return new Promise((resolve, reject) => {
        const child = spawn(bin, ['--dir', root, '--listen', '127.0.0.1:0'], { stdio: ['ignore', 'pipe', 'inherit'] });
        const timer = setTimeout(() => reject(new Error('the server did not say where it listens')), 10_000);
        child.on('error', reject);
        child.stdout.on('data', (chunk) => {
            const m = /listening (http:\/\/\S+)/.exec(String(chunk));
            if (m) {
                clearTimeout(timer);
                resolve({ origin: m[1], stop: () => child.kill() });
            }
        });
    });
}

// A KNOWN GAP, asserted as one: Rune's own browser glue (`snippets/rune-*/src/platform/web/bridge.js`, generated into the build)
// adds a `<style>` element with `textContent` for its print rule (`@media print{canvas,[data-rune-a11y]{transform:scale(...)}}`) when
// the page starts, and the policy (no `style-src`, so `default-src 'self'`) refuses it: one `style-src-elem` violation and one console
// error at the first frame, and the page then prints at its own scale. Nothing else of the page stops. The glue also makes a
// `<style>` for the selection of a text under the pointer (`[data-rune-selection]::selection`) and, in the page mode this build does
// not use, one for `PAGE_CSS`: both are the same kind and neither is reached by this check. The policy is not relaxed for it (an owner
// decision, not this check's): the fix is in Rune (a stylesheet file, or the CSSOM) or a hash the owner accepts. When it is fixed
// this check fails ("the known gap closed"), and the lists below go.
const KNOWN_VIOLATION = /^style-src-elem blocked inline \(enforce\) at \S*\/snippets\/rune-[0-9a-f]+\/src\/platform\/web\/bridge\.js:\d+$/;
const KNOWN_CONSOLE = /^error: Applying inline style violates the following Content Security Policy directive 'default-src 'self''/;

/** The same description of a violation the policy check of the legacy page uses: the directive, what was blocked, and where. */
const describe = (v) => `${v.effectiveDirective} blocked ${v.blockedURI === '' ? 'inline' : v.blockedURI.slice(0, 80)} (${v.disposition}) at ${v.sourceFile || 'the page'}:${v.lineNumber}`;

/** Opens `origin + path`, waits for the first frame (or the end of the wait), and returns everything the browser reported. */
async function visit(browser, origin, path) {
    const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
    const seen = { violations: [], console: [], failed: [], errors: [], headers: null, frame: false };
    page.on('console', (m) => {
        if (m.type() === 'error' || /Refused to|Content Security Policy|violates the following/i.test(m.text())) seen.console.push(`${m.type()}: ${m.text()}`);
    });
    page.on('pageerror', (e) => seen.errors.push(e.message));
    page.on('requestfailed', (r) => seen.failed.push(`${r.url()} ${r.failure()?.errorText}`));
    page.on('response', (r) => {
        if (r.status() >= 400) seen.failed.push(`HTTP ${r.status()} ${r.url()}`);
        if (r.url() === origin + path && r.request().resourceType() === 'document') seen.headers = r.headers();
    });
    await page.exposeFunction('__violation', (v) => seen.violations.push(describe(v)));
    await page.addInitScript(() => {
        document.addEventListener('securitypolicyviolation', (e) =>
            globalThis.__violation({ effectiveDirective: e.effectiveDirective, blockedURI: e.blockedURI, disposition: e.disposition, sourceFile: e.sourceFile, lineNumber: e.lineNumber }),
        );
        // The app sets this property once for every frame it draws.
        let value;
        Object.defineProperty(globalThis, '__meldframeTree', { configurable: true, get: () => value, set: (v) => { value = v; globalThis.__frameDrawn = true; } });
    });
    await page.goto(origin + path);
    seen.frame = await page.waitForFunction(() => globalThis.__frameDrawn === true, null, { timeout: 20_000 }).then(() => true, () => false);
    // Let late work (fonts, a second frame, a delayed style) report before the verdict.
    await page.waitForTimeout(1500);
    seen.status = (await page.locator('#status').count()) === 0 ? 'gone' : await page.locator('#status').innerText();
    // The app publishes its element tree as JSON text (`web.rs`).
    seen.tree = await page.evaluate(() => globalThis.__meldframeTree ?? '').then((text) => { try { return JSON.parse(text).elements.length; } catch { return 0; } });
    await page.context().close();
    return seen;
}

const browser = await chromium.launch();
const server = await start(dir);
try {
    for (const [name, path] of [['the editor, from the scene file', '/'], ['the bar, from the scene file', '/?root=bar']]) {
        const seen = await visit(browser, server.origin, path);
        check(seen.frame, `${name}: the app drew a frame under the policy`, `status: ${seen.status}`);
        check(seen.status === 'gone', `${name}: the loading words are gone`, seen.status);
        check(seen.tree > 5, `${name}: the element tree is the app's`, String(seen.tree));
        const unknown = seen.violations.filter((v) => !KNOWN_VIOLATION.test(v));
        check(unknown.length === 0, `${name}: no securitypolicyviolation but the known one`, unknown.join(' | '));
        check(seen.violations.length - unknown.length === 1, `${name}: the known gap is there once (Rune's print stylesheet)`, `the known gap closed or grew: ${seen.violations.join(' | ')}`);
        const unknownConsole = [...seen.console.filter((l) => !KNOWN_CONSOLE.test(l)), ...seen.errors];
        check(unknownConsole.length === 0, `${name}: no console error and no CSP line but the known one`, unknownConsole.join(' | '));
        check(seen.failed.length === 0, `${name}: every request was answered`, seen.failed.join(' | '));
        const csp = seen.headers?.['content-security-policy'] ?? '';
        check(csp.includes("script-src 'self' 'wasm-unsafe-eval'") && !csp.includes('unsafe-inline'), `${name}: the page came with the real policy`, csp);
    }
} finally {
    server.stop();
}

// The same build with an inline script and an inline style put back into the page: the policy must refuse both, and this check
// must report it. Without this phase a check that never sees a violation would pass on any page.
const bad = mkdtempSync(join(tmpdir(), 'rune-csp-'));
try {
    cpSync(dir, bad, { recursive: true });
    const page = readFileSync(join(bad, 'index.html'), 'utf8').replace('</html>', '<style>#status{color:red}</style><script type="module">globalThis.__inline = 1</script>\n</html>');
    writeFileSync(join(bad, 'index.html'), page);
    const negative = await start(bad);
    try {
        const seen = await visit(browser, negative.origin, '/');
        // Rune's own print stylesheet is a `style-src-elem` violation on every run (KNOWN_VIOLATION), so a control that only looks for
        // the directive would pass with nothing injected: the violation must be one that is not the known one, and for the page's own
        // inline script and style it comes from the page itself, not from Rune's glue.
        const own = (directive) => seen.violations.filter((v) => v.startsWith(directive) && !KNOWN_VIOLATION.test(v) && !v.includes('/snippets/'));
        check(own('script-src-elem').length === 1, 'negative control: the inline script of the page is a violation of its own', seen.violations.join(' | '));
        check(own('style-src-elem').length === 1, 'negative control: the inline style of the page is a violation of its own', seen.violations.join(' | '));
    } finally {
        negative.stop();
    }
} finally {
    rmSync(bad, { recursive: true, force: true });
    await browser.close();
}

console.log(failed === 0 ? 'csp-page: all checks passed' : `csp-page: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
