# Rune parity checklist: desktop (E8.3.12) and web (E8.4.6)

Status, 30 Nov 2026: a skeleton. It lists every browser script of the legacy web client and what each one asks, and it ticks
nothing: no row is green. It exists so that the two parity gates of `docs/epics.md` can be measured, row by row, and so that no
script can be dropped without a line saying so. Written for E8.3.12 box 1 (this file is the checklist that box asks for) and for
E8.4.6 (the web column); neither box is ticked by this file, because the rows are not filled.

Sources: E8.3.12, E8.4.6 and E8.6.1 of `docs/epics.md`, ADR-0027, `docs/web-retirement-plan.md`, and the header comment and the
steps of each script (`git ls-files 'packages/*/scripts/*'`, at develop commit `9f0de52b`). A cell says what the script says it
asks, read from its header; where a header and the steps could differ, the header is followed and the cell is short.

## Purpose

The Rune front end is meant to replace the Svelte and React web clients (decision 45). The legacy clients are checked by browser
scripts, each of which asks a set of questions of a real browser. The gate is that every one of those questions has an answer
for Rune, on the native desktop (E8.3.12) and in the Rune web build (E8.4.6), or has a written reason why it does not apply.
This file is the list of questions and the place where the answer is recorded. It is not a test and runs nothing.

## Columns

