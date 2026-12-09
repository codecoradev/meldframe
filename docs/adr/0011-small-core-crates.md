---
status: accepted
---
# The core is several small crates

> Status note, 25 Nov 2026: the crate ceilings named below were written for the ceiling of the time. Since decision 42 (standard v1.3, ADR-0026) the hard ceiling of a crate is 50,000 lines; the ideal band of 1,500 to 2,500 lines and the file limit of 500 lines are unchanged. The decision below stands; a split it made stays, and a size figure is history.

> Status note, 26 Nov 2026 (#316): superseded for the test crates. The crates that only hold tests (`-tests`, `-props` and `-scenarios`, such as `meldframe-history-props`) were made to keep the crate under test below the ceiling, which is the option "move tests out of the count" that this decision rejects below, and with the ceiling at 50,000 lines the reason is gone. They move into the `tests/` directory of the crate they test, in a stack of small pull requests (`docs/test-crates-plan.md`); `cargo xtask mm-check` rule MM6 fails a new one. The split of the code into `meldframe-order`, `-check`, `-layout`, `-core`, `-history` and `-sync` stands.

The file model, its checks, its layout and its sibling order live in separate core crates: `meldframe-order`, `meldframe-check`, `meldframe-layout` and `meldframe-core`, with `meldframe-history` and `meldframe-sync` built on them (and two tool crates that hold their property tests). Each has one reason to change and stays under the 2,000-line crate ceiling with its tests counted. `meldframe-core` re-exports the check API, so callers keep one import path.

## Why

The first vertical slice of the apply path did not fit in one crate: with its tests it was close to the ceiling before decoration and image checks were added. The ceiling only goes down (rule D1), so the fix is a split along real seams, not an allow-list entry.

## Considered options

- One `meldframe-core` crate with an allow-list entry above the ceiling: rejected; the allow-list is for debt that shrinks, and this would grow on every feature.
- Move tests out of the count: rejected; tests are code that has to be read and kept.
- Split by seam (chosen): order depends only on protocol, check depends on order and protocol, core depends on check, order and protocol, layout depends on protocol. Helpers that need `Limits` and `ApplyError`, such as `resolve_pos`, stay in core because moving them into order would create a cycle.

## Consequences

A new crate means a new kind declaration and a place in `docs/architecture.md`; `cargo xtask deps-check` enforces the edges. Callers of the apply path depend on `meldframe-core` only.

The same reasoning applied later to the host: `meldframe-host` (room, store seam, gate) reached its ceiling, so the activity log and the room registry live in `meldframe-rooms`, a core crate that depends on the host. The approval path for Ask (`Approvals`, E2.4) lives in `meldframe-approvals`, because `meldframe-rooms` is near its ceiling with its tests counted.

`meldframe-history` reached its ceiling too, so the bookkeeping of undo and redo (steps, recs, runs, the rules that rewrite them against a remote command) lives in `meldframe-undo`, a core crate that depends only on the protocol. The seam is the tree: `FileState` stays in history and drives the stacks that `meldframe-undo` owns, and history re-exports nothing that callers did not already use.

Status, 9 Dec 2026 (#315, #836): the crate ceiling is 50,000 lines and the modular monolith rules judge a crate by its modules, so `meldframe-rooms`, `meldframe-approvals`, `meldframe-batch` and `meldframe-calls` are modules of `meldframe-host` (`meldframe_host::rooms`, `::approvals`, `::batch` and `::calls`); the host stays a core crate. The paragraph above says how it was before.
