// Unit tests of the browser support check of the Rune web app (E8.4.3): the pure function in `web/support.js`, with user agent
// strings as browsers send them. Run: `node --test frontends/rune/apps/web-rune/scripts/support.test.mjs`
// (`just web-rune-support-test`). It needs no browser and no build.
//
// The user agent strings below are typical ones of each browser, written out here; they were not captured from real hardware in this
// repository, and a browser version that is not in the list is judged by its token, not by a table of versions.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { IGNORE_QUERY, NARROW_TOUCH_WIDTH, browserOf, check, classify, environmentOf, pageFor, wantsOverride } from '../web/support.js';

const UA = {
    chromeWindows: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
    chromeMac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
    chromeLinux: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
    headlessChrome: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/145.0.0.0 Safari/537.36',
    edge: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0',
    safariMac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15',
    safariIphone: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
    safariIpadOld: 'Mozilla/5.0 (iPad; CPU OS 12_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/12.1.2 Mobile/15E148 Safari/604.1',
    firefox140: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0',
    firefox141: 'Mozilla/5.0 (X11; Linux x86_64; rv:141.0) Gecko/20100101 Firefox/141.0',
    firefox150: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:150.0) Gecko/20100101 Firefox/150.0',
    firefoxAndroid: 'Mozilla/5.0 (Android 14; Mobile; rv:141.0) Gecko/141.0 Firefox/141.0',
    firefoxAndroidTablet: 'Mozilla/5.0 (Android 14; Tablet; rv:141.0) Gecko/141.0 Firefox/141.0',
    firefoxIos: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) FxiOS/141.0 Mobile/15E148 Safari/605.1.15',
    chromeAndroid: 'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36',
    chromeAndroidTablet: 'Mozilla/5.0 (Linux; Android 13; SM-X700) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
    seamonkey: 'Mozilla/5.0 (Windows NT 10.0; WOW64; rv:125.0) Gecko/20100101 Firefox/125.0 SeaMonkey/2.53.18',
    paleMoon: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Goanna/6.7 Firefox/128.0 PaleMoon/33.4.0',
};

// A desktop with a mouse: no touch points, a fine pointer, hover, a wide window.
const desktop = (userAgent, extra = {}) => ({ userAgent, maxTouchPoints: 0, viewportWidth: 1440, coarsePointer: false, canHover: true, ...extra });
// A touch-primary viewport: touch points, a coarse pointer, no hover.
const touch = (userAgent, viewportWidth, extra = {}) => ({ userAgent, maxTouchPoints: 5, viewportWidth, coarsePointer: true, canHover: false, ...extra });

test('Chromium browsers on a desktop are supported', () => {
    for (const [ua, name] of [[UA.chromeWindows, 'Chrome'], [UA.chromeMac, 'Chrome'], [UA.chromeLinux, 'Chrome'], [UA.edge, 'Edge']]) {
        const r = classify(desktop(ua));
        assert.equal(r.verdict, 'supported', name);
        assert.equal(r.browser.name, 'chromium', name);
        assert.equal(r.browser.version, 130, name);
    }
});

test('headless Chromium, as test tools send it, is Chromium and not an unknown browser', () => {
    const r = classify(desktop(UA.headlessChrome));
    assert.equal(r.verdict, 'supported');
    assert.deepEqual(r.browser, { name: 'chromium', version: 145 });
});

test('Safari on a Mac is supported (WebKit)', () => {
    const r = classify(desktop(UA.safariMac));
    assert.equal(r.verdict, 'supported');
    assert.equal(r.browser.name, 'webkit');
    assert.equal(r.browser.version, 18);
});

test('every desktop Firefox gets the Firefox page, whatever its version', () => {
    for (const [ua, version] of [[UA.firefox140, 140], [UA.firefox141, 141], [UA.firefox150, 150]]) {
        const r = classify(desktop(ua));
        assert.equal(r.verdict, 'firefox', `Firefox ${version}`);
        assert.equal(r.browser.name, 'firefox');
        assert.equal(r.browser.version, version);
        assert.match(r.reason, new RegExp(`^Firefox ${version}: `));
        assert.match(r.reason, /430 ms/);
    }
});

test('a phone user agent gets the phone and tablet page, in any browser and at any width', () => {
    for (const ua of [UA.safariIphone, UA.safariIpadOld, UA.chromeAndroid, UA.firefoxAndroid, UA.firefoxAndroidTablet, UA.firefoxIos, UA.chromeAndroidTablet]) {
        // Even a wide window with a mouse: the user agent alone decides.
        const r = classify(desktop(ua, { viewportWidth: 1600 }));
        assert.equal(r.verdict, 'mobile', ua);
        assert.match(r.reason, /^mobile user agent/);
    }
});

