<!-- CI checks that the four sections below exist and have text (pr checks), and warns (it does not fail yet) when no line of the description starts with `Cora (agent, local):`.
     Keep the pull request to 15 files or fewer (ceiling 20) and under 1,000 changed lines (ceiling 1,500), one kind of content. -->

## What

<!-- One or two sentences: what this pull request does. Refs #<issue> while work is left on it; Closes #<issue> when this pull request meets every acceptance criterion of the issue. -->

## Why

<!-- The problem it solves, and the requirement or decision behind it (docs/epics.md, an ADR). -->

## Changes

<!-- The notable changes, grouped by crate or area. Mention anything that moves a layering rule, a size ceiling or the allow-list. -->

## Testing

<!-- How you verified it: the failing test that came first, the commands you ran (cargo fmt, clippy, test, the xtask checks), and anything you could not verify. Add the line `Cora (agent, local): <verdict>` with the verdict of the local Cora agent review of the whole diff, for example `Cora (agent, local): clean at min_severity=major`, and write it before you open the pull request: editing the description afterwards restarts CI. -->

## Checklist

- [ ] Branch starts with `feat/`, `fix/`, `docs/`, `chore/`, `refactor/`, `perf/`, `test/`, `ci/`, `build/` or `release/`
- [ ] Commits are signed off (`git commit -s`) and carry no AI attribution
- [ ] Cora ran as an agent reviewer on the whole diff (`git diff origin/develop...HEAD`) and its verdict is written in Testing
- [ ] A failing test came first for a behaviour change
- [ ] Docs touched by the change are updated in this pull request
- [ ] Agent-facing text and errors are English with stable codes
