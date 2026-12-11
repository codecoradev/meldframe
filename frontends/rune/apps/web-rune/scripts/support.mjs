// The browser support check of the Rune web app (E8.4.3), driven in a real browser: serves the build, opens it in Chromium under
// different emulations, and asserts which page each gets and that a refused browser never asks for the app.
//
//   bash apps/web-rune/build.sh && node apps/web-rune/scripts/support.mjs [--dir DIR] [--standard-editor URL]
//
// `--standard-editor` is the MELDFRAME_STANDARD_EDITOR_URL the build in DIR was made with: the refusal pages must then link to it
// and, without the option, must have no such link (an unset variable removes it).
//
// Playwright is found through NODE_PATH (a tool of the machine, not a dependency of the repository); only Chromium is launched.
// WHAT THIS PROVES AND WHAT IT DOES NOT. Every case runs in Chromium. A Firefox user agent string set on a Chromium context
// exercises the DETECTION (the string is read, the page is chosen, no wasm is requested); it is not Firefox, and nothing here
// says how the build behaves in Firefox. Mobile emulation (Playwright device descriptors, touch, a narrow viewport) is Chromium
// pretending to be a phone: it sets the user agent, the touch points and the pointer and hover media queries, not a real phone's.
// WebKit is not launched, so the Safari smoke run of E8.4.3 is not this script.
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './serve.mjs';

const { chromium, devices } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const dir = args.includes('--dir') ? args[args.indexOf('--dir') + 1] : join(here, '..', '.web');
const editorUrl = args.includes('--standard-editor') ? args[args.indexOf('--standard-editor') + 1] : null;

const FIREFOX_UA = 'Mozilla/5.0 (X11; Linux x86_64; rv:141.0) Gecko/20100101 Firefox/141.0';
const MAC_SAFARI_UA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15';
const LINUX_CHROME_UA = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36';
const device = (name) => {
    const { defaultBrowserType, ...options } = devices[name]; // the browser type is the descriptor's, ours is Chromium
    return options;
};

let failed = 0;
const check = (ok, what, detail = '') => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
    if (!ok) failed += 1;
};

const server = await serve(dir);
const base = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch();

/**
 * The live page asks `GET /v1/session` before it starts anything (the sign-in gate of `web/boot.js`), and this script's static server has no
 * API: the question is answered here, as a server with a signed-in person would, so that the page goes on to the file as these cases need
 * and the browser logs no refused request for the gate's own question.
 */
const signedIn = (page) =>
    page.route('**/v1/session', (route) =>
        route.fulfill({
            status: 200,
            contentType: 'application/json',
            body: JSON.stringify({ workspace: 'ws_aaaaaaaaaaaaaaaaaaaa', actor: 'person:per_aaaaaaaaaaaaaaaaaaaa', tiers: ['read', 'change', 'delete'] }),
        }),
    );
/** The requests of the page for the server's API that are not the gate's question about who is signed in. */
const apiRequests = (seen) => seen.requests.filter((p) => p.startsWith('/v1/') && p !== '/v1/session');

/**
 * Open `path` in a context made with `options`; `run` gets the page and what was requested, logged and gone wrong. `before` runs
 * on the page before it opens (to route requests); a problem that matches `allow` is expected and is not counted.
 */
async function scenario(name, options, path, run, { before = null, allow = null } = {}) {
    console.log(`-- ${name}`);
    const context = await browser.newContext(options);
    const page = await context.newPage();
    const seen = { requests: [], logs: [], warnings: [], problems: [] };
    page.on('request', (r) => seen.requests.push(new URL(r.url()).pathname));
    page.on('console', (m) => {
        if (m.type() === 'error') seen.problems.push(`console error: ${m.text()}`);
        if (m.type() === 'info') seen.logs.push(m.text());
        if (m.type() === 'warning') seen.warnings.push(m.text());
    });
    page.on('pageerror', (e) => seen.problems.push(`page error: ${e.message}`));
    page.on('requestfailed', (r) => seen.problems.push(`request failed: ${r.url()}`));
    page.on('response', (r) => r.status() >= 400 && seen.problems.push(`HTTP ${r.status()}: ${r.url()}`));
    try {
        if (before) await before(page);
        await page.goto(`${base}${path}`);
        await run(page, seen);
        if (allow) seen.problems = seen.problems.filter((p) => !allow.test(p));
        check(seen.problems.length === 0, `${name}: no console error, page error or failed request`, seen.problems.join(' | '));
    } catch (e) {
        check(false, `${name}: ran to the end`, e.message.split('\n')[0]);
    } finally {
        await context.close();
    }
}