test('a phone in Firefox is a phone first: another browser would not help', () => {
    assert.equal(classify(touch(UA.firefoxAndroid, 412)).verdict, 'mobile');
});

test('Firefox for iOS is WebKit, not Firefox', () => {
    assert.equal(browserOf(UA.firefoxIos).name, 'webkit');
});

test('SeaMonkey and Pale Moon are not Firefox: an unknown browser, so the app tries to run', () => {
    for (const ua of [UA.seamonkey, UA.paleMoon]) {
        const r = classify(desktop(ua));
        assert.equal(r.verdict, 'supported', ua);
        assert.equal(r.browser.name, 'unknown');
        assert.match(r.reason, /unknown browser/);
    }
});

test('an empty or odd user agent is an unknown browser and is allowed to try', () => {
    for (const ua of ['', 'curl/8.0', undefined, null, 42]) {
        const r = classify(desktop(ua));
        assert.equal(r.verdict, 'supported', String(ua));
        assert.equal(r.browser.name, 'unknown');
    }
});

test('an iPad that sends the Mac user agent is told by its touch points', () => {
    // Narrower than the layout is checked at: the phone and tablet page.
    const narrow = classify(touch(UA.safariMac, NARROW_TOUCH_WIDTH - 1));
    assert.equal(narrow.verdict, 'mobile');
    assert.match(narrow.reason, /^touch-primary viewport/);
    // The Mac user agent with touch points, even if the media queries claimed a mouse (an iPad with a trackpad).
    assert.equal(classify({ ...desktop(UA.safariMac), maxTouchPoints: 5, viewportWidth: 1024 }).verdict, 'mobile');
    // A large iPad held wide, at the width the layout is checked at: supported.
    assert.equal(classify(touch(UA.safariMac, 1366)).verdict, 'supported');
    // A real Mac reports no touch points and is never taken for an iPad, whatever its window width.
    assert.equal(classify(desktop(UA.safariMac, { viewportWidth: 800 })).verdict, 'supported');
});

test('a touch-primary viewport is narrow below the width of the layout and not at it', () => {
    assert.equal(NARROW_TOUCH_WIDTH, 1280);
    assert.equal(classify(touch(UA.chromeLinux, 1279)).verdict, 'mobile');
    assert.equal(classify(touch(UA.chromeLinux, 1280)).verdict, 'supported');
    assert.equal(classify(touch(UA.chromeLinux, 390)).verdict, 'mobile');
});

test('Chrome asked for the desktop site on a phone still has a coarse pointer and a narrow viewport', () => {
    // The user agent says Linux, the viewport is the 980 px a phone gives a desktop site, and the touch signals stay.
    assert.equal(classify(touch(UA.chromeLinux, 980)).verdict, 'mobile');
});

test('a touch laptop with a mouse or trackpad is not touch-primary, at any window width', () => {
    // maxTouchPoints is above 0 but the primary pointer is fine and hovers.
    for (const width of [800, 1100, 1280, 1920]) {
        const r = classify({ userAgent: UA.edge, maxTouchPoints: 10, viewportWidth: width, coarsePointer: false, canHover: true });
        assert.equal(r.verdict, 'supported', `width ${width}`);
    }
});

test('a narrow desktop window without touch is not a phone', () => {
    assert.equal(classify(desktop(UA.chromeWindows, { viewportWidth: 500 })).verdict, 'supported');
});

test('touch signals without a coarse pointer, or with hover, do not make a viewport touch-primary', () => {
    assert.equal(classify({ userAgent: UA.chromeLinux, maxTouchPoints: 5, viewportWidth: 800, coarsePointer: true, canHover: true }).verdict, 'supported');
    assert.equal(classify({ userAgent: UA.chromeLinux, maxTouchPoints: 0, viewportWidth: 800, coarsePointer: true, canHover: false }).verdict, 'supported');
});

test('Firefox on a wide touch-primary viewport is still Firefox, on a narrow one a phone or tablet', () => {
    assert.equal(classify(touch(UA.firefox141, 1366)).verdict, 'firefox');
    assert.equal(classify(touch(UA.firefox141, 1024)).verdict, 'mobile');
});

test('a user agent with both a Chrome and a Firefox token is judged Chromium: Gecko never sends Chrome/', () => {
    const both = 'Mozilla/5.0 (X11; Linux x86_64; rv:141.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Firefox/141.0';
    assert.deepEqual(browserOf(both), { name: 'chromium', version: 130 });
    assert.equal(classify(desktop(both)).verdict, 'supported');
});

test('browserOf reads the engine token and the major version', () => {
    assert.deepEqual(browserOf(UA.chromeAndroid), { name: 'chromium', version: 130 });
    assert.deepEqual(browserOf(UA.firefox141), { name: 'firefox', version: 141 });
    assert.deepEqual(browserOf(UA.safariIphone), { name: 'webkit', version: 18 });
    assert.deepEqual(browserOf(''), { name: 'unknown', version: null });
});

