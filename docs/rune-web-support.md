# Rune web build: browsers, the two refusal pages and when to check again (E8.4.3)

Status, 30 Nov 2026. Refs ADR-0027, decision 45, decision 46, epic E8.4.3, E8.1.8 and the parked item "Mobile" of E8.7. The code is `frontends/rune/apps/web-rune/web/support.js` (the check), the two pages beside it and the scripts in `frontends/rune/apps/web-rune/scripts/` (`support.test.mjs`, `support.mjs`).

## What this is, and what it is not

The Rune web build is for current Chromium and WebKit (Safari) browsers on a desktop. Firefox and phones and tablets are shown a page that says so, before the 4.5 MB wasm is fetched. Both pages are **courtesies**: they read the user agent string and a few facts about the viewport, which a person can change, and the pages say that. They protect nobody and nothing. The real controls are server side and are those of E8.1.8: the credential and its client kind (a web credential is a web credential in any browser, so **mobile cannot be blocked by credential**), the minimum client version a native client must send, the token, the actor, quotas, rate limits for each credential and revocation. Nothing in this page changes who may open or change a file.

Each page offers two ways forward: the standard web editor (the default web page, which does not use Rune), and "Open this build anyway", which is the query `?unsupported=ignore`. The override is part of the design (a courtesy that cannot be declined is a block) and is also what the Playwright script uses to check that a refused browser can still start the app. It is not a development switch for anything else.

## The matrix

"Run" says what was actually run and where. Everything that was run was run on Linux, in the headless Chromium that Playwright ships (version 158.0.8127.36 on 30 Nov 2026), with software GL, on one machine. WebKit and Firefox are not installed there and were not launched. The numbers in the reason column are those of the spike of the Rune web target recorded in ADR-0027 on Rune revision `048528dc35f0`; they were not measured again in this repository, and the Firefox version of the spike is not recorded in it.