const askedForApp = (seen) => seen.requests.filter((p) => /app_bg\.wasm|\/app\.js|scene\.json/.test(p));
const appStarts = (page) => page.waitForFunction(() => globalThis.__meldframeTree !== undefined, null, { timeout: 60000 });
const refused = async (name, page, seen, file, heading, reason) => {
    await page.waitForURL((u) => u.pathname === `/${file}`, { timeout: 15000 }).catch(() => {
        throw new Error(`expected ${file}, stayed on ${new URL(page.url()).pathname}`);
    });
    check((await page.locator('h1').innerText()) === heading, `${name}: the page says "${heading}"`);
    check(askedForApp(seen).length === 0, `${name}: no request for app_bg.wasm, app.js or scene.json`, askedForApp(seen).join(', '));
    check(seen.requests.includes('/support.js'), `${name}: the check was fetched`);
    check(seen.logs.some((l) => reason.test(l)), `${name}: the console says why`, seen.logs.join(' | '));
};

await scenario('desktop Chromium 1280x800', { viewport: { width: 1280, height: 800 } }, '/', async (page, seen) => {
    await appStarts(page);
    check(new URL(page.url()).pathname === '/', 'desktop: the app started on the page it was given');
    check(seen.requests.includes('/app_bg.wasm'), 'desktop: the wasm was fetched');
    check(seen.logs.some((l) => /^meldframe-web-rune: Chromium \d+: a browser this build is for/.test(l)), 'desktop: the console names the engine', seen.logs.join(' | '));
});

await scenario('Android phone (Pixel 7 descriptor)', device('Pixel 7'), '/', async (page, seen) => {
    await refused('Pixel 7', page, seen, 'unsupported-mobile.html', 'This build is not for phones and tablets yet', /mobile user agent/);
});

await scenario('iPhone (iPhone 13 descriptor, in Chromium)', device('iPhone 13'), '/', async (page, seen) => {
    await refused('iPhone 13', page, seen, 'unsupported-mobile.html', 'This build is not for phones and tablets yet', /mobile user agent/);
});

// The user agent says a desktop Linux Chrome, as when a phone asks for the desktop site; only touch, the pointer and the width tell.
await scenario('phone asking for the desktop site', { userAgent: LINUX_CHROME_UA, viewport: { width: 980, height: 1800 }, hasTouch: true, isMobile: true }, '/', async (page, seen) => {
    await refused('desktop-site phone', page, seen, 'unsupported-mobile.html', 'This build is not for phones and tablets yet', /^meldframe-web-rune: touch-primary viewport 980 px wide/);
    // The emulation is the context's, so the refusal page shows it as the first page did. It is read there: `boot.js` awaits the
    // check and then replaces the location, and an evaluate on the first page can land in the middle of that
    // ("Execution context was destroyed").
    const media = await page.evaluate(() => ({ coarse: matchMedia('(pointer: coarse)').matches, hover: matchMedia('(hover: hover)').matches, touch: navigator.maxTouchPoints }));
    check(media.coarse && !media.hover && media.touch > 0, 'the emulation gives a coarse pointer, no hover and touch points', JSON.stringify(media));
});

// An iPad sends the Mac user agent; a touch-primary 1024 px wide window is refused and a 1366 px wide one is let in.
await scenario('iPad-like, 1024 px wide', { userAgent: MAC_SAFARI_UA, viewport: { width: 1024, height: 768 }, hasTouch: true, isMobile: true }, '/', async (page, seen) => {
    await refused('iPad 1024', page, seen, 'unsupported-mobile.html', 'This build is not for phones and tablets yet', /touch-primary viewport 1024 px wide/);
});
await scenario('iPad-like, 1366 px wide', { userAgent: MAC_SAFARI_UA, viewport: { width: 1366, height: 1024 }, hasTouch: true, isMobile: true }, '/', async (page, seen) => {
    await appStarts(page);
    check(askedForApp(seen).length === 3, 'iPad 1366: the app was asked for', askedForApp(seen).join(', '));
    check(new URL(page.url()).pathname === '/', 'iPad 1366: no refusal page');
});

