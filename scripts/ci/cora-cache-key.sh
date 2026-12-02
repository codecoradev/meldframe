#!/bin/sh
# Usage: cora-cache-key.sh <base-ref> <head-ref> <cora.yaml> <workflow-file> <cora-version> [model]
# Prints one line, `key=cora-verdict-v1-<sha256>`, the key of the verdict cache of cora-review.yml, and exits 0; prints
# nothing and exits 1 (with a reason on standard error) when it cannot make a key, which the workflow reads as "no
# cache, run the review".
#
# The key is the sha256 of: the name of the base ref (a pass for `develop` is never a pass for `main`), the sha256 of the
# pull request's own diff (`git diff --full-index <base>...<head>`, the three-dot form
# the review reads, with the paths that .cora.yaml ignores left out, so a change of a golden does not change it), the
# sha256 of the base copy of .cora.yaml (`none` when there is none), the sha256 of the base copy of the workflow file,
# the Cora version and the sha256 of the model name. Two pull requests, or two heads of one, with the same key
# present the review with the same diff, the same configuration, the same workflow and the same model.
#
# Not in the key, on purpose: the base commit. A branch that is brought up to date has a new head and the same diff, and
# the cache exists to spare that second review. The review also reads the repository around the diff (its symbol index),
# so a hit does not prove that the verdict would be the same on a base that has moved; it proves that this diff passed.
#
# Only the ignore globs that this script can turn into a git pathspec exactly are used. A glob with a character outside
# letters, digits and _ . / * ? - (a negation, a class, braces) is not used, so its files stay in the key. `*` does not
# cross a directory and a glob is read from the root of the repository, which leaves more in the key than Cora's own
# reading would (a `*.lock` in a subdirectory stays in): extra files in the key can only miss the cache, never reuse a
# verdict for a diff that was not reviewed. A leading `**/` needs one directory before it for the same reason.
# Tested by selftest.sh.
set -eu
# No pathname expansion: the globs below are words in a list, and `**/tests/golden/**` must stay a glob and not become the
# names of the files that happen to match it in the working directory.
set -f
here="$(cd "$(dirname "$0")" && pwd)"
if [ "$#" -lt 5 ]; then echo "usage: cora-cache-key.sh <base-ref> <head-ref> <cora.yaml> <workflow-file> <cora-version> [model]" >&2; exit 1; fi
base="$1"; head="$2"; cfg="$3"; wf="$4"; ver="$5"; model="${6:-}"
[ -n "$ver" ] || { echo "no Cora version" >&2; exit 1; }
[ -f "$wf" ] || { echo "no base copy of the workflow file" >&2; exit 1; }

sha() { # sha256 of standard input, hex only
  if command -v sha256sum >/dev/null 2>&1; then sha256sum | cut -d' ' -f1; else shasum -a 256 | cut -d' ' -f1; fi
}

# The ignore globs as pathspecs: ':(exclude,glob)<glob>'.
set --
if [ -f "$cfg" ]; then
  globs=$(sh "$here/cora-ignore-globs.sh" "$cfg")
  oldifs=$IFS
  IFS='
'
  for g in $globs; do
    case "$g" in
      '' | /* | *[!A-Za-z0-9_./*?-]*) continue ;;
    esac
    case "$g" in
      '**/'*) g="*/**/${g#'**/'}" ;;
    esac
    set -- "$@" ":(exclude,glob)$g"
  done
  IFS=$oldifs
fi

# The files the review reads. None means nothing to key (every file is ignored, or the diff is empty).
names=$(git -c core.quotePath=false diff --no-ext-diff --no-textconv --no-renames --name-only "$base...$head" -- . "$@") \
  || { echo "git diff failed" >&2; exit 1; }
[ -n "$names" ] || { echo "no file in the diff is read by the review" >&2; exit 1; }
# To a file first: a failure of git inside a pipe would not stop a POSIX shell, and the hash of half a diff is a key.
tmp=$(mktemp) || { echo "no temporary file" >&2; exit 1; }
trap 'rm -f "$tmp"' EXIT
git diff --no-ext-diff --no-textconv --no-renames --full-index --binary "$base...$head" -- . "$@" > "$tmp" \
  || { echo "git diff failed" >&2; exit 1; }
[ -s "$tmp" ] || { echo "the diff is empty" >&2; exit 1; }
diffsha=$(sha < "$tmp")
[ -n "$diffsha" ] || { echo "no hash" >&2; exit 1; }

if [ -f "$cfg" ]; then cfgsha=$(sha < "$cfg"); else cfgsha=none; fi
wfsha=$(sha < "$wf")
modelsha=$(printf '%s' "$model" | sha)
[ -n "$cfgsha" ] && [ -n "$wfsha" ] && [ -n "$modelsha" ] || { echo "no hash" >&2; exit 1; }
key=$(printf 'v1\nbase %s\ndiff %s\nconfig %s\nworkflow %s\ncora %s\nmodel %s\n' "$base" "$diffsha" "$cfgsha" "$wfsha" "$ver" "$modelsha" | sha)
[ -n "$key" ] || { echo "no hash" >&2; exit 1; }
echo "key=cora-verdict-v1-$key"
