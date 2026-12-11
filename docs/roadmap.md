# Roadmap

Planning map in the wayfinder shape: a destination, decisions so far, the frontier of open decisions, fog that cannot be specified yet, and what is out of scope. This map plans; it does not build.

## Destination

W1 built and through its gate (owner score 4/5 or better on 3 of 4 real screens), following the milestones and epics in `docs/epics.md`. First goal: milestone M1, backend, basic web editor and MCP connected end to end.

## Notes

- W1 means web editor plus MCP: model round 2, variables, export with oracle, agent review UX, V2 against Wonder.
- Carousel, slides, motion, desktop (ACP) and PPTX stay out until W1 passes its gate. The front end direction is ordered work inside W1: decision 42 (a thin UI first, enforced by tools) is planned in epic E7 of `docs/epics.md` and ADR-0026, and decision 45 (27 Nov 2026) replaces its React web client and GPUIX + React desktop with Rune, as ADR-0027 records and epic E8 plans: the thin UI completion, then a desktop spike on native Rune with written exit criteria, then a native desktop alpha, then the web build from the same view crates, with the React web client frozen after slice S11.
- Each decision ticket below is resolved with the owner, then recorded in `docs/decisions.md` or an ADR.

## Decisions so far

See `docs/decisions.md` (items 1 to 14 and 20 to 26; 42 for the front end direction, which supersedes decision 5 for the desktop and the Svelte part of decision 14, 45 for the move to Rune, which supersedes the desktop and React web parts of 42, and 53 and 54 for the sign-in work and who answers an approval, ADR-0022), the working defaults in `docs/owner-questionnaire.md`, and accepted ADRs 0001, 0002, 0006 to 0015, 0022, 0023, 0024, 0026 and 0027.

## Frontier (open decisions, takeable now)