- **Script**: path under `packages/`. A dagger (†) marks the scripts that E8.3.12 box 1 names ("the editor, layout interaction,
  variables, manage view, import and export of variables, export, activity, checkpoints, image fill, border, shadow and ellipse
  scripts each have a Rune counterpart"): those cannot be marked not applicable. There are 13 daggers and E8.3.12 box 1 lists 12 things because Border is marked on two scripts (`border-e2e`, `border-remove-e2e`) and "import and export of variables" on one (`io-e2e`).
- **What it asks**: the questions of the script in one line, from its header.
- **Legacy result**: where the legacy answer comes from. `S+R` is a run on the Svelte page and a run on the React page
  (`MELDFRAME_UI=react`); `one` is a single run, because the script has no React switch.
- **Rune counterpart**: blank, or the Rune test or script that asks the same question. A test is named only when its code was
  read and asks the same question; it says which part of the script's questions it covers. `related` names something close
  that does not ask the same question.
- **Desktop** and **Web**: the status (below).
- **Not applicable (proposed)**: a reason, written for the owner to accept or reject. The status stays `open` until the owner
  accepts it.

## Statuses and how a row turns green

- `open`: no Rune test asks the questions of the row, or none was run.
- `partial`: a Rune test asks some of the questions, named in the counterpart column; the rest has no test. It is not green.
- `green`: every question of the script is asked by a Rune test that ran and passed. For `Desktop`: in the Rune workspace
  (`cargo test` or `meldframe-snap`, on the desktop shell). For `Web`: through the Rune web build (`apps/web-rune`), in Chromium
  and in WebKit, both run (a run in Chromium alone is not green). The result is written next to the row (test name, date, commit,
  browser and version).
- `n/a`: the owner accepted the reason in the last column. A script named with a dagger cannot be `n/a`.

A `partial` row names tests that exist. This file records no run of them (no result, date or commit), and the three
`apps/desktop/tests/net.rs` tests it names print SKIPPED without `MELDFRAME_SERVER_BIN` (the shell's network half needs the server
binary).

A row is never turned green by a count of passing checks, by a golden that nobody read against the script's questions, or by a statement. A change that turns a row green says which questions of the script it covers, one by one. No row is `green` today.

## Who declares parity

The owner. This file lets the owner see the distance; it does not decide it. E8.3.12 box 3 (the demo and the decision to
continue to E8-E) and E8.4.6 (the owner declares the Rune web build at parity or better than the React web client) are the
owner's. Neither this file nor an agent writes "at parity".

## Rows: browser scripts

How to run each script is in its header; most need a development server, the WASM bridge and Playwright.

| Script | What it asks | Legacy result | Rune counterpart | Desktop | Web | Not applicable (proposed) |
|---|---|---|---|---|---|---|
| web-chrome/overlays-e2e | Tooltip and Menu of the chrome against the same questions: delay and skip window, label and shortcut, Escape and leave, keyboard focus, arrows, a disabled row, Enter or click on a row, focus return, a row that opens a dialog, placement; the real shell on `/?layout` | S+R | none (E8.3.1 tooltip, menu, dialog) | open | open | |
| web-chrome/states-e2e | Tab through `/?states` in both themes: focus ring (2 px, offset 2 px), 24 px hit area, a name on every icon-only button, disabled opacity, the drawn focus state equals the real one | S+R | none (E8.3.1 six control states) | open | open | |
| web-e2e/border-e2e † | Pixels of the canvas at the bands of an inside, a centred and an outside border on a rounded box and an ellipse, over a child, under a clip and under an opacity, and in a capture | one | none (C3 paint probes) | open | open | |
| web-e2e/canvas-e2e | Canvas harness: paints frame fill and background with WebGL; a click selects; a drag reports world deltas and a final intent; Escape cancels a drag; a handle drag reports a resize intent; the wheel pans, Ctrl+wheel zooms around the cursor within limits; a two-pointer pinch zooms and moves no node; hover reports the node under the pointer; the canvas follows its host's size; devicePixelRatio 2; paints without WebGL; no listener left after three mounts | S+R | partial. Desktop: `apps/desktop/tests/headless.rs` `a_click_on_the_canvas_selects_what_the_app_layer_finds_under_it`; `canvas.rs` (a press through the camera, wheel and pinch as camera actions, the size sent to the app layer); `canvas_overlay.rs` (hover, a handle drag preview, a cancelled drag leaves the file as it was). Web: `web-rune/scripts/smoke.mjs` (a click selects the box). Not asked by any Rune test: zoom limits, two-pointer touch pinch, devicePixelRatio, a fallback without a GPU context, listeners after remount | partial | partial | |
| web-e2e/canvas-perf | Frame time of the canvas with generated scenes of N nodes, headless Chromium on the software renderer, prints JSON | one | related: `meldframe-measure c4` prints a headless CPU cost that the spike note says is not criterion C4; no frame monitor yet. Web budget: E8.4.4 | open | open | |
| web-e2e/canvas-shot | Pictures of the canvas harness for a person to look at (development aid) | one | none | open | open | asserts nothing: it takes pictures |
| web-e2e/editor-e2e † | The editor against a real server: connects and shows the saved file; an agent's change appears; a click selects; a drag moves and one undo restores; resize is one change; R draws one node; Delete and undo; double click on text edits (commit, undo, Escape); the panels by name; typed values, invalid put back, opacity as a percent; tool buttons and keys; 24 px buttons; a refused delete shows a notice; another actor's change and its marker; an agent's capture over MCP; the server goes away and comes back; image fill fit; a frame preset; the Variant button | S+R | partial. Desktop: `apps/desktop/tests/net.rs` `the_window_loads_the_file_and_goes_live`, `a_click_selects_and_move_reaches_the_server_and_comes_back_confirmed`, `a_cut_socket_shows_as_offline_and_a_change_made_meanwhile_arrives_after_the_reconnect` (all skip without `MELDFRAME_SERVER_BIN`); `headless.rs` (a click selects, Move and Undo). Web: `smoke.mjs` (a click selects). The other questions (drag, resize, draw, delete, text edit, panels, capture, presets, variant) have no Rune test | partial | partial | |
| web-e2e/ellipse-e2e † | Ellipse tool: key E and the tool bar button; a drag makes one ellipse node with the defaults; the selection; one undo; the pixels of the pill; the button as a keyboard or screen reader user meets it; the palette | S+R | none (the shell has no tool bar and no Ellipse tool) | open | open | |
| web-e2e/layout-interaction-e2e † | Interaction on a laid-out canvas: a drop above a sibling reorders and shows the insertion line; a drop on the page reparents; a handle on a hug frame makes the axis fixed; a north-west handle keeps the drawn origin; an arrow key along the flow moves one place; a block drag of several children; the x and y fields of a flow child are disabled; the layout switch is remembered | S+R | partial. Desktop: `canvas_overlay.rs` `a_drag_of_a_flow_child_shows_the_insertion_line_and_no_node_follows`. The rest has no Rune test (no fields, no switch; the reorder and reparent on release are not asserted) | partial | open | |
| web-e2e/m1-claude-demo | The M1 demonstration with a real MCP client (the `claude` CLI as the agent, the browser editor as the person): what the agent did from its tool calls, the file and the editor | one | the demo of E8.3.12 box 3, which the owner sees; no test | open | open | a demonstration with a real MCP client, not a test. Its release check (the Release section of `AGENTS.md`, when the MCP surface or the capture changed) runs on the legacy editor; when the web packages go (E8.6) the same flow must run on the Rune editor, which is what box 3 of E8.3.12 asks of the owner's demo. No script does that yet, so the release check has no replacement until one exists |
| web-e2e/m1-demo | The M1 demonstration of `docs/epics.md` in the browser editor against the real server, with a second token for an agent speaking MCP | one | the demo of E8.3.12 box 3; no test | open | open | as above: the flow is the M1 demonstration, and its release check moves with it |
| web-e2e/measurer-e2e | The host text measurer in Chromium with real Inter: a hug text box equals Pixi's width within 1 px, the weight reaches the width, the scene is laid out again once fonts load | one | related, not the same question: `meldframe-text-rune` tests and `meldframe-measure c2` ask Rune's measurer against Chromium's recorded table | open | open | only in part: the equality with Pixi's width goes with the web canvas (E8.6), but two of its questions survive in Rune web, which fetches the full Inter faces after the first frame: the hug text width agrees with the measurer the page uses (C2 asks it of Rune's measurer against Chromium's table), and the scene is laid out again once the fonts have loaded. Those two need an answer before this row is marked |
| web-e2e/shadow-e2e † | Pixels of shadows: hard (offset, spread, negative spread, order of two, radius, circle, clip, opacity) within 4/255; blurred against CSS within 20/255; at other zooms; in a capture at 1x and 2x; cut out of the node's own box | one | none (the painter draws no shadows; C3) | open | open | |
| web-e2e/shadow-perf | Frame time of a canvas full of blurred shadows (10, 100, 500 cards) against hard shadows and none, software renderer | one | none | open | open | |
| web-e2e/text-edit-e2e | A text being edited against a real server: the field, the notice of a node that someone else deleted while its field was open, the undo button; begin, commit and cancel are the app layer's | S+R | none (E8.3.8; C7 check K4 is the same question about a deleted node) | open | open | |
| web-e2e/token-loop-canvas-e2e | The canvas and the exported page draw the same bound values (fill, radius, opacity) within 4/255, after an import and after `setVariableValue` | one | none | open | open | |
| web-export/export-e2e † | The Export section and dialog: PNG at the scales with file name and pixel size, a scale over the area limit refused, the HTML and the report, copy, download, the dialog opened again on the HTML tab, an agent's change in the open dialog, Escape, the focus in and back | S+R | none (E8.3.7) | open | open | |
| web-feedback/feedback-e2e | What the editor says about itself: banners (connection lost, down, page no longer agrees with the file, canvas cannot start), the toast, the empty state of a file with no frame, the error page; sockets cut with Playwright | S+R | related: `headless.rs` `the_status_shows_the_connection_state_of_the_app_layer` (the status line only) | open | open | |
| web-panels/activity-e2e † | The Activity panel with a second token for an agent: lanes, batches with notes sent over MCP, touch rings, Accept, Needs review and Clear with the tab count, the refused review of the agent, Revert, checkpoints and Restore, a reload | S+R | none (E8.3.6) | open | open | |
| web-panels/border-remove-e2e † | Remove border: shown only with a border; one op, the command of the width field; the canvas; one undo; the focus on the width field; Enter on the button; an agent's command gives the same node | S+R | none (E8.3.4) | open | open | |
| web-panels/checkpoints-e2e † | Checkpoints against Postgres: a run start with no editor open, the list read on load, a manual checkpoint (name checked, field emptied), a reload keeps the list, a restore, a revert waits for its row, two editors see the same list | S+R | none (E8.3.6) | open | open | |
| web-panels/hostile-names-e2e | Rule U9: an agent writes node names with U+202E and U+200B and an actor outside the BMP; the Layers panel, the properties, the lane, the touch ring, the Export dialog, the saved file names and the error page | S+R | none (every view issue of E8.3 ships the scenario) | open | open | |
| web-panels/image-fill-e2e † | Image fill: PNGs uploaded through `POST /v1/assets`; the picker's tiles, keyboard, the fill on the server, the canvas, the fit, Change image, a failed thumbnail and Retry, one undo, Load more, another workspace sees none (SKIP without `MELDFRAME_OTHER_TOKEN`) | S+R | none (E8.3.4) | open | open | |
| web-panels/layers-e2e | The Layers panel: the rows list the nodes, a click selects, fold and unfold, the marker of who changed a node (SKIP without a second token) | S+R | none (E8.3.3) | open | open | |
| web-panels/pixels-activity-e2e | The Svelte and the React copy of the Activity panel, side by side on one file, compared pixel by pixel with tolerance 0 | one | none | open | open | compares the two legacy copies with each other; Rune has one copy, checked by its own goldens (E8.3.6) |
| web-panels/pixels-e2e | The Svelte and the React copy of the Layers, Variables, Properties, image picker, canvas (fitted, selected, zoomed, light theme, failed), the Variables manage dialog and the Import and Export variables dialogs compared pixel by pixel with tolerance 0 | one | none | open | open | as above (E8.3.3 to E8.3.5) |
| web-panels/properties-e2e | The Properties panel: fields send what is typed; a value the file does not take sends nothing and the field shows the file's value; Escape puts it back; a field is new for the next node; sections follow the kind of node; a section's own controls change the node and one undo restores it; fields follow an agent's change | S+R | none (E8.3.4) | open | open | |
| web-panels/properties-fields-e2e | Each field and control of the sections: Gap, Padding, Align and Justify, sizing, margins, Absolute position, radius, font size, fill type and gradient, border, shadow, the bind buttons and Detach chips; each read back from the server and undone once | S+R | none (E8.3.4) | open | open | |
| web-panels/text-style-e2e | Font weight and text alignment (pointer and keyboard), Clip content of a frame: the server, the canvas ink, one undo each, a value the file does not take sends nothing, a weight of 450 refused with 422, hit sizes and labels | S+R | none (E8.3.4) | open | open | |
| web-panels/variables-e2e † | The Variables panel and the mode switch: a frame bound to a variable, switching the mode redraws it on the canvas, the bind picker | S+R | none (E8.3.5) | open | open | |
| web-shell/layout-e2e | The layout at 1440x900 and 1280x800 in both themes: computed boxes of the Layers card, the right card, the tool bar, no overlap; Option+1, Option+2 and `?` | S+R | related: the tree goldens of `apps/desktop/tests/golden` cover the bar and the canvas only | open | open | |
| web-shell/palette-e2e | The New frame menu and the command palette on `/?layout` (boxes of the preset's size) and, on the editor, the Export entry and its focus, Ctrl+K over the Export dialog, in a field and in the text editor | S+R | none (E8.3.10) | open | open | |
| web-variables-io/io-dialog-e2e | The shell of the Export variables and Import variables dialogs: name and description, where the focus starts, Tab and Shift+Tab, the scrim and the scroll lock, the three ways to close, where the focus goes back to, keys typed in it are text | S+R | none (E8.3.1 dialog focus rules, E8.3.5) | open | open | |
| web-variables-io/io-e2e † | Export variables (the CSS text with the `:root` block and a rule per mode, follows a change, copy, download `variables.css`, Escape and focus) and Import variables (paste, one undo, the report, a second import refused, text with no variable, 51 variables refused, the file chooser, a file too large) | S+R | none (E8.3.5, E8.3.8) | open | open | |
| web-variables/manage-dialog-e2e | The shell of the Variables manage dialog: name and description, focus, Tab, scrim and scroll lock, the three ways to close, focus return | S+R | none (E8.3.1, E8.3.5) | open | open | |
| web-variables/manage-e2e † | The manage view: add a collection, a mode and variables; a name checked before anything is sent; rename of each of the three (one op, one undo, ids and bindings stay, focus back); the question before a removal with Detach and Cancel; one undo of a detach | S+R | none (E8.3.5) | open | open | |

## Files in the same folders that are not browser scripts

They are outside the count of E8.3.12 ("about 30"), listed so that none is dropped without a line. Each is a proposal for the owner.

| File | What it is | Proposed |
|---|---|---|
| web-e2e/token-loop-demo | The token loop over MCP, raw JSON-RPC, no browser | server and MCP questions that no front end changes: not applicable |
| web-e2e/token-loop-assert | Import to render agreement: exported CSS holds the values `get_variables` reads, no browser | as above |
| web-e2e/uteke-brand-demo | A demo aid that reads colours from a brand room and imports them; "not a test" in its header | not applicable |
| web-e2e/zoom, zoom.test | `withinReadout`: the tolerance a browser check gives the whole-percent zoom readout, and its test | goes with the checks that use it |
| web-panels/activity-helpers, pixels-helpers, png-helpers | Helpers of the scripts above | go with the rows that use them |
| web-tools/scripts/* (boundaries, frozen, licences, text-rules, ui-literals, each with a lib and a test) | Checks of the TypeScript packages | go with the packages (E8.6); `cargo xtask deps-check`, `ui-literals` and `size-check` read the Rune workspace too |

## Counts at this commit

36 browser scripts (the scripts that open Playwright), 13 of them with a dagger. Desktop: green 0, partial 3, open 33. Web:
green 0, partial 2, open 34. n/a accepted by the owner: 0; n/a proposed among the 36: 6 (`canvas-shot`, `m1-claude-demo`,
`m1-demo`, `measurer-e2e`, `pixels-activity-e2e`, `pixels-e2e`), none with a dagger.

## What blocks the gates

E8.3.12 needs E8.3.2 to E8.3.10 (the views, the text field, the palette) and the owner's demo. E8.4.6 needs E8.4.2 to E8.4.5
(browser I/O, the support matrix, the budgets, accessibility and the input method) and WebKit, which cannot run on the machines
that wrote this file. Until then most rows can only be `open`. To find a browser script that is not in this file, look up each
script that launches Chromium:

```sh
for f in $(git ls-files 'packages/*/scripts/*.mjs'); do grep -q "chromium.launch" "$f" && ! grep -q "$(basename "$f" .mjs)" docs/rune-parity.md && echo "missing: $f"; done
```

It prints nothing when every browser script has a row.
