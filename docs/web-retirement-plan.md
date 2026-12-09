# Plan: retire the old web front ends (E8.6.1)

Status, 29 Nov 2026. Refs ADR-0027, decision 45, epic E8.6. Docs only: this note decides nothing and removes nothing.

## What this is, and what it is not

ADR-0027 freezes the Svelte page and its React copies and says the desktop and the web move to Rune from the same view crates. This note is the list that E8.6.2 follows when the time comes: every legacy copy of a rule that moved into the Rust app layer in E8.1, every package that goes, the order, and the way back.

It is not a decision to remove anything. E8.6.2 starts only after the desktop parity gate (E8.3.12) and the web parity gate (E8.4.6) are green and the owner says go. Until then the freeze check (`npm run frozen`) keeps the old clients from growing, and a bug or security fix stays possible inside its allow-list.

## Order of removal, and why

1. **The React islands.** The React copies are the newer code, they are behind a switch (`/?react=...`) and the default page never needed them, so they go first and nothing else depends on them: the files under a directory named `react` or `react-pilot` (`apps/web/src/react-pilot/`, `apps/web/src/canvas/react/`, `packages/*/src/react/`), the `.tsx` files of the view packages, the `*Switch.svelte` files and the one-line hooks they have in `Editor.svelte`, `main.ts` and `shell.ts`, the React and Base UI dependencies, and the browser scripts that only ask the React copy (the `MELDFRAME_UI=react` branches, `pixels-e2e.mjs`, `pixels-activity-e2e.mjs`, `overlays-e2e.mjs`).
2. **The Svelte default page.** `apps/web` and the `.svelte` files of the view and kit packages (`web-activity`, `web-chrome`, `web-export`, `web-feedback`, `web-panels`, `web-shell`, `web-variables`, `web-variables-io`), with Bits UI and Svelte, Vite and the Tailwind plugin for the page.
3. **The consumers of the wasm bridge.** What is left in TypeScript once no page draws it: the engine and transport hosts (`web-link`, `web-transport`, `web-assets`, `web-input`), the models (`web-canvas`, `web-document`, `web-paint`), the tokens (`web-tokens`), and the tools that only serve them (`web-e2e`, `web-tools`). The generated TypeScript protocol (`packages/protocol`) goes with them if nothing reads it then; `tools/check-protocol.sh` and its drift check go with it. Whether the bridge crate (`meldframe-wasm`), `tools/build-wasm.sh`, `tools/check-wasm.sh`, `tools/wasm-smoke.mjs` and `tools/hit-perf.mjs` stay is decided in E8.4: the Rune web build links the app layer directly, so the bridge may have no reader left, but that is read from the web build and not assumed here.

Each step is its own pull request series, and each ends with the checks green and the freeze allow-list lowered by exactly what it removed.

## The legacy copy of each rule that moved in E8.1

Each row is a rule that now lives in the Rust app layer with its tests at the app seam, the TypeScript copy that was left in place and not rewired, and what is removed with it. The removal step is the step above that removes the file.

| Rule (item) | Rust home | TypeScript copy | Removed with | Step |
|---|---|---|---|---|
| Arrow key move (E8.1.1, `Action::Nudge`) | `layout::nudge`, key table rows `nudge` and `nudge-far` | `keyAction` (the `arrowKey` action) in `packages/web-document/src/edit.ts`; the `arrowKey` branch of `onKey` in `apps/web/src/Editor.svelte`; the `move-in-flow` row of `packages/web-shell/src/shortcuts.ts` and its check in `shortcuts.test.ts`; the arrow key checks of `packages/web-e2e/scripts/layout-interaction-e2e.mjs`. `Action::ArrowKey` stays in the app layer until the last of these is gone, and goes after step 2. | the Svelte editor and the shell package | 2 |
| Key input and the shortcut sheet (E8.1.1, E8.1.5, `Action::Key`, `keys/`) | `meldframe_app::keys` (table, decisions, sheet) | `packages/web-shell/src/keys.ts` and `shortcuts.ts` with their tests, and the handlers in `apps/web/src/Editor.svelte` | the shell package | 2 |
| Palette entries and ranking (E8.1.5) | `palette/` | `packages/web-shell/src/palette.ts` and `palette.test.ts` (the 23 cases that were ported), and the palette components in both copies | the shell package and its React copy | 1 and 2 |
| Creation and resize geometry (E8.1.2, `Action::Gesture`) | `layout/draw.rs`, `handle.rs`, `resize.rs` | `resizedBox`, `drawnBox`, `containerFor`, `createActionFor`, `resizeActionFor` and `resizePreviewFor` in `packages/web-document/src/edit.ts`, and the draw and handle code of `packages/web-canvas/src/interaction.ts` | the document and canvas models | 3 |
| PNG plan and capture decisions (E8.1.3, `export/raster.rs`, `png.rs`) | `meldframe_app::export` | `pngPlan` and `pngText` in `packages/web-export/src/png.ts`; `planCapture` in `packages/web-document/src/capture.ts` with `capture-serve.ts`; the drawing code of `apps/web` that reads them | the export package, the document model, the Svelte page | 2 and 3 |
| Camera, viewport and zoom (E8.1.4 part 1, `Action::Camera`) | `meldframe-camera`, `canvas_overlay.rs` | `packages/web-canvas/src/camera.ts` and `overlay.ts`; `packages/web-shell/src/zoom.ts` | the canvas model and the shell package | 2 and 3 |
| Pointer state machine (E8.1.4 part 2, `Action::Pointer`) | `pointer_machine` | the `Interaction` pointer machine in `packages/web-canvas/src/interaction.ts` and its tests | the canvas model | 3 |
| Redraw when the scene changed (E8.1.6, `scene_epoch`, `hit_index_epoch`) | `scene.rs`, `hit.rs` | the redraw rule of `packages/web-link/src/engine.ts` (`readScene` parses the whole scene JSON after any effect); the bridge does not expose the epochs | the link host | 3 |