| Ticket | Type | Needs |
|---|---|---|
| Approve the milestones and epics in `docs/epics.md` | review (owner) | owner |
| Approve ADR-0003 fidelity contract and tolerances | grilling (owner) | owner; questionnaire section 2 |
| Approve ADR-0004 variable model | grilling (owner) | owner; questionnaire section 3 |
| Approve ADR-0005 review and revert model | grilling (owner) | owner; questionnaire section 4 |
| Decide headless capture | decision (in the repository, when a real workflow needs it) | no separate spike |
| Confirm Gatehouse client type and scopes for MCP (ADR-0022 questions 4 and 5: accepted with their working defaults by decision 53; the real values need Gatehouse) | decision during E2.2 | Gatehouse access |
| Choose the editor UI direction (`DESIGN.md`) | prototype (owner) | draft written in `DESIGN.md` and `docs/ui-design.md`; owner review |
| Define the document model round 2 (components, variants, schema version) | grilling (owner) | after ADR-0004 |
| Whether an undone revert makes its batch revertable again (E5.2; by the last-writer rule the person's undo is a later write, so today the batch has nothing to revert) | decision (owner) | the E5.2 status note in `docs/epics.md` |
| The lane fold rule of the Activity panel: which lane opens by itself (today the first, the most recently active, and the person's choice is kept) | decision (owner) | `docs/collab-ux.md` 4.3 |
| The canvas fit under the right panel (the web client keeps the canvas between the open cards; the Activity tab is 360 wide) | decision (owner) | `docs/ui-design.md` section 2 |
| Checkpoints kept by the server per file (E5.3 open part): the questions of ADR-0023 (restore after a reload, which run starts, the caps, agents over MCP, delete, the replay bound) | decided (decision 39, 21 Nov 2026) | ADR-0023, section Answers |
| Refused calls in a lane (ADR-0021 slice 17, optional): a read route over the call log for one file, with no content | decision (owner) | ADR-0021 owner question 5 |
| `docs/prd.md` user story 38 says "one lane per agent session"; it should say per actor in a file (owner text, ADR-0021) | edit (owner) | `docs/prd.md` line 81 |
| Grid layout (decision 56, ADR-0028, 6 Dec 2026), in the order of `docs/grid-layout.md` section 11.3: the model with a guard that refuses `layout: grid`, the layout core, the export (removes the guard), the oracle and the contract rows to supported, the agent surface, the app layer, the panel, the importer rows. Gatehouse keeps its priority and grid runs beside the HTML importer | work in order (owner decided 6 Dec 2026, all eight recommendations of section 15); `colGap` and `rowGap`, track rectangles from the core and `repeat()` in the panel are later decisions | ADR-0028, `docs/epics.md` E3.6, `docs/grid-layout.md`, issue #271 |
| Front end direction (decision 42, ADR-0026; parts 2 and 3 superseded by decision 45 and ADR-0027, see the next row), in order: the thin UI audit and web package boundaries (#307), then the React plan and pilot and the component library that replaces Bits UI (#308), then the desktop spike on GPUIX + React with written exit criteria, after the web client is fixed (#309). Standard v1.3 is adopted (#306) | work in order (owner decided 25 Nov 2026); the component library, the migration shape and any desktop commitment are open | `docs/epics.md` E7, ADR-0026 |
| Rune front end (decision 45, ADR-0027, 27 Nov 2026), in order: records and guardrails (E8.0) and the thin UI completion (E8.1) first, neither needs Rune; then the desktop spike on native Rune on macOS against written exit criteria (E8.2); then the native desktop alpha (E8.3), the web build from the same crates (E8.4), the other platforms and shipping (E8.5), and the retirement of the old front ends (E8.6). The React web client is frozen after S11 (S12 and S13 on hold) Status, 29 Nov 2026: E8.0 and E8.1 are done but for two open items, the desktop spike has its written criteria and three headless Linux slices, and the next steps need a Mac or the owner (see Progress below). | work in order (owner decided 27 Nov 2026); the desktop sign-in design, the distribution identities and the web time to interactive bar are open | `docs/epics.md` E8, ADR-0027 |
| Sign-in, agent grants and approvals (decision 53, ADR-0022, 3 Dec 2026), in the order of the ADR's Plan from slice 1 on the fake identity provider, in parallel with the web build of decision 52 (which this changes for sign-in): the real Gatehouse is needed only for M2 S0 and slice 21. A person's delete of a frame is Auto, an agent's is Ask and only a person answers an approval (decision 54), from slice 15a. | work in order (owner decided 3 Dec 2026); the values of questions 1 to 4 and 6 and the licences of question 10 are open | ADR-0022 (Plan and Open questions), `docs/epics.md` E2.1, E2.2, E2.4 |
| The real Claude Code run of the M5 exit, with two tokens, before E5.1, E5.2 and E5.3 are ticked | run, then review (owner) | `AGENTS.md` (the Activity panel, operator notes) |

## Not yet specified (fog)

- Component and instance model and overrides.
- Responsive export and breakpoints.
- Brand memory through Uteke: what is stored and how agents read it.
- Mobile app presets beyond frames.
- Desktop shell and local agent (ACP) boundaries. The desktop client is native Rune (decision 45, ADR-0027, replacing the GPUIX + React plan of decision 42 and the Tauri 2 plan of decision 5); the spike of E8.2 comes first.
- Carousel, slides and motion design system.
- Pricing, hosting and billing (deferred by the owner).

## Out of scope

Live multi-human collaboration; HTML import, except the scoped importer of decision 41 (E4.4, `docs/import-html.md`); `import_webpage` (a server that fetches a URL), Figma import and PSD import; the later decisions of slice 9 of `docs/import-html.md` (HTML of more than 100 nodes in parts, `data:` images, binding to Variables, Tailwind's standard scale, an Import HTML dialog in the app); PPTX; Flutter and Dart; marketplace of variables or templates.

## Follow-ups from E1.1 (14 Nov 2026)

Tracked as issues; priorities are labels (`priority:P0` first). The alignment work (issues 108 to 111) comes before the server and client tracks (issue 115).

- Alignment: close-out of E1.1 (108), `meldframe-module` (109), `meldframe-host` (110), the `apps/server` composition root (111), repository hygiene (112), validation of a file at load (113), the core tests under WASM (114).
- Replica and history: undo of a reparent into a deleted parent (107), a pending undo against an earlier remote value (94), matching own ops by idempotency key, resync and an outbox cap (90), the dependency rule in the room (96). `rebalance` is linear in the siblings since 91 (undo and redo of it still replay one `Reorder` per child, so they stay quadratic; the first key past the `pos` limit now refuses the whole call).
- Found while building the alignment (15 Nov 2026): validation of a server snapshot in `Replica::new` (125), splitting `meldframe-history` before it reaches its ceiling (126), a size threshold that relaxes a small delete to Auto (127), an approval path for Ask (128), a snapshot-save failure after an accepted op (129), sealing `Admission` (131), compile-fail tests with trybuild (132), the room registry, activity log and a page size for `ops_after` (133). Handled in the same batch: the build-level omission test (130, done) and the per-worktree target directory (134, with its pull request).
- Owner decisions (116): the GitHub backup mirror and runner capacity are settled by the move to GitHub (decision 33); `Signed-off-by` in squash messages stays required.
- Issue numbers in this section refer to the previous tracker, kept as a backup; they have no direct mapping to GitHub numbers. Only the issues still open were copied to GitHub: each epic is its own issue, and the approval path for Ask (128) is now 19.

## Milestones

M0 Foundation, M1 Connected skeleton (first goal), M2 Platform and agent identity, M3 Model round 2 and variables, M4 Export and fidelity, M5 Agent review and design quality, M6 V2 and the W1 gate. Epics, acceptance criteria and exit criteria: `docs/epics.md`.

### Progress

Counted from the acceptance-criteria boxes in `docs/epics.md` (a box is ticked only when its whole text is proven). State on 29 Nov 2026 (the E8 row is counted on `develop` after pull request 581; the other rows were last counted on 18 Nov 2026 and E4 is recounted here).

Status, 11 Dec 2026: refreshed from `docs/epics.md` at develop `6ad00857`; the counts are its ticks, and the M3 row still excludes the E3.6 boxes (basis unchanged).

| Milestone | Ticked | Of | Share | What is left |
|---|---|---|---|---|
| M0 Foundation | 15 | 15 | 100% | nothing: E0.4 is ticked since `just web` starts an editor that talks to the server |
| M1 Connected skeleton | 29 | 29 | 100% | nothing open in M1: the demonstration runs with Claude Code as the MCP client in the real browser editor (step 6 keeps its decision column for the M2 call log) |
| M2 Platform and agent identity | 6 | 13 | 46% | E2.3 (every table has its workspace test, quotas survive a restart) and E2.5 assets are in; E2.1 sign-in is ticked (a real Gatehouse v0.7.1 local run on 9 Dec 2026: browser flow, TOTP 2FA, consent, callback, the ID token checked against its JWKS); E2.2 and the risk-tier answer and revocation parts of E2.4 are built and wait for the real Claude Code run; the release rule for development tokens is built behind the `dev-tokens` cargo feature (slice 13a) and its box waits for the real-run tick |
| M3 Model round 2 and variables | 12 | 13 | 92% | E3.1, E3.2, E3.3, E3.4 and E3.5 are in except one box: the real Uteke Cloud theme as the import corpus (the owner supplies the file); E3.6 grid layout (approved and started 6 Dec 2026, decision 56; plan `docs/grid-layout.md`, ADR-0028; slice 0, the docs, is done, nothing is built) is added since, and its boxes are not in these counts |
| M4 Export and fidelity | 7 | 11 | 64% | E4.1, E4.2 and E4.3 are in except one box: probes for gradients, variable-bound fields and no fill (E4.1, every M3 property); the oracle is green on pull requests and nightly but not yet a required check (owner action); E4.4 HTML import (decision 41) is in part, 2 of its 5 boxes are ticked and `docs/epics.md` lists the open three |
| M5 Agent review and design quality | 3 | 8 | 38% | E5.4 and E5.5 are in; E5.1, E5.2 and E5.3 are built and wait for the real Claude Code run (owner, `m1-claude-demo.mjs` with two tokens); the server-kept checkpoints of ADR-0023 are the open part of E5.3 |
| M6 V2 and the W1 gate | 0 | 4 | 0% | not started |
| Total (M0 to M6; E3.6 grid layout is not counted) | 72 | 93 | 77% | |
| E7 React web client and thin UI audit (decision 42; frozen by decision 45) | 0 | 20 | 0% | paused after slice S11 of E7.3; the boxes describe the plan of 25 Nov 2026 and none is ticked (see the status notes of E7 in `docs/epics.md`) |
| E8 Rune front end (decision 45, ADR-0027) | 46 | 94 | 49% | E8.0 (16 of 17 boxes: E8.0.2 asks for U10 to U12 in one sentence each) and E8.1 (22 of 25: the three open boxes of E8.1.8 are the kind from a native OAuth client registration, which Gatehouse does not have, the refusal shown by the app layer, and a minimum client version) are done as far as Linux and the repository go; the written criteria of E8.2.1 and the agent-checkable harness of E8.3.11 (`meldframe-snap`) are ticked; the desktop skeleton, the net client and the measurement tool run headless on Linux and no macOS window was opened, so the rest of E8.2 is open; E8.3 to E8.5 start after E8.2.4 (the Mac run and the owner's decision); the retirement plan of E8.6.1 is written (`docs/web-retirement-plan.md`) and the removal needs the owner. The web Rune slices of 8 to 10 Dec 2026 (export dialog #858, poll fallback #859, canvas pan #866, access counts #865, and the access screens) are built and stay unticked until the WebKit smoke closes. |

M0 and M1 are complete. The M1 demonstration runs with Claude Code as the MCP client in the real browser editor (`packages/web-e2e/scripts/m1-claude-demo.mjs`); the backend, MCP surface, live events, capture relay, app layer and the web editor (layers, canvas, properties, tool bar, text editing, actor labels, touch rings, capture) are covered by tests and by the browser checks that are run by hand.

## Earlier build order (superseded by the milestones)

1. E0 Foundation: workspace layout by kind, CI checks (`deps-check`, `build-matrix`, `portable-check` for wasm32, `size-check`, `ui-literals`, `licences`), schema version, protocol pipeline.
2. E1 Core and render model: seed the core; build the render model; model round 2.
3. E2 Variables, E5 Export and oracle (in step, because export proves the model).
4. E3 Agent surface (admission gate, module registry, durable and ephemeral frames), then E4 Editor: the `meldframe-app` layer with the editor shell as the first vertical slice, then review and revert.
5. E6 Platform (Gatehouse, workspaces, quotas) alongside E3.
6. E7 V2 evaluation.
