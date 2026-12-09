#!/bin/sh
# Which parts of the repository did a pull request change? Usage: changed-paths.sh [base-branch]. Reads the changed file
# names, one per line, on standard input and prints three lines for $GITHUB_OUTPUT:
#   main=<true|false>   the main workspace, the web client, the database and the oracle must be checked
#   rune=<true|false>   the Rune workspace must be checked
#   image=<true|false>  the container image must be built (the `image` job of ci.yml, which builds and pushes nothing)
# The default is to check everything: an empty list (a diff that could not be read) answers true and true, and so does
# any file outside the list below. `main` is false only when every file is under frontends/rune/ or is one of the notes
# that no test or rule of the main workspace reads (AGENTS.md, docs/epics.md, docs/rune-*.md); the tests of the crates read
# docs/error-codes.md, docs/mcp-tools.json and others, so the rest of docs/ is not in the list. Used by the `changes` job of
# ci.yml (and its Gitea copy); tested by selftest.sh. A pull request into `main` is a release: AGENTS.md has the heavy gates run
# by hand, and the fast set must run in full, so it answers true for all three whatever the files are. `image` is true when a
# file that the Dockerfile's recipe reads changed (the Dockerfile, its ignore file and health check, scripts/image.sh, the
# toolchain files, the workspace manifests and locks, the cargo config, the server's manifest, the Rune web build script,
# manifest and page, and the CI file): a change of Rust code alone cannot break the image build in a way the other jobs
# (release-binary, rune) do not show, and a 20 minute build is not run for it. The list is the recipe, so a new input of the
# Dockerfile is added here with its test in selftest-image.sh.
files=$(cat)
main=true
rune=true
image=true
if [ -n "$files" ] && [ "${1:-}" != "main" ]; then
  if ! printf '%s\n' "$files" | grep -qvE '^(frontends/rune/|AGENTS\.md$|docs/epics\.md$|docs/rune-[a-z0-9-]+\.md$)'; then
    main=false
  fi
  if ! printf '%s\n' "$files" | grep -qE '^(frontends/rune/|\.github/workflows/ci\.yml$)'; then
    rune=false
  fi
  if ! printf '%s\n' "$files" | grep -qE '^(Dockerfile$|\.dockerignore$|docker/|scripts/image\.sh$|scripts/ci/selftest-image\.sh$|rust-toolchain\.toml$|Cargo\.(toml|lock)$|\.cargo/|apps/server/Cargo\.toml$|frontends/rune/(rust-toolchain\.toml|Cargo\.(toml|lock))$|frontends/rune/apps/web-rune/(build\.sh|Cargo\.toml|web/)|\.(github|gitea)/workflows/ci\.yml$)'; then
    image=false
  fi
fi
echo "main=$main"
echo "rune=$rune"
echo "image=$image"
