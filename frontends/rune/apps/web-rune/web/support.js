// Which browsers and viewports the Rune web build is for (E8.4.3). A plain module with no dependency, served beside the page and
// read by `index.html` BEFORE the wasm is fetched: a browser that gets a refusal never downloads the app.
//
// Both refusals are a courtesy and say so. They look at the user agent string and a few facts about the viewport, which a person
// can change, so they are no control: who may connect is decided by the server (the client kind and the credential of E8.1.8).
// The `?unsupported=ignore` query lets a person on a refused browser try the build anyway, and the refusal pages link to it.
//
//   supported  Chromium and WebKit browsers on a desktop (the two the build is to be tested on), and any browser this file does
//              not know. Rune's own page refuses a browser without WebGPU; this build does not, because it carries the WebGL2
//              and CPU fallbacks (AGENTS.md, Rune web app), so an unknown browser is let in to try and nothing here guesses.
//   firefox    A Gecko browser named Firefox (also the browsers that are Firefox with another name: LibreWolf, Waterfox, Tor
//              Browser). In the spike of the Rune web target the path that draws one Shape stalled for about 430 ms on Firefox
//              (ADR-0027); that number is the spike's, not measured again in this repository.
//   mobile     A phone or tablet: a mobile user agent, or a touch-primary viewport narrower than NARROW_TOUCH_WIDTH. Mobile is
//              switched off for now (decision 45), whatever the browser; a phone in Firefox gets this page, because another
//              browser would not help it.

/** The page each refusal is shown on, beside `index.html`. */
const PAGES = { firefox: 'unsupported-firefox.html', mobile: 'unsupported-mobile.html' };

/** The query that lets a refused browser run the build anyway. The refusal pages link to it. */
export const IGNORE_QUERY = 'unsupported=ignore';

/**
 * A touch-primary viewport narrower than this is a phone or a tablet for this build, in CSS pixels.
 *
 * 1280 is the narrowest window the editor layout is designed and checked at: `docs/design-qa.md` leaves the behaviour of "a
 * narrow window (under 1280 px)" undecided and undrawn, and `packages/web-shell/scripts/layout-e2e.mjs` checks the layout at
 * 1440x900 and 1280x800 only. The panels alone take 584 px of it (the Layers card 260, the inspector 288, three insets of
 * 12: `docs/ui-design.md` section 2, `size.layers` and `size.inspector` of the tokens), which says how little is left of a canvas
 * on a phone but gives no minimum of its own, so the number is the one the design names, not one made up here. A desktop
 * window narrower than this is not refused: only a touch-primary viewport is.
 */
export const NARROW_TOUCH_WIDTH = 1280;

const MOBILE_UA = /Mobi|Android|iPhone|iPad|iPod/;
// Browsers that carry the Firefox token and are not Firefox: another engine fork or another application of the same family.
const NOT_FIREFOX = /SeaMonkey|PaleMoon|Basilisk|Goanna/i;

/** The browser the user agent names: `name` is `firefox`, `chromium`, `webkit` or `unknown`; `version` is the major number or null. */
export function browserOf(userAgent) {
    const ua = typeof userAgent === 'string' ? userAgent : '';
    // Every browser on iOS is WebKit, whatever its name (FxiOS is Firefox for iOS, CriOS Chrome for iOS): the version is iOS's.
    const ios = /\b(?:iPhone|iPad|iPod)\b[^)]*\bOS (\d+)/.exec(ua);
    if (ios) return { name: 'webkit', version: Number(ios[1]) };
    // Chrome, Edge (Edg/), Opera (OPR/), Chromium itself and headless Chrome (HeadlessChrome/, what test tools send) all carry
    // Chrome/ or Chromium/, so there is no word boundary before the name.
    const chromium = /(?:Chrome|Chromium)\/(\d+)/.exec(ua);
    if (chromium) return { name: 'chromium', version: Number(chromium[1]) };
    // After Chromium: Gecko never sends Chrome/, so a string with both is a Chromium browser that carries a Firefox token.
    const firefox = /\bFirefox\/(\d+)/.exec(ua);
    if (firefox && !NOT_FIREFOX.test(ua)) return { name: 'firefox', version: Number(firefox[1]) };
    const safari = /\bVersion\/(\d+)[^]*\bSafari\//.exec(ua);
    if (safari) return { name: 'webkit', version: Number(safari[1]) };
    return { name: 'unknown', version: null };
}