| Browser or viewport | Outcome | Status | Run | Reason and its source |
|---|---|---|---|---|
| Chromium on a desktop (Chrome, Edge, headless Chrome) | the app starts | supported | Linux Chromium only: `smoke.mjs` (13 checks, E8.4.1) and `support.mjs` (the app starts at 1280x800); user agent strings of Chrome on Windows, Mac and Linux, Edge and headless Chrome in `support.test.mjs` | the browser the build was made on (E8.4.1); ADR-0027 and decision 45 name Chromium |
| Chromium on Windows or macOS, a real GPU | the app starts | not tested | not run | no run of E8.4.1 or here used another system or a GPU; the backend seen on Linux was WebGL2 on software GL |
| Safari (WebKit) on a Mac | the app starts | not tested | `support.test.mjs` only (the user agent is read as WebKit); WebKit was not launched | ADR-0027 and decision 45 name WebKit as a web browser; the epic asks for a smoke run of it, which is open |
| Safari on an iPad, 1280 px wide or more | the app starts | not tested | `support.mjs` with an iPad-like Mac user agent and touch at 1366 px (Chromium emulation); no iPad | the check lets a touch-primary viewport through at the width the layout is checked at (see the rules below) |
| Safari on an iPad, under 1280 px wide | the phone and tablet page | unsupported page | `support.mjs` at 1024 px (Chromium emulation, an iPad-like Mac user agent and touch); no iPad | mobile is switched off for now (decision 45); an iPad that sends the Mac user agent is told by its touch points |
| Firefox on a desktop, any version | the Firefox page | unsupported page | the detection only: `support.test.mjs` with Firefox 140, 141 and 150 strings, and `support.mjs` with a Firefox string set on a Chromium context. Firefox itself was never launched, so "tested on Firefox 141 or later" is open | in the spike the path that draws one Shape stalled for about 430 ms on Firefox (ADR-0027, the spike's number); the repository records no upstream issue for it |
| Firefox for Android | the phone and tablet page | unsupported page | `support.test.mjs` (the string of a phone and of a tablet) | a phone is refused whatever its browser, and another browser would not help it, so mobile is decided first |
| Chrome or another browser on a phone or tablet | the phone and tablet page | unsupported page | `support.mjs` with the Pixel 7 and iPhone 13 descriptors in Chromium (user agent, touch points, pointer and hover media queries); no real phone | mobile is switched off for now (decision 45); the spike drew about 10 frames per second on a mid-range phone when the Shape was rebuilt every frame (the spike's number) |
| A phone that asks for the desktop site | the phone and tablet page | unsupported page | `support.mjs` (a desktop Linux Chrome string, touch, a coarse pointer, no hover, 980 px) | the user agent hides the phone; touch points, the pointer and the width do not |
| A laptop with a touch display and a mouse or trackpad | the app starts at any window width | supported | `support.test.mjs` only | it has touch points but its primary pointer is fine and hovers, so it is not touch-primary |
| A desktop window narrower than 1280 px, no touch | the app starts | supported | `support.test.mjs` only | only a touch-primary viewport is refused for its width |
| Any browser the check does not know (SeaMonkey, Pale Moon, an empty user agent) | the app starts | not tested | `support.test.mjs` only | this build, unlike Rune's own generated page, does not refuse a browser without WebGPU, because it carries the WebGL2 and CPU fallbacks; so an unknown browser is let in to try and the console says so |

## The rules of the check

`classify` (a pure function, `support.js`) takes `{ userAgent, maxTouchPoints, viewportWidth, coarsePointer, canHover }` and answers `supported`, `firefox` or `mobile` with one reason sentence. The browser reads its input with `environmentOf`, and `index.html` runs `check` before it imports the app, so a refused browser requests neither `app.js`, nor `app_bg.wasm`, nor `scene.json`. The reason goes to the console (`console.info`).

1. **Mobile** is a mobile user agent (`Mobi`, `Android`, `iPhone`, `iPad` or `iPod`), at any width, or a touch-primary viewport narrower than 1280 px. A viewport is touch-primary when it has touch points, a coarse primary pointer and no hover; an iPad that sends the Mac user agent (iPadOS 13 and later) is told by its touch points (a Mac reports none) and counts as touch-primary whatever the media queries say. It is decided first, so a phone in Firefox gets the phone and tablet page.
2. **Firefox** is a user agent with `Firefox/<number>` that is not SeaMonkey, Pale Moon, Basilisk or Goanna, and not Firefox for iOS (`FxiOS`, which is WebKit). Every version gets the page: 140, 141 and 150 are in the tests; the version is in the reason. Firefox with another name (LibreWolf, Waterfox, Tor Browser) carries the same token and is the same engine.
3. **Everything else** is supported, Chromium and WebKit by name, an unknown browser by default.

**The narrow width, 1280 px, and why.** `docs/design-qa.md` lists "behaviour of a narrow window (under 1280 px) decided and drawn" as not done, and `packages/web-shell/scripts/layout-e2e.mjs` checks the editor layout at 1440x900 and 1280x800 only: 1280 is the narrowest width the layout is designed and checked at. The Rune shell has no panel layout yet (`WINDOW_SIZE` of `meldframe-desktop` is 900x640 and is a window of the desktop shell, not a minimum), so the constants of the layout that exist are the panel widths of `docs/ui-design.md` section 2 and the tokens (Layers card 260 px, inspector 288 px, 12 px insets): 584 px for the two panels open, which says how little canvas a phone would have but states no minimum, so it is not used. The number can change when the narrow window is decided; then `NARROW_TOUCH_WIDTH`, the page text and `support.test.mjs` change together (a test keeps the page text and the constant in step).

**What a user agent check cannot do.** The string is sent by the browser and can say anything, a browser can ask for the desktop site, and a new browser can arrive that the rules do not know. That is why the pages are courtesies and why an unknown browser is let in. User-Agent Client Hints are not used because only Chromium sends them, and the browsers the check is most about do not.

**Where the "standard web editor" link goes.** It is the relative link `../`. It is right when the Rune build is served under a path of the origin that serves the standard web editor, such as `/rune/`. The development server (`just web-rune`) serves the build at the root of its own port (8090), where `../` is the Rune page again, and a refused browser is sent back to the refusal page; the standard web editor of `just web` is on another port. No deployment path is decided in the repository, so this is a limit of the development server and is to be settled with the deployment (E8.5), not worked around here.

## When to check again

Each row says what would change the matrix and what to run.

| Trigger | What to do |
|---|---|
| **Firefox fixed upstream.** A Rune release, or a Rune revision, that fixes the stall on the path that draws one Shape in Firefox. The repository records no upstream issue number for it: the only one in ADR-0027 is anomalyco/rune#2549, the first wheel defect, a different defect, and ADR-0027 says each upstream issue is posted only with the owner's approval of its wording | Run the spike's Shape path on Firefox 141 or later again, on the Rune revision in question, and write the numbers next to the 430 ms. If the stall is gone, ask the owner to move the row to supported: then `support.js`, the Firefox page, `support.test.mjs`, `support.mjs` and this page change together, and Firefox 141 or later gets the smoke run that the epic asks for |
| **An incremental Shape API landed in Rune** (or a cached layer API). The stall and the phone frame rate are both costs of building the Shape again; an API that changes one in place removes the path that was measured | Measure the Shape path again on Firefox and on a mid-range phone. This is also the un-park trigger of "Mobile" in E8.7 (an incremental Shape or cached layer API, and the phone numbers measured again at 30 frames per second or better, or a Rune iOS front end); the phone and tablet page goes only with the owner's decision then |
| **A Rune revision bump** (decision 46, its own pull request) | Run `just web-rune-support-test`, build, and run `just web-rune-support` next to the golden images, the tree dumps and the frame benchmarks; if the bump touches the browser backends, run the Shape path on Firefox as above |
| **WebKit available to the machine that runs the checks** | Run the smoke of E8.4.1 on WebKit, record it here, and only then call Safari tested; until then the row says not tested and the first box of E8.4.3 stays open |
| **The narrow window is decided in the design** (`docs/design-qa.md`) | Re-read the 1280 px rule above; the constant, the phone page text and the tests move together |
| **A browser starts to send something the rules misread** (a Firefox without the `Firefox/` token, a Chromium that hides its name) | Add the user agent string to `support.test.mjs` first, then change `browserOf` |

## How to run

From the repository root; Node 22 is enough for the first command, the second needs Playwright on `NODE_PATH` and a build.

- `just web-rune-support-test` (or `node --test frontends/rune/apps/web-rune/scripts/support.test.mjs`): the pure function with real user agent strings, and the text of the two pages.
- `bash frontends/rune/apps/web-rune/build.sh` then `just web-rune-support` (or `node frontends/rune/apps/web-rune/scripts/support.mjs [--dir DIR]`): serves the build, opens it in Chromium under each emulation, and asserts the page, the requests (no `app_bg.wasm`, `app.js` or `scene.json` for a refused browser) and the pages themselves (language, title, heading, links, Tab order, 320 px, JavaScript off, light and dark). A Firefox user agent string on a Chromium context checks the detection, not Firefox.

## What was not run

WebKit and Firefox were not launched, so the smoke run on WebKit and "tested on Firefox 141 or later" of E8.4.3 are open. No real phone, tablet or iPad was used: the mobile cases are Chromium emulation. No other operating system, no real GPU, and no deployed server were involved, so the link to the standard web editor was checked as an address only, not followed. The check is not run in pull request CI yet (it needs only Node for the unit tests and Playwright with a build for the script).