Two rules keep a TypeScript piece on purpose and are not removals: the text measurer (E8.1.7) is a host seam, so `apps/web/src/canvas/pixitext.ts` goes with the page and the Rune measurer takes its place in `meldframe-text-rune`; and the tokens (`packages/web-tokens`) are read by the web styles only, so they go with the page, while the Rust tokens (`crates/ui/meldframe-ui/src/tokens.rs`) stay.

### The copies that #321 and #323 left in TypeScript

Issues 321 (limits, presets and enums copied from Rust) and 323 (validators of server answers) moved the rule into the app layer with tests first, and did not rewire the frozen web clients, so a few TypeScript copies stay until the step that removes their package. Each is a legacy copy and not a bug; none may grow (`npm run frozen`), and none is to be rewritten to read the Rust value, because the client that would read it goes away.

| Copy that stays | Where | Rust home | Removed with | Step |
|---|---|---|---|---|
| `MAX_COLLECTIONS`, `MAX_MODES`, `MAX_VARIABLES` | `packages/web-variables/src/manage.ts` | `AppState.manage.limits` (`ManageLimits`, `crates/core/meldframe-app-model/src/manage.rs`; asserted by `crates/app/meldframe-app/tests/state_limits.rs`) | `web-variables` | 2 |
| `IMPORT_CAP` | `packages/web-variables-io/src/io.ts` | `AppState.limits` (`AppLimits`, `crates/core/meldframe-app-model/src/limits.rs`: the most variables an import takes) | `web-variables-io` | 2 |
| `EXPORT_MAX_PIXELS` | `packages/web-document/src/export.ts` | `AppState.limits.export_max_pixels` (`AppLimits`; the constant is in `crates/core/meldframe-app-model/src/raster.rs`) | `web-document` | 3 |
| `PRESETS` (frame sizes) | `packages/web-shell/src/presets.ts` | `AppState.limits.presets` (`FramePreset::table`, `crates/core/meldframe-app-model/src/preset.rs`) | `web-shell` | 2 |
| the re-declared `Tool`, `RightTab` and `NodeKind` | `packages/web-shell/src/palette.ts`, `packages/web-canvas/src/scene.ts` | the generated protocol types (`tools/check-protocol.sh`) | `web-shell`, `web-canvas` | 2 and 3 |
| `parseFrame` (its `event`, `resync` and `captureRequest` frames) and the checks of a loaded file | `packages/web-transport/src/shell.ts`, `packages/web-document/src/file.ts` | `Action::Wire` covers the batch, checkpoint and asset answers and the `batch`, `touch` and `checkpoint` frames (`crates/app/meldframe-app/src/answers/wire.rs`); the other frames and the file load were not moved | `web-transport`, `web-document` | 3 |
| the tests that read Rust source text | `presets.test.ts` (`web-shell`), `manage.test.ts` (`web-variables`), `io.test.ts` (`web-variables-io`), `notices.test.ts` (`web-document`) and `view.test.ts` (`web-activity`) | they keep the copies above in step | each with its package | 2 and 3 |

One difference from the text of issue 323 is a decision and not a gap: the Rust side of an answer **ignores a field it does not know** (test `a_field_the_app_does_not_know_is_ignored_in_a_page_a_row_a_review_and_a_frame`) where the issue asked for `unavailable`. A server that adds a field must not break a client that is older than it, and the shape that matters (types, bounds, the actor and code made safe) is still checked. The action is `Action::Wire`, not `BatchesAnswered`.

## Packages