// DETECTION ONLY: this is Chromium with a Firefox user agent string, not Firefox.
await scenario('Firefox user agent string on Chromium', { userAgent: FIREFOX_UA, viewport: { width: 1280, height: 800 } }, '/', async (page, seen) => {
    await refused('Firefox string', page, seen, 'unsupported-firefox.html', 'This build does not run in Firefox yet', /^meldframe-web-rune: Firefox 141: .*430 ms/);
    // The way forward on the page: "Open this build anyway" is the override, and the app starts.
    await page.getByRole('link', { name: 'Open this build anyway' }).click();
    await appStarts(page);
    check(page.url() === `${base}/?unsupported=ignore`, 'Firefox string: the override link opens the build', page.url());
    check(seen.logs.some((l) => /unsupported=ignore given/.test(l)), 'Firefox string: the console says the refusal was skipped');
});
await scenario('Firefox user agent string with the override', { userAgent: FIREFOX_UA, viewport: { width: 1280, height: 800 } }, '/?unsupported=ignore', async (page) => {
    await appStarts(page);
    check(new URL(page.url()).pathname === '/', 'override: no refusal page');
});

// The query goes to the refusal page and back with the override: a file name and a live flag are not lost.
await scenario('Firefox user agent string with a query', { userAgent: FIREFOX_UA, viewport: { width: 1280, height: 800 } }, '/?file=file_a&live=1', async (page, seen) => {
    await page.waitForURL((u) => u.pathname === '/unsupported-firefox.html' && u.search === '?file=file_a&live=1', { timeout: 15000 }).catch(() => {
        throw new Error(`expected the Firefox page with the query, got ${new URL(page.url()).pathname}${new URL(page.url()).search}`);
    });
    const href = await page.locator('#anyway').getAttribute('href');
    check(href === './?file=file_a&live=1&unsupported=ignore', 'query: the override link keeps the query', href);
    await page.locator('#anyway').click();
    await appStarts(page);
    check(page.url() === `${base}/?file=file_a&live=1&unsupported=ignore`, 'query: the build opens with the query and the override', page.url());
    // `live=1` opens the live page: it asks the page's own origin for the file, not for scene.json. This server only serves files, so
    // the answer is a 404 (an empty file for the app) and the socket is refused: both are expected here and nothing else is.
    check(askedForApp(seen).length === 2 && !seen.requests.includes('/scene.json'), 'query: the app was asked for the glue and the wasm, not for scene.json', askedForApp(seen).join(', '));
    check(seen.requests.includes('/v1/files/file_a'), 'query: live=1 reached the app, which asked for the file of the page\'s origin', seen.requests.join(', '));
}, { before: signedIn, allow: /\/v1\/(files|live)\/file_a|Failed to load resource: the server responded with a status of 404/ });

// A name with a space: the address bar keeps `%20`, the refusal page writes the query again with `URLSearchParams` (`+`), and the
// app reads the same name either way: it asks for the file `f x`, which is `f%20x` in the path.
await scenario('Firefox user agent string with a file name with a space', { userAgent: FIREFOX_UA, viewport: { width: 1280, height: 800 } }, '/?live=1&file=f%20x', async (page, seen) => {
    await page.waitForURL((u) => u.pathname === '/unsupported-firefox.html', { timeout: 15000 });
    await page.locator('#anyway').click();
    await appStarts(page);
    check(seen.requests.includes('/v1/files/f%20x'), 'space: the app asked for the file "f x" after the redirect and the override link', seen.requests.filter((p) => p.startsWith('/v1/')).join(', '));
}, { before: signedIn, allow: /\/v1\/(files|live)\/f%20x|Failed to load resource: the server responded with a status of 404/ });

// A file name that is only dots is refused with words on the page, and the page asks the server for nothing (it asked `GET /v1/`).
await scenario('live page, a file name of two dots', { viewport: { width: 1280, height: 800 } }, '/?live=1&file=%2E%2E', async (page, seen) => {
    await page.waitForFunction(() => /not a usable file name/.test(document.querySelector('#status')?.textContent ?? ''), null, { timeout: 15000 });
    check(apiRequests(seen).length === 0, 'dots: the page asked the server for no file and no socket (only who is signed in)', apiRequests(seen).join(', '));
}, { before: signedIn, allow: /not a usable file name/ });

