#!/bin/sh
# Usage: pr-size.sh <base-ref> <head-ref> [cora.yaml]
# Counts what a pull request changes for the size rule of CONTRIBUTING.md (15 files or fewer, ceiling 20; under 1,000 changed
# lines, ceiling 1,500) and prints one line, `pr-size: <files> files, <lines> changed lines (<ignored> files not counted)`.
# What does not count is ONE list: the `ignore:` > `files:` globs of .cora.yaml (lockfiles, images, the goldens under
# `tests/golden/`, the generated protocol types: what the Cora review does not read either) and `package-lock.json`. The
# glob handling is that of cora-cache-key.sh, with one more rule (a glob without a slash also matches in a subdirectory, as the
# Cora review reads it; there it only costs a cache hit, here it would inflate the count): a glob with a character outside letters, digits and _ . / * ? - is not used,
# so its files stay counted (the safe side: more counted, never less). The base copy of .cora.yaml is the one to pass, so a
# pull request cannot shorten its own count.
# It warns (`::warning::`, exit 0) above the sizes and above the ceilings; it fails only when it cannot count (exit 1). A
# warning, not an error, for now: the standard asks for a written reason under `## Why` above a ceiling, and a reader
# decides whether it is there. Tested by selftest.sh.
set -eu
set -f
here="$(cd "$(dirname "$0")" && pwd)"
if [ "$#" -lt 2 ]; then echo "usage: pr-size.sh <base-ref> <head-ref> [cora.yaml]" >&2; exit 1; fi
base="$1"; head="$2"; cfg="${3:-}"
FILES_OK=15; FILES_MAX=20; LINES_OK=1000; LINES_MAX=1500

set --
if [ -n "$cfg" ] && [ -f "$cfg" ]; then
  globs=$(sh "$here/cora-ignore-globs.sh" "$cfg")
  oldifs=$IFS
  IFS='
'
  for g in $globs; do
    case "$g" in
      '' | /* | *[!A-Za-z0-9_./*?-]*) continue ;;
    esac
    case "$g" in
      '**/'*) set -- "$@" ":(exclude,glob)${g#'**/'}"; g="*/**/${g#'**/'}" ;;
      */*) ;;
      # A glob with no slash (`*.lock`) is meant for a file in any directory (Cora reads it so), and git's `*` does not cross a
      # slash: `**/` before it covers the root and every depth.
      *) set -- "$@" ":(exclude,glob)**/$g" ;;
    esac
    set -- "$@" ":(exclude,glob)$g"
  done
  IFS=$oldifs
fi
set -- "$@" ":(exclude,glob)package-lock.json" ":(exclude,glob)*/**/package-lock.json"

tmp=$(mktemp) || { echo "no temporary file" >&2; exit 1; }
all=$(mktemp) || { echo "no temporary file" >&2; exit 1; }
trap 'rm -f "$tmp" "$all"' EXIT
git -c core.quotePath=false diff --no-ext-diff --no-textconv --no-renames --numstat "$base...$head" -- . "$@" > "$tmp" \
  || { echo "git diff failed" >&2; exit 1; }
git -c core.quotePath=false diff --no-ext-diff --no-textconv --no-renames --name-only "$base...$head" > "$all" \
  || { echo "git diff failed" >&2; exit 1; }
# A binary file shows `-` for both numbers: it counts as a file and as no line.
files=$(wc -l < "$tmp" | tr -d ' ')
lines=$(awk '{ if ($1 != "-") n += $1; if ($2 != "-") n += $2 } END { print n + 0 }' "$tmp")
total=$(wc -l < "$all" | tr -d ' ')
ignored=$((total - files))
echo "pr-size: $files files, $lines changed lines ($ignored files not counted)"
over=""
[ "$files" -gt "$FILES_OK" ] && over="$files files (15 or fewer, ceiling 20)"
if [ "$lines" -gt "$LINES_OK" ]; then
  over="${over:+$over, }$lines changed lines (under 1,000, ceiling 1,500)"
fi
if [ -n "$over" ]; then
  extra=""
  if [ "$files" -gt "$FILES_MAX" ] || [ "$lines" -gt "$LINES_MAX" ]; then extra=" Over a ceiling: say why under ## Why, or split the pull request."; fi
  echo "::warning::pr-size: this pull request is $over.$extra Stacked branches must hold only their own diff, never the commits below them."
fi
exit 0