| Package | Kind | `.svelte` files | `.tsx` files | Goes in step |
|---|---|---|---|---|
| `apps/web` | bin | 23 | 5 | 1 (`react-pilot`, `canvas/react`), then 2 |
| `packages/web-activity` | view | 5 | 7 | 1, then 2 |
| `packages/web-chrome` | kit | 13 | 18 | 1, then 2 |
| `packages/web-export` | view | 3 | 4 | 1, then 2 |
| `packages/web-feedback` | view | 5 | 7 | 1, then 2 |
| `packages/web-panels` | view | 13 | 20 | 1, then 2 |
| `packages/web-shell` | view | 5 | 4 | 1, then 2 |
| `packages/web-variables` | view | 7 | 9 | 1, then 2 |
| `packages/web-variables-io` | view | 4 | 6 | 1, then 2 |
| `packages/web-link`, `web-transport`, `web-assets`, `web-input` | host | 0 | 0 | 3 |
| `packages/web-canvas`, `web-document`, `web-paint`, `web-tokens` | model | 0 | 0 | 3 |
| `packages/web-e2e`, `packages/web-tools` | tool | 0 | 0 | 3, after the Rune counterparts of `docs/rune-parity.md` exist |
| `packages/protocol` | proto | 0 | 0 | 3, if nothing reads it |

The counts are those of the tree on 29 Nov 2026 (`.svelte` and `.tsx` files, tests included) and are only to size the work; `npm run frozen` is the authoritative count. What stays: `tools/fidelity-oracle`, which keeps Playwright and Chromium for the fidelity oracle, and the Rune workspace.

## What changes beside the packages

- `AGENTS.md`: the entries of the web client, its browser scripts, the React pilot switches, the freeze check and the boundaries check go or shrink; the Rune entries stay. `docs/architecture.md`, ADR-0008 and ADR-0026 get status notes (E8.6.2).
- The freeze allow-list (`packages/web-tools/frozen-allow.json`) is empty at the end, and so is `packages/web-tools/boundaries-allow.json`; the `xtask/size-allow.toml` entries of the removed packages go.
- CI: the `checks (web)` job of `ci.yml` and its Gitea copy, the web parts of `nightly.yml`, and the web part of `cargo xtask ui-literals` are removed or reduced to what is left; `just web` and the web parts of `just test` and `just check` go.
- The `npm` toolchain is removed or reduced to what the oracle tool needs.
- `docs/react-web-plan.md` gets a final status note; the design pages (`/?tokens`, `/?states`, `/?layout`) have a Rune counterpart or go with the page.

## The way back

Before step 1 a tag marks the last release that has the web client. Each step is a series of small pull requests that leave the previous state in git history, so a step is reverted by reverting its series, and the whole removal by checking out the tag. The pull request of each step writes the tag and the revert order in its description (E8.6.2).

## Audit of 9 Dec 2026

Decision 58 stopped the development of the Svelte and React clients; it did not remove them, and nothing in the tree has removed them since. The preconditions of this plan are not met, so no step starts:

- The desktop parity gate (E8.3.12) and the web parity gate (E8.4.6) are not green in `docs/epics.md`, and WebKit and Firefox have not run the Rune web build.
- The owner has not said yes to any step.
- The legacy client still holds capabilities the Rune front end lacks: the sign-in gate and the Connected agents and Approvals screens (`packages/web-access`, ADR-0022 slice 19b; the Rune build is made with the `access` feature off, see the `access` entry of `AGENTS.md`), and the editor served by `meldframe-server` itself from `MELDFRAME_WEB_DIR` (the Rune web build has its own development proxy and no served path).
- The wasm bridge (`meldframe-wasm`) has no consumer but the legacy page, and about a dozen legacy tests read Rust files by path, so a Rust crate cannot be renamed or merged before the step that removes them without editing those tests (the round 2 plan of `docs/crate-merge-plan.md` lists them).

What the legacy client is on 9 Dec 2026, from `npm run frozen`: about 8,800 lines in 109 React files, about 4,450 lines in 60 Svelte files and 21 workspace packages (views, hosts, models, tools). None of it grows.

What can be decided now and what cannot: step 1 (the React islands, never the default page) could go before the parity gates, because the Svelte page stays the default and nothing is lost for a person; that is the owner's call and the plan does not assume it. Steps 2 and 3 wait for both gates, and a Rune screen for access (the first item above) is the one piece of product work they need.

## Open for the owner

- Whether to keep the Svelte default page until the Rune web build reaches parity (E8.4.6), or to switch the default earlier and remove step 2 sooner. The plan assumes the first.
- Whether the bridge crate and its scripts stay for the Rune web build (step 3).
- The date of the tag, and who runs the removal series.
- Whether step 1 may go before the parity gates (see the audit of 9 Dec 2026).
