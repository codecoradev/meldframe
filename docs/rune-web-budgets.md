# Rune web budgets: size, load time, first wheel and frames (E8.4.4)

Status, 30 Nov 2026. This note records what the committed scripts of E8.4.4 measured and decided, and what they did not. Every number is from a run on the machine named below, in the conditions named beside it; none is a claim about a real GPU, WebKit, Firefox, another operating system or a phone. No box of E8.4.4 is ticked (the last section says why). The decisions that belong to the owner are marked **Owner**.

**Machine of every run below.** A shared virtual machine: 4 cores (Intel Xeon at 2.30 GHz), 16 GiB, Linux; Chromium 158.0.8127.36 from Playwright, headless; the WebGL renderer the page got is ANGLE over Vulkan with SwiftShader, which is software, **not a real GPU**; Node 22. The machine was shared with other work, so the numbers carry its noise (the spread is in the min and max). The Rune revision is the one of `frontends/rune/Cargo.lock` at `origin/develop` (`9f0de52b`) and the WASM bridge of the legacy page was built from the same checkout.

## 1. The wasm size check (box 1)

`frontends/rune/apps/web-rune/scripts/size-budget.mjs` measures `app_bg.wasm` as gzip level 9 with Node's zlib (the call `smoke.mjs` makes) and judges it by the rules of `size-budget-lib.mjs`:

- **Budget: 5,500,000 bytes** (since 7 Dec 2026; it was 5,000,000). The epic says 5.0 MB without a unit; the check read it as the decimal megabyte, and the owner raised it to 5.5 MB of the same kind (10% over the epic's number): see the dated note below. It has no escape: a reason in a pull request cannot excuse a wasm over it, and a pull request that changes the budget fails the check on its own (the budget is the epic's number as the owner last set it, and moving it is the owner's decision, so the pull request that moves it fails its own `rune size` check by design).
- **Growth: at most 5% over the baseline of the base branch.** The baseline is the gzip size of the last accepted build, in `frontends/rune/apps/web-rune/size-budget.json`. With `--base-ref` the check reads that file from the base commit of the pull request, so a pull request cannot loosen the gate it is judged by. Exactly 5% passes and one byte more fails.
- **The pull request says why.** A line that starts with `Size growth:` followed by a reason of at least 20 characters in the pull request description lifts the growth failure; so does it for a pull request that raises the baseline (otherwise the baseline could creep up by 5% a pull request without anyone saying so). Text inside an HTML comment, the template's `<placeholder>` and a line that does not start with those words do not count. The line is read from the `PR_BODY` environment variable or `--body-file`.
- **Decision of 7 Dec 2026: the budget is 5,500,000 bytes** (decision 57 in `docs/decisions.md`, the owner's, relayed in the pull request that moved it). Why: `develop` was over the old budget after #804 (the grid layout model, E3.6 slice 1, added about 11 KB of gzip; the `rune size` runs of two pull requests built on it measured 5,004,237 and 5,005,845 bytes and failed with "over the budget of 5000000"), and the grid, access and panel slices still to come each add to it, so 5.0 MB is no longer realistic with the app layer linked. 5.5 MB is the owner's call and is 10% over the epic's 5.0 MB; the 5% growth rule between pull requests, the `Size growth:` line and the absence of an escape from the budget are unchanged. The baseline in `size-budget.json` went to 5,005,845 bytes in the same pull request, the size that the `rune size` job of CI measures on that tree (this machine's own build of the tree measured 5,003,756: CI's build is about 900 bytes larger for the same sources, so the committed baseline is CI's figure and not the local one).
- Accepting a size: after a build, `node frontends/rune/apps/web-rune/scripts/size-budget.mjs --update` writes the measured size as the new baseline; commit it in the pull request that explains the growth. Lowering the baseline needs no line.

**Baseline now: 4,526,972 bytes** (the wasm is 12,585,985 bytes raw; one build here of `origin/develop`, Linux, Node's zlib; Rune's own script prints 4,488,751 with Python's gzip for the same build, so the two tools differ by about 0.8% and the check uses Node's, as the smoke does). The first build of 29 Nov printed 4,525,585 on an older `develop`. The wasm of another machine or toolchain build may differ by a small amount; the 5% margin is meant to absorb that and a baseline that proves too tight is refreshed with `--update`.

**Where it runs, and why there.** `.github/workflows/rune-size.yml` (copy in `.gitea/workflows/`) is a workflow of its own and **not a required check**; the job `rune-size` of `nightly.yml` (both copies) runs the same steps every night on `develop`. Nothing was made required and nothing public was created. The evidence behind the choice, from the runs of 30 Nov 2026 (`gh api` on the Actions runs):

| Fact | Number |
|---|---|
| `rune` job of `ci.yml` on pull requests that changed `frontends/rune/` (three runs) | 2 min 17 s, 2 min 25 s, 2 min 29 s, with the cache saved by the nightly run |
| of which the wasm32 clippy step, tests, system libraries | 48 s, 20 s, 22 s |
| `rune` job of `nightly.yml` on 29 Nov (no cache for `cargo-deny`) | 5 min 36 s; `cargo install cargo-deny` alone 1 min 52 s |
| The build the check needs: release profile with thin LTO and one codegen unit, wasm-bindgen CLI at the lock's version | shares no artifact with the dev-profile `rune` job; built here in 251 s on 4 shared cores with 2 jobs and a warm local compile cache (not a CI figure; the CI time was **not measured**, the job has not run on a runner) |
| Commits on `origin/develop` at `9f0de52b` dated 26 Nov 2026 or later (219 in all) that touch `frontends/rune/` | 29 |
| The same 219 commits that touch `crates/` (any crate; the Rune workspace links 22 of them) | 137 |

The reasoning: a release build with its own tool install would add minutes to the `rune` job that every Rune pull request waits for, and the cache of that job does not hold a release wasm; so the check is its own job. It starts for a pull request that changes what the wasm links under `frontends/rune/` (since 2 Dec 2026: `apps/`, `crates/ui/`, the canvas, the os and core crates, the pin and the manifests; not tests, goldens, notes or the panels no app links yet; before that, any change under `frontends/rune/`: 29 of the 219 commits, 13%) and not for every change to a core crate (137 of 219, 63%), which would build a 12 MB wasm for most pull requests; a growth that comes through a core crate is caught the next night by the nightly job, against the committed baseline, with the cost of a day's delay. The nightly job also saves the compile cache (key `rune-wasm`) that the pull request workflow reads. `edited` is in the trigger list of the pull request workflow because the reason is read from the description and `ci.yml` has no `edited` (an edit would rerun every job there); an edit that did not change the body does not rebuild. A description edit restarts `pr checks` too, as `AGENTS.md` says: write the line when the pull request is opened.

**Run here, not in CI.** The unit tests (`size-budget.test.mjs`, 12 cases when this was written, more since; after 7 Dec 2026 its numbers are those of the 5,500,000 budget and one case holds that a wasm between the old and the new budget passes: growth 4.9%, exactly 5%, 5.1%, over the budget with and without a reason, a baseline raised, the base's budget winning, a changed budget, no baseline on the base, no baseline anywhere, the reason line and its comments); the check on the real build; a dry run of the pull request steps against the committed baseline with a made-up size (8% over: fails without the line, passes with it, fails with the line in an HTML comment; a base ref that does not exist: exit 2); the install step's version test; both workflow files read as YAML. **Not run:** either workflow on a runner, the cache keys, the `edited` path, a run on a real pull request diff.

## 2. Load times (box 2)

`frontends/rune/apps/web-rune/scripts/load-times.mjs` (see its header and the `AGENTS.md` entry). Definitions, so that the numbers mean one thing:

- **first**: Rune, the time from navigation start to the first frame the app draws (the `on_frame_drawn` hook); legacy, the time to the first row of the Layers panel in the DOM. These are two different events (the legacy page has no frame hook): read them side by side, not as a ratio.
- **interactive**: the time from navigation start until a click on a box of the canvas is answered. Rune: the first frame whose tree has the selection overlay. Legacy: the Layers row of that node gets `data-selected`. **These are not the same event**: Rune's is a frame that has been drawn with the overlay in it, legacy's is a change of the DOM that comes before Pixi has painted the selection on the canvas, which favours the legacy client by about one frame (16 ms at 60 Hz, more on software GL); the legacy page has no frame hook to close the gap, so every ratio below is a little kinder to legacy than a like-for-like one would be. The script clicks 100 ms apart from the first sign on, so the figure has up to about 100 ms of resolution above the earliest possible answer. Both pages show the same four nodes (`tools/snap/scenes/fixture.json`; the legacy file gets them over REST).
- **cold**: a new browser profile and the cache disabled. **warm**: a profile that loaded the page once (unthrottled, not measured), two seconds of idle, then a plain second navigation with the cache on.
- **4G**: CDP `Network.emulateNetworkConditions`, 9 Mbit/s down, 1.5 Mbit/s up, 170 ms latency. It does not slow a WebSocket, so the legacy page, whose file comes over its socket, is not charged for 4G; the Rune page has no socket yet (E8.4.2), so its load will gain one round trip. No CPU throttle.
- Both clients are served by the same static server with gzip level 9 and an hour of `max-age`, not by `vite preview` (no compression); the legacy page is the production build of `apps/web` behind a proxy of `/v1` to an in-memory `meldframe-server` started with a made-up token.

**N = 7 runs per cell**, one process, one machine, 1280 by 800 at 2x, headless Chromium with software GL. Times in milliseconds (min / median / max); transfer is the median of the bytes that had arrived 300 ms after the page was interactive.

| Client | Network | Cache | first | interactive | transfer |
|---|---|---|---|---|---|
| Rune | unthrottled | cold | 645 / 682 / 1110 | 733 / 765 / 1213 | 5,050,188 B |
| Rune | unthrottled | warm | 663 / 756 / 836 | 761 / 877 / 962 | 0 B |
| Rune | 4G | cold | 5842 / 6409 / 6913 | 5920 / 6541 / 7033 | 4,602,354 B |
| Rune | 4G | warm | 745 / 930 / 1109 | 848 / 1143 / 1262 | 0 B |
| Legacy | unthrottled | cold | 264 / 300 / 312 | 355 / 421 / 1208 | 1,378,280 B |
| Legacy | unthrottled | warm | 195 / 252 / 273 | 238 / 316 / 1227 | 2,827 B |
| Legacy | 4G | cold | 2321 / 2353 / 2360 | 2362 / 2390 / 2395 | 1,377,785 B |
| Legacy | 4G | warm | 399 / 425 / 490 | 443 / 549 / 1557 | 2,827 B |

The transfer column counts what had arrived 300 ms after the page was interactive: the 4G cold figure for Rune (4.60 MB) is below the unthrottled one (5.05 MB) because the Inter font files, which load after the first frames, had not all arrived by then on the slow link. The wasm is in both.

**Ratio of the medians of `interactive`, Rune over legacy, next to the proposed bar of 1.5:**

| Network | Cache | Rune / legacy | Against the proposed bar of 1.5 |
|---|---|---|---|
| unthrottled | cold | 765 / 421 = 1.82 | over |
| unthrottled | warm | 877 / 316 = 2.78 | over |
| 4G | cold | 6541 / 2390 = 2.74 | over |
| 4G | warm | 1143 / 549 = 2.08 | over |

**Owner:** the bar (no worse than 1.5 times the legacy client's time to interactive) is the owner's to confirm or change; nothing here decides it. The numbers say that on this machine the Rune build is over 1.5 in all four cells, and the fastest of its 7 runs in each cell is slower than 1.5 times the legacy median of that cell (the closest is 4G warm: 848 ms against 823 ms), so the spread of these runs does not change the reading. What dominates: on 4G cold the 4.6 MB of gzip the Rune page loads against 1.4 MB of the legacy page (the wasm alone is about 4.5 MB); unthrottled, the time to compile and start a 12.6 MB wasm, which a warm cache does not shorten (a warm run is not faster than a cold one in the median: the HTTP cache saves the transfer, not the compile). The legacy outliers (1.2 to 1.6 s) are 2 of 7 runs in three of its cells and are in the max column; they were not investigated.

**Not run or not comparable:** a real GPU (software GL draws the first frame much more slowly than hardware would, and legacy and Rune are charged differently for it), WebKit, Firefox, a slower CPU, a real phone, a production host with brotli (gzip was used, which is what the budget counts), a Rune page with the socket of E8.4.2, the legacy dev server of `just web` (not what a user would load).

## 3. The first wheel after idle, frames at rest, pan and zoom (box 3)

`frontends/rune/apps/web-rune/scripts/wheel-and-frames.mjs` (see its header and the `AGENTS.md` entry).

### 3.1 The first wheel (anomalyco/rune#2549)

`wheel` rests with no input, sends one real wheel event (Chromium's own input path, trusted), and times it from the page's `event.timeStamp` to the first frame whose tree shows its effect (the selection overlay of the selected box moves for a pan and scales for a zoom; the frame time is the app's `on_frame_drawn` hook). A second wheel follows 100 ms after the frame of the first. The defect rule is C9 of `docs/spikes/rune-desktop-spike.md` applied to a browser: the first latency over 100 ms and over three times the second, in at least one cycle. The spike of the Rune web target measured about 2,100 ms (ADR-0027); that number is the spike's and was not reproduced.

Chromium 158, headless, software GL, 1280 by 800 at 1x, a fresh page for each cycle, the box of the 4-node scene of the page selected first (not the 5,000-node file). Times in ms, one entry per cycle. **This is weaker than what the spike note asks for** (C9: ten cycles for each rest time of 5, 30 and 60 s on the 5,000-node file): 3 cycles per rest time for pan and 2 for zoom, on the small scene.

| Gesture | Heartbeat | Rest | Cycles | First wheel | Second wheel | Defect rule |
|---|---|---|---|---|---|---|
| pan | none | 5 s, 30 s, 60 s | 3 each (9) | 20 17 17 / 18 23 6 / 21 12 10 (median 17.3, max 22.6) | 8 20 9 / 7 10 11 / 17 6 16 (median 9.6, max 20.1) | not met in 9 cycles |
| zoom (Ctrl and the wheel) | none | 5 s, 30 s, 60 s | 2 each (6) | 27 23 / 28 32 / 24 35 (median 27.0, max 34.7) | 35 36 / 31 11 / 24 32 (median 31.4, max 36.2) | not met in 6 cycles |
| pan | pan1 every 1 s (the app is not idle) | 5 s, 30 s, 60 s | 3 each (9) | 19 31 18 / 37 24 13 / 27 32 25 (median 25.1, max 37.4) | 11 8 21 / 18 17 18 / 13 16 17 (median 16.6, max 20.6) | not counted: the app drew a frame every second, so this is not a wheel after idle; it is here only for the cost of the heartbeat |

**What this shows, and what it does not.** In the 15 cycles with no heartbeat (9 pan and 6 zoom, so the app really was idle) the first wheel after 5, 30 and 60 s of rest was drawn within 6 to 35 ms, never over 100 ms and never over three times the second wheel (it was often a few ms slower than the second); the C9 rule did not fire, and no wheel failed to show its effect. That is **15 cycles on the small scene in headless Chromium with software GL, a weaker run than the spike's, and it does not show that the defect is absent**: it was not seen here, and nothing is said about a real GPU, a headed browser, WebKit or Firefox (ADR-0027 does not say where the spike saw it; the idle time of the spike is not on record either). The latency is also measured to the app's `on_frame_drawn` hook, which fires before the frame is **presented** (3.3 shows the main thread stalling after the hook on software GL), while the defect is a frame that presents late: a late present that does not delay the hook is invisible to this measurement. A late present would show in a screen recording or a frame timeline of a real browser, which was not run. The script now counts a wheel that never showed its effect within 20 s as the defect; none did.

### 3.2 Frames at rest, and what a heartbeat costs

`rest` counts the frames drawn in a window with the page untouched, after the box was selected and 2 s were left for the start-up to settle. The spike counted 4 frames in 180 s, all at the start. A heartbeat is a page-side timer that sends the app an event; three kinds were tried and **draw no frame** (a resize of the window, a pointer move over the canvas, a wheel event with no delta: 10 beats in 10 s drew 1, 2 and 1 frames, the same as no beat), so in these runs only a real change drew a frame. So the heartbeat that was measured, `pan1`, pans the camera by one pixel right and then left.

| Window | Heartbeat | Frames drawn in the window | Per minute |
|---|---|---|---|
| 60 s | none | 1 (462 ms into the window, 2.5 s after the click) | 1 |
| 180 s | none | 1 (139 ms into the window) | 0.3 |
| 60 s | pan1 every 5 s (12 beats) | 13 | 13 |
| 60 s | pan1 every 1 s (60 beats) | 61 | 61 |

**With no heartbeat the page drew 1 frame in the window, not 0: that does not meet the strict C6 line (no frame in 60 s after the first paint), and the cause of that frame is not known** (it came 0.1 to 0.5 s into the window, about 2 to 2.5 s after the click and after about 34 frames of start-up; the reviewer of these scripts reproduced it at about 370 ms into the window; it was not traced). The spike's 4 frames in 180 s, all at the start, are not reproduced either: here the one frame is not at the start. A heartbeat costs one frame per beat, exactly, and the rest of the build stays at about zero. It adds no latency worth the name here (the first wheel moved from a median of 17.3 ms to 25.1 ms with the 1 s beat, both far under a frame at 60 Hz plus a margin), but it also fixed nothing, because the defect did not occur to be fixed. Per frame at this scene size the cost is the draw: at 5,000 nodes a software GL frame is about 90 ms (3.3), so a 1 s beat would spend about 9% of the main thread's time on frames at rest on this machine (90 ms of stall per frame over a 1 s beat: arithmetic from 3.3, not a measurement at rest); on a real GPU it would be much less and was not measured. The `pan1` also moves the view by a pixel and back. The cost in battery on a laptop, and what a background tab does with the beat, were not measured.

### 3.3 Pan and zoom frame times against C4

`frames` pumps wheel events from inside the page, one tick per frame the app draws (the next event goes in a new task as soon as the hook of the frame has run, so input is continuous), over a grid of 5,000 and of 20,000 nodes that all lie in the window at the home camera (one page frame, no clipping; **not** the file of `tools/hit-perf.mjs`, which cannot be seen whole at the home camera). Pan is 8 plain wheel events of 40 px one way and 8 back (25% of the window width); zoom is Ctrl and the wheel, 10 events in and 10 out at 7% each. 300 ticks for each cell. A gap is the time between two calls of the hook; the browser's own `requestAnimationFrame` gaps over the same run are beside it. C4 reads: no frame over 20 ms in at least 300 ticks, p95 at most 18 ms, and a 4x CPU throttle run free of dropped frames, on a real GPU path.

**Software GL, not a real GPU. These numbers do not show that C4 passed, and they do not show that it failed on a GPU.** Chromium 158, headless, SwiftShader, 1280 by 800 at 1x, N = 300 ticks per cell, gap times in ms.

| Nodes | Gesture | CPU | Gap p50 | Gap p95 | Gap max | Gaps over 20 ms | rAF gap p95 / max | Event to frame p50 / p95 |
|---|---|---|---|---|---|---|---|---|
| 5,000 | pan | none | 92.0 | 115.3 | 140.7 | 299 of 299 | 116.7 / 133.4 | 8.0 / 14.7 |
| 5,000 | zoom | none | 91.4 | 104.9 | 133.3 | 300 of 300 | 100.1 / 133.4 | 7.1 / 9.4 |
| 20,000 | pan | none | 150.8 | 167.2 | 188.7 | 299 of 299 | 166.7 / 183.4 | 22.5 / 26.6 |
| 20,000 | zoom | none | 156.1 | 172.8 | 219.4 | 300 of 300 | 166.8 / 216.7 | 22.4 / 27.5 |
| 5,000 | pan | 4x | 130.8 | 150.7 | 169.2 | 299 of 299 | 150.0 / 166.7 | 35.1 / 46.1 |
| 5,000 | zoom | 4x | 126.5 | 146.3 | 174.3 | 300 of 300 | 150.0 / 183.4 | 31.2 / 43.3 |
| 20,000 | pan | 4x | 247.0 | 277.0 | 311.3 | 299 of 299 | 266.7 / 300.0 | 104.2 / 121.6 |
| 20,000 | zoom | 4x | 256.0 | 291.4 | 326.3 | 300 of 300 | 283.4 / 333.3 | 106.7 / 130.9 |

How to read it: the wait from an event to the frame the app draws is short (8 to 27 ms without throttling), but every gap between frames is about 90 to 170 ms, and the browser's own animation frames come at the same cadence. The hook runs when the app has drawn, before the GPU work is done, and the main thread then stalls for most of the gap, which lands in the next gap; the likely cause is software GL doing the frame on the CPU (the smoke test already shows WebGL driver warnings about a read-back stall), but the cause was not isolated. The page shows this machine's software rasteriser, which is the reason the C4 criterion asks for a real GPU path. The frame gaps are the evidence that Rune draws one frame per input event under continuous input and that the cost of a frame grows with the node count (a gap about 1.65 times longer for four times the nodes); they are not a statement about the speed of a user's machine. The 4x CPU throttle (CDP `Emulation.setCPUThrottlingRate`) raises the gaps by about 40% at 5,000 nodes and 65% at 20,000 and and the wait from event to frame goes to 35 ms and 105 ms (p50).

### 3.4 Recommendation for the owner on #2549

**Owner:** the decision (fix upstream, or mitigate here) is yours. What the numbers support, and no more:

1. **Do not add a heartbeat on this evidence.** The defect was not seen in the 15 idle cycles (no heartbeat) on headless Chromium with software GL, measured to the draw hook and not to the screen, a weaker run than the spike's; so there is nothing shown yet for a heartbeat to fix, and the price is fixed and known: one frame per beat (13 per minute at 5 s, 61 per minute at 1 s) against one unexplained frame in 60 s to 180 s at rest without it, which gives up the no-frames-at-rest result (C6) that the epic names (that result is itself not strictly met here, see 3.2).
2. **The measurement that decides it is on a real GPU in a headed Chromium and in Safari**, which this environment cannot run. `wheel-and-frames.mjs wheel --rests 5,30,60 --cycles 10` is the script; it prints whether the C9 rule fires. If it fires there, the next step is the same script with `--heartbeat 5000 --beat pan1`, then `rest --seconds 60`, and the cost to weigh is the second table of 3.2 against the latency of the first.
3. If it fires on Safari only, a heartbeat that runs only on Safari is cheaper than one for everyone, and fixing it upstream (the issue is anomalyco/rune#2549, not posted to or changed by this work) stays the better answer; nothing was posted upstream.
4. `pan1` is a page-side experiment. A real mitigation would live in the app (a redraw request that does not move the camera), which is a change to the Rune shell, not to the scripts, and was not made.

## 4. What stays open, and why no box is ticked

- **Box 1** needs the CI check to exist and to have run on a real pull request diff. The check, its rules, its tests and the two workflows exist; the workflows were never run on a runner, so the box stays open.
- **Box 2** asks for the times to the first Rune frame and to an interactive editor, cold and warm, throttled and not, recorded next to the React client's on the same machine. The numbers above are recorded next to the legacy client (the Svelte page that `apps/web` serves by default), **not the React client**: the React web client is the frozen S1 to S11 copies of E7.3 inside the same page, behind switches (`/?react=...`), and there is no whole React page to load. The comparison the box names does not exist, so the box stays open and the owner decides whether the Svelte page, which is what a user gets, is the right comparison.
- **Box 3** needs Chromium and WebKit and the C4 numbers on them. WebKit is not available here, the runs are software GL, and the first wheel decision is the owner's, so the box stays open.

## 5. The same measurements on the editor root (3 Dec 2026)

Everything above was measured on the bar (`?root=bar`: two buttons, a status line and the canvas). The editor has been the default root since #751, so a person who opens the page gets the editor. `load-times.mjs` and `wheel-and-frames.mjs` now take `--root editor|bar` (default `editor`; `--root bar` reproduces the old measurement). This section re-takes the numbers on both roots, one after the other on the same machine in one session, so that the two columns below are comparable with each other. **Nothing here decides a budget.**

**Machine.** The one named at the top (4 cores, Intel Xeon at 2.30 GHz, 16 GiB, Chromium 158.0.8127.36 headless from Playwright, ANGLE over Vulkan with SwiftShader: software GL, **not a real GPU**, Node 22.23.5), 1280 by 800, load times at 2x and frames at 1x as before. The machine was shared, so the spread is in the min and max. The build is the release build of this branch on `develop` at d83643a4 (`app_bg.wasm` 14,120,103 bytes raw; 4,991,519 bytes as gzip level 9 by `size-budget.mjs`, the measure of the budget, against the recorded baseline of 4,991,747: 228 bytes smaller, and 8,481 bytes under the budget of 5,000,000. The 4,949,916 that `build.sh` prints is Python's gzip, not the budget's measure). It is larger than the build the numbers of 2 to 4 above were taken on (12.6 MB raw, 4.53 MB gzip on 30 Nov). The bar's numbers below were taken again today, and they differ a little from the old ones (the bar's unthrottled cold `interactive` median is 782 ms against 765, its 4G cold 6391 against 6541, its warm medians 774 and 786 against 877 and 1143): that is a difference between sessions on a shared machine, and its cause was not established, so the old tables above and the bar's rows below are not to be read as one series.

**What is not the same measurement.** The editor and the bar differ in what the page draws, so a difference below is a difference of the roots and nothing else changed:

- The bar draws two buttons, a status line and a canvas of 1280 by 760 points. The editor draws the Layers panel (a row for every node), the Properties and Variables panels, the Activity tab, the tools, the feedback layer and a canvas of 708 by 800 points, which is what its panels leave at 1280 by 800.
- **First** is the first frame the app draws, on both. In a probe that is not committed the first clicks, up to about half a second after the first frame, did not select on either root, so the first frame appears to come before the scene has loaded; that was not checked any further. **Interactive** is the first frame with the selection overlay after clicks 100 ms apart. The same probe, also not committed, showed the click point selects the same box (50 by 40) on both roots.
- Neither root has a server: the page reads the scene file served beside it, as in section 2. The live editor, with its socket, is `smoke-live-editor.mjs`; its load is not a load time and was not measured here.
- The frames grid is laid out over the canvas the page has: 708 by 800 for the editor (read from its tree). The bar's grid is still laid out 1280 by 800 as before, but its canvas is 1280 by 760, so the reason for laying the grid over the canvas applies to the bar by 40 points too: the bottom 40 points of its grid (five per cent of the rows) lie outside its canvas. It was left as it was so that the bar's numbers stay the old measurement. The node density per point is therefore not the same on the two roots, and the number of nodes is.
- The legacy client was **not** run (no build of `apps/web` exists on this machine), so there is no new ratio against it.

### 5.1 Load times, Rune only, 7 runs per cell

Milliseconds, min / median / max; 7 runs per cell, no failures, no page error. The transfer is the same on both roots (5,521,828 B unthrottled cold, 5,073,994 B on 4G cold, 0 B warm).

| Root | Network | Cache | first | interactive |
|---|---|---|---|---|
| Editor | unthrottled | cold | 814 / 893 / 1564 | 999 / 1070 / 1741 |
| Bar | unthrottled | cold | 669 / 687 / 1130 | 765 / 782 / 1239 |
| Editor | unthrottled | warm | 591 / 610 / 645 | 754 / 765 / 802 |
| Bar | unthrottled | warm | 658 / 684 / 711 | 746 / 774 / 804 |
| Editor | 4G | cold | 6456 / 6502 / 6553 | 6590 / 6648 / 6690 |
| Bar | 4G | cold | 6296 / 6316 / 6324 | 6367 / 6391 / 6405 |
| Editor | 4G | warm | 607 / 630 / 721 | 777 / 805 / 899 |
| Bar | 4G | warm | 661 / 701 / 736 | 741 / 786 / 835 |

How the editor differs from the bar, in medians of `interactive`: 288 ms more unthrottled cold (1070 against 782, 1.37 times), 9 ms less unthrottled warm, 257 ms more on 4G cold (6648 against 6391, 1.04 times) and 19 ms more on 4G warm. On a cold start the editor is slower by about a quarter of a second, which is probably the time to build its larger tree for the first frame and to lay out its panels (not isolated); with a warm cache the two are the same within the spread. The warm `first` is earlier on the editor (610 against 684) and the cause was not looked into. The cold runs have one slow first run in each root (1564 and 1130 ms), in the max column.

For the owner's reading of the proposed bar (1.5 times the legacy client's time to interactive), the arithmetic with the legacy medians of 30 Nov (section 2: 421, 316, 2390 and 549 ms), which are **from another session, not a comparison made on this day**: editor 1070 / 421 = 2.54, 765 / 316 = 2.42, 6648 / 2390 = 2.78, 805 / 549 = 1.47; bar today 782 / 421 = 1.86, 774 / 316 = 2.45, 6391 / 2390 = 2.67, 786 / 549 = 1.43. They are printed for the arithmetic and not as a result: the legacy client was not measured again.

### 5.2 The first wheel and frames at rest

Fresh page for each cycle, the 50 by 40 box selected first, as in 3.1; the small scene (4 nodes), no heartbeat. The same weaker run than the spike asks for (3 cycles for each of 5, 30 and 60 s for pan and 2 for zoom, where the spike asks 10 on the 5,000-node file). Latency is to the app's draw hook, not to presentation.

| Gesture | Root | Cycles | First wheel (ms) | Second wheel (ms) | Defect rule (C9) |
|---|---|---|---|---|---|
| pan | Editor | 9 | min 9.5, median 23.2, max 32.8 | median 22.3, max 26.5 | not met |
| pan | Bar | 9 | min 11.0, median 15.5, max 25.4 | median 10.6, max 14.8 | not met |
| zoom | Editor | 6 | min 30.9, median 35.6, max 44.0 | median 40.0, max 74.8 | not met |
| zoom | Bar | 6 | min 22.0, median 26.4, max 33.3 | median 27.7, max 30.6 | not met |

The editor's first wheel is about 8 ms (pan) and 9 ms (zoom) slower at the median than the bar's, and its second wheel 12 ms (pan) slower and 12 ms (zoom) slower; the first wheel after rest was never slower than the second by the factor the rule asks for, on either root. The defect of anomalyco/rune#2549 was not seen on the editor either, which, as in 3.1, does not show that it is absent. At rest each cycle drew 1 frame in its window on both roots (as in 3.2). A 60 s window with no heartbeat drew 1 frame on the editor (at 347 ms into the window, 24 frames before it) and 1 on the bar (at 167 ms, 33 before); a 180 s window drew 1 on each (at 581 ms and at 1132 ms). The cause of that frame is still not known, and it is not 0, so the strict C6 line is not met on either root. The heartbeat runs of 3.2 were not repeated.

### 5.3 Pan and zoom frame times

Same pump as 3.3, 300 ticks per cell, no CPU throttle, over a grid of 5,000 and 20,000 nodes. Gap times in ms (the time between two calls of the draw hook); event to frame is the wait from an event to the hook.

| Nodes | Gesture | Root | Gap p50 / p95 / max | Event to frame p50 / p95 | Frames drawn for 300 ticks |
|---|---|---|---|---|---|
| 5,000 | pan | Editor | 630.7 / 724.1 / 788.9 | 562.9 / 635.8 | 300 |
| 5,000 | pan | Bar | 102.7 / 126.6 / 156.6 | 9.4 / 16.5 | 300 |
| 5,000 | zoom | Editor | 634.8 / 726.8 / 1277.7 | 566.6 / 653.2 | 324 |
| 5,000 | zoom | Bar | 96.8 / 115.0 / 142.0 | 7.6 / 11.6 | 301 |
| 20,000 | pan | Editor | 2690.2 / 3349.2 / 3923.1 | 2404.9 / 2915.7 | 300 |
| 20,000 | pan | Bar | 165.4 / 198.3 / 241.4 | 24.5 / 36.6 | 300 |
| 20,000 | zoom | Editor | 2415.7 / 2884.6 / 3391.8 | 2450.4 / 2915.9 | 592 |
| 20,000 | zoom | Bar | 164.6 / 190.5 / 204.1 | 23.9 / 35.5 | 301 |

No cell is stuck, the overlay moved in every one, and there was no page error. Software GL, not a real GPU: these numbers do not say that C4 passed or failed. **What they do say: on this machine a frame of the editor over a large file costs about six times (5,000 nodes) to sixteen times (20,000 nodes) what a frame of the bar costs, and the cost is in the app before the draw hook runs** (the wait from an event to the hook is 560 ms and 2,400 ms on the editor against 8 and 24 ms on the bar; on the bar the gap is almost all a stall after the hook, as in 3.3). The editor draws more frames than ticks in two cells (324 for the 5,000-node zoom and 592 for the 20,000-node zoom, against 300 ticks; the bar's are 301 in all four): something other than the wheel drew frames during those runs, and what was not looked into.

Where the editor's cost comes from, from one probe that is not committed (5,000 nodes, pan, 60 ticks, one run each, the same pump): with the Layers panel open the tree held 25,084 elements, five for each of 5,000 rows, and the gap p50 was 624 ms; with the Layers panel closed (Option+1) the tree held 78 elements and the gap p50 was 103 ms (p95 138); with the right card closed as well (Option+2) 42 elements and 100 ms (p95 117), which is the bar's 97 to 103 ms. So the Layers panel, which draws a row for every node and does not window its list, accounts for the whole difference at this size; the canvas itself costs what it cost on the bar. That is one run on software GL and says nothing about a real GPU, where the cost of the tree may weigh differently from the cost of the draw. What the owner might weigh (not decided here): a Layers list that draws only the rows in view would be the change that answers it; `docs/epics.md` E8.3.3 is where the layout lives.

Update, 3 Dec 2026: the Layers list now draws only the rows in view (`docs/epics.md` E8.3.3, ninth slice). Same pump, 300 ticks, one run each on this machine (software GL; runs differ by about 10 percent): the page's tree holds 274 elements at 100, 5,000 and 20,000 nodes (584, 25,084 and 100,084 before); at 5,000 nodes the gap is p50 109 / p95 132 ms (pan) and 110 / 131 ms (zoom), against 618 / 814 and 711 / 988 ms for the same pump on the build without the change (and the 631 and 635 ms of the table above, from another run), the bar's 103 and 97 ms; at 20,000 nodes p50 190 / p95 264 ms (pan) and 180 / 279 ms (zoom), against the 2,690 and 2,416 ms p50 of the table above. The 624 ms of the paragraph above is its 60-tick probe; the 618 ms here is a 300-tick run. The closed-panel probe of that paragraph was not taken again, and the share of the 20,000-node gap that is the app layer's own (`refresh_layers` builds a row for every node) was not separated. A focused row that the wheel scrolls out of the window loses the focus (measured, `docs/epics.md` E8.3.3). No C4 judgement: still software GL, not a real GPU.

**Not run:** the 4x CPU throttle runs of 3.3 on the editor, the heartbeat runs of 3.2, the first wheel on the 5,000-node file (the spike's condition), the legacy client, a real GPU, a headed browser, WebKit and Firefox, and the editor with a live server (a load time over the socket).
