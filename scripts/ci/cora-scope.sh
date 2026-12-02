#!/bin/sh
# Does the Cora review of a pull request have anything to read? Usage: cora-scope.sh [base-branch]. Reads the file names
# of the pull request, one per line, on standard input (a renamed file with both of its names) and prints one line for
# $GITHUB_OUTPUT: `review=false` when every file is one that carries no code to review, `review=true` otherwise. Used by the
# `scope` job of cora-review.yml; tested by selftest.sh.
#
# The default is to review: an empty list (a list that could not be read) answers true, and so does any file outside
# the lists below and a pull request into `main` (a release). `review=false` needs every file to be one of:
#   - under docs/,
#   - a golden: a file under a `tests/golden/` directory (the layout of the Rune goldens, `**/tests/golden/**` in
#     .cora.yaml; `src/golden_path.rs` and `src/golden/mod.rs` are code and are reviewed),
#   - a `*.lock` file,
#   - under packages/protocol/src/generated/ (what tools/check-protocol.sh generates and CI compares).
# A file that steers an agent or CI is always reviewed, even under docs/ or in a tests/golden/ directory: AGENTS.md,
# CLAUDE.md, CONTRIBUTING.md and SKILL.md at any depth, .cora.yaml, and everything under .github/, .gitea/, .claude/,
# scripts/ and skills/ at the top of the repository.
# No pathname expansion: a file name with a `*` in it is a name, not a pattern to match against the working directory.
set -f
files=$(cat)
review=true
if [ -n "$files" ] && [ "${1:-}" != "main" ]; then
  review=false
  oldifs=$IFS
  IFS='
'
  for f in $files; do
    case "$f" in
      .github/* | .gitea/* | .claude/* | scripts/* | skills/* | .cora.yaml \
        | AGENTS.md | */AGENTS.md | CLAUDE.md | */CLAUDE.md | CONTRIBUTING.md | */CONTRIBUTING.md | SKILL.md | */SKILL.md)
        review=true; break ;;
      docs/* | */tests/golden/* | *.lock | packages/protocol/src/generated/*) ;;
      *) review=true; break ;;
    esac
  done
  IFS=$oldifs
fi
echo "review=$review"