/**
 * Judge a browser and a viewport. `env` is `{ userAgent, maxTouchPoints, viewportWidth, coarsePointer, canHover }`, which
 * `environmentOf` reads from a window. Returns `{ verdict, reason, browser }`: the verdict is `supported`, `firefox` or `mobile`,
 * the reason is one plain sentence for the console and for the tests, and the browser is what `browserOf` found.
 *
 * Mobile comes first, because a phone is refused in any browser. It is a mobile user agent (`Mobi`, `Android`, `iPhone`,
 * `iPad`, `iPod`), or a touch-primary viewport narrower than NARROW_TOUCH_WIDTH. A viewport is touch-primary when it has touch points,
 * its primary pointer is coarse and it cannot hover (an iPad, an Android tablet or phone asked for the desktop site); a laptop
 * with a touch display and a trackpad has a fine pointer that hovers and is not. An iPad that sends the Mac user agent (iPadOS 13
 * and later) is told by its touch points, which a Mac reports as none, and counts as touch-primary whatever its media queries say,
 * so one with a trackpad is not let in by a claim of a mouse; it passes at NARROW_TOUCH_WIDTH or wider (a 13 inch iPad held wide)
 * and is refused below it.
 */
export function classify(env) {
    const browser = browserOf(env.userAgent);
    const ua = typeof env.userAgent === 'string' ? env.userAgent : '';
    if (MOBILE_UA.test(ua)) return { verdict: 'mobile', reason: 'mobile user agent: mobile is switched off for now', browser };
    const ipadWithMacAgent = /\bMacintosh\b/.test(ua) && env.maxTouchPoints > 1;
    const touchPrimary = ipadWithMacAgent || (env.maxTouchPoints > 0 && env.coarsePointer && !env.canHover);
    if (touchPrimary && env.viewportWidth < NARROW_TOUCH_WIDTH) {
        return { verdict: 'mobile', reason: `touch-primary viewport ${env.viewportWidth} px wide, under the ${NARROW_TOUCH_WIDTH} px the layout is checked at`, browser };
    }
    if (browser.name === 'firefox') {
        return { verdict: 'firefox', reason: `Firefox ${browser.version}: the path that draws one Shape stalled for about 430 ms in the spike of the Rune web target (ADR-0027)`, browser };
    }
    const engine = { chromium: 'Chromium', webkit: 'WebKit' }[browser.name];
    const reason = engine
        ? `${engine} ${browser.version}: a browser this build is for`
        : 'unknown browser: this build does not refuse a browser it does not know, so it tries to run';
    return { verdict: 'supported', reason, browser };
}

/** True when the query string asks to run the build on a refused browser (`?unsupported=ignore`, exactly). */
export function wantsOverride(search) {
    return new URLSearchParams(typeof search === 'string' ? search : '').getAll('unsupported').includes('ignore');
}

/** The refusal page for a verdict, relative to `index.html`; null for `supported`. */
export function pageFor(verdict) {
    return PAGES[verdict] ?? null;
}

/** The facts `classify` needs, read from a window (or anything shaped like one). A part that is missing reads as a plain desktop. */
export function environmentOf(win) {
    const nav = win.navigator ?? {};
    const media = (query) => {
        try {
            return win.matchMedia ? win.matchMedia(query).matches === true : null;
        } catch {
            return null;
        }
    };
    return {
        userAgent: typeof nav.userAgent === 'string' ? nav.userAgent : '',
        maxTouchPoints: Number.isFinite(nav.maxTouchPoints) ? nav.maxTouchPoints : 0,
        viewportWidth: Number.isFinite(win.innerWidth) ? win.innerWidth : 0,
        coarsePointer: media('(pointer: coarse)') === true,
        // A browser that cannot answer is taken to hover: the refusal needs a positive sign of a touch-primary viewport.
        canHover: media('(hover: hover)') !== false,
    };
}

/**
 * The whole decision for a window: `{ verdict, reason, browser, page }`. `page` is the refusal page to go to, or null to start the
 * app. The override turns a refusal into `supported` and keeps what it would have said in the reason.
 */
export function check(win) {
    const result = classify(environmentOf(win));
    if (result.verdict !== 'supported' && wantsOverride(win.location?.search)) {
        return { ...result, verdict: 'supported', reason: `${IGNORE_QUERY} given, so the refusal is skipped (it would have said: ${result.reason})`, page: null };
    }
    return { ...result, page: pageFor(result.verdict) };
}