// The check is a courtesy: if its module cannot be fetched, the app starts and the console says so.
await scenario('support.js cannot be fetched', { viewport: { width: 1280, height: 800 } }, '/', async (page, seen) => {
    await appStarts(page);
    check(seen.requests.includes('/app_bg.wasm'), 'no check: the wasm was fetched');
    check(seen.warnings.some((w) => /the support check did not run, starting the app/.test(w)), 'no check: the console says it did not run', seen.warnings.join(' | '));
    check(seen.problems.length > 0 && seen.problems.every((p) => /support\.js/.test(p) || /ERR_FAILED/.test(p)), 'no check: the only problem is the aborted request', seen.problems.join(' | '));
}, { before: (page) => page.route('**/support.js', (route) => route.abort()), allow: /support\.js|ERR_FAILED/ });

// The two pages as documents: they need no script, have a language, a title, one heading and the two links in this order.
for (const [file, heading, mentions] of [
    ['unsupported-firefox.html', 'This build does not run in Firefox yet', /about 430 ms/],
    ['unsupported-mobile.html', 'This build is not for phones and tablets yet', /1280 px/],
]) {
    for (const javaScriptEnabled of [false, true]) {
        const name = `${file}, JavaScript ${javaScriptEnabled ? 'on' : 'off'}`;
        await scenario(name, { viewport: { width: 320, height: 568 }, javaScriptEnabled }, `/${file}`, async (page, seen) => {
            check((await page.locator('html').getAttribute('lang')) === 'en', `${name}: lang is en`);
            check((await page.title()).startsWith('Meldframe: '), `${name}: the title names the page`, await page.title());
            check((await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)) === 'light dark', `${name}: the style sheet was applied`);
            check((await page.locator('h1').count()) === 1 && (await page.locator('h1').innerText()) === heading, `${name}: one heading`);
            const text = await page.locator('main').innerText();
            check(mentions.test(text), `${name}: the text gives its reason`);
            check(/courtesy, not a lock/.test(text) && /decided by the server/.test(text), `${name}: the text says it is a courtesy and that the server decides`);
            check(!text.includes('!'), `${name}: no exclamation mark`);
            const links = await page.locator('main a').evaluateAll((as) => as.map((a) => [a.textContent, a.getAttribute('href')]));
            const wanted = [...(editorUrl ? [['Open the standard web editor', editorUrl]] : []), ['Open this build anyway', './?unsupported=ignore']];
            check(JSON.stringify(links) === JSON.stringify(wanted), `${name}: the links, in this order${editorUrl ? '' : ' (no standard web editor link: none was given to the build)'}`, JSON.stringify(links));
            check(text.includes('standard web editor') === Boolean(editorUrl), `${name}: the text names the standard web editor only when it links it`);
            for (const [label] of wanted) {
                await page.keyboard.press('Tab');
                check((await page.evaluate(() => document.activeElement?.textContent)) === label, `${name}: Tab reaches "${label}"`);
            }
            check(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth), `${name}: no sideways scroll at 320 px`);
            check(askedForApp(seen).length === 0, `${name}: nothing of the app was requested`);
            const aria = await page.locator('body').ariaSnapshot();
            check(aria.includes(`heading "${heading}" [level=1]`) && aria.includes('link "Open this build anyway"'), `${name}: the accessibility tree has the heading and the links`);
        });
    }
}

// The colours are the browser's own: the pages follow the light or dark setting.
{
    const textColour = async (colorScheme) => {
        const context = await browser.newContext({ colorScheme });
        const page = await context.newPage();
        await page.goto(`${base}/unsupported-firefox.html`);
        const value = await page.evaluate(() => getComputedStyle(document.body).color);
        await context.close();
        return value;
    };
    const [light, dark] = [await textColour('light'), await textColour('dark')];
    check(light !== dark, 'the refusal pages follow the light and dark setting', `${light} / ${dark}`);
}

await browser.close();
server.close();
console.log(failed === 0 ? 'support: ok' : `support: ${failed} check(s) failed`);
process.exit(failed === 0 ? 0 : 1);