test('the override is the exact query, and nothing else', () => {
    assert.equal(IGNORE_QUERY, 'unsupported=ignore');
    assert.equal(wantsOverride('?unsupported=ignore'), true);
    assert.equal(wantsOverride('?a=1&unsupported=ignore'), true);
    for (const search of ['', '?', '?unsupported', '?unsupported=1', '?unsupported=ignored', '?x_unsupported=ignore', '?unsupported=IGNORE']) {
        assert.equal(wantsOverride(search), false, search);
    }
});

test('check lets a refused browser through only with the override, and says so', () => {
    const win = (userAgent, search) => ({ navigator: { userAgent, maxTouchPoints: 0 }, innerWidth: 1440, location: { search }, matchMedia: (q) => ({ matches: q === '(hover: hover)' }) });
    const plain = check(win(UA.firefox141, ''));
    assert.equal(plain.verdict, 'firefox');
    assert.equal(plain.page, 'unsupported-firefox.html');
    const ignored = check(win(UA.firefox141, '?unsupported=ignore'));
    assert.equal(ignored.verdict, 'supported');
    assert.equal(ignored.page, null);
    assert.match(ignored.reason, /unsupported=ignore/);
    assert.match(ignored.reason, /Firefox 141/);
    assert.equal(check(win(UA.chromeWindows, '')).page, null);
});

test('pageFor names the document of each refusal and none for a supported browser', () => {
    assert.equal(pageFor('firefox'), 'unsupported-firefox.html');
    assert.equal(pageFor('mobile'), 'unsupported-mobile.html');
    assert.equal(pageFor('supported'), null);
});

test('environmentOf reads the window and survives a window that lacks a part', () => {
    const win = { navigator: { userAgent: 'x', maxTouchPoints: 3 }, innerWidth: 777, matchMedia: (q) => ({ matches: q === '(pointer: coarse)' }) };
    assert.deepEqual(environmentOf(win), { userAgent: 'x', maxTouchPoints: 3, viewportWidth: 777, coarsePointer: true, canHover: false });
    // No matchMedia, no navigator fields: a plain desktop-like answer, and no throw.
    assert.deepEqual(environmentOf({ navigator: {}, innerWidth: 1000 }), { userAgent: '', maxTouchPoints: 0, viewportWidth: 1000, coarsePointer: false, canHover: true });
    assert.deepEqual(environmentOf({}), { userAgent: '', maxTouchPoints: 0, viewportWidth: 0, coarsePointer: false, canHover: true });
});

// The pages are plain files beside the check; these asserts keep their text and links in step with it without a browser
// (scripts/support.mjs reads them in one).
const pageText = (file) => readFileSync(new URL(`../web/${file}`, import.meta.url), 'utf8');

test('each refusal page is a complete document that says it is a courtesy and links the way forward', () => {
    for (const verdict of ['firefox', 'mobile']) {
        const html = pageText(pageFor(verdict));
        assert.match(html, /^<!doctype html>\n<html lang="en">/i, verdict);
        assert.equal((html.match(/<h1>/g) ?? []).length, 1, verdict);
        assert.deepEqual(html.match(/<script[^>]*>/gi), ['<script src="unsupported.js">'], `${verdict}: the one shared script and no inline script`);
        assert.equal(html.replace(/<!doctype html>/i, '').replace(/<!--[^]*?-->/g, '').includes('!'), false, `${verdict}: no exclamation mark`);
        assert.match(html, /courtesy, not a lock/, verdict);
        assert.match(html, /decided by the server/, verdict);
        assert.ok(html.includes(`<a id="anyway" href="./?${IGNORE_QUERY}">`), `${verdict}: the static override link is the query of support.js`);
        // The link to the standard web editor is a placeholder that build.sh fills from MELDFRAME_STANDARD_EDITOR_URL, or removes.
        assert.match(html, /<!--standard-editor-->\n[^]*<a href="@STANDARD_EDITOR_URL@">Open the standard web editor<\/a>[^]*<!--\/standard-editor-->\n/, verdict);
        assert.equal(html.includes('href="../"'), false, `${verdict}: no guessed relative link`);
        assert.equal(/\btests?\b/.test(html.replace(/<!--[^]*?-->/g, '').replace(/spike/g, '')), false, `${verdict}: no claim of a test of this build`);
    }
});

test('the phone and tablet page states the width the check uses, and the Firefox page the stall of the spike', () => {
    assert.ok(pageText('unsupported-mobile.html').includes(`${NARROW_TOUCH_WIDTH} px`));
    assert.ok(pageText('unsupported-firefox.html').includes('about 430 ms'));
});
