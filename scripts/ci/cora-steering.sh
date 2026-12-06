#!/bin/sh
# Usage: cora-steering.sh <.cora.yaml>. Fails (exit 1, one line for each problem) when the `ignore:` > `files:` list of a Cora
# configuration would leave out a file that steers an agent or CI: AGENTS.md, CLAUDE.md and CONTRIBUTING.md (at any depth),
# a skill, .cora.yaml itself and everything under .github/, .gitea/, .claude/ and scripts/. Those files are always reviewed
# (owner decision 55). Exit 0 and no output when none is ignored; exit 2 when the file cannot be read.
# The list is read by cora-ignore-globs.sh. A glob is matched the way the Cora review is read to match it, on the wide side
# so that a doubt is a failure: `**/` is any number of directories, `*` and `?` stay inside one name, a glob without a slash
# matches at any depth, and a glob that names a directory matches everything under it. A glob with a character outside
# letters, digits and _ . / * ? - cannot be judged and is refused with a message: use a plain glob. Tested by selftest.sh.
set -eu
set -f
here="$(cd "$(dirname "$0")" && pwd)"
f="${1:-}"
if [ -z "$f" ] || [ ! -r "$f" ]; then echo "usage: cora-steering.sh <.cora.yaml> (a readable file)" >&2; exit 2; fi
sh "$here/cora-ignore-globs.sh" "$f" | awk '
  BEGIN {
    n = split(".cora.yaml AGENTS.md CLAUDE.md CONTRIBUTING.md x/y/AGENTS.md x/y/CLAUDE.md x/y/CONTRIBUTING.md " \
      ".github/workflows/ci.yml .github/workflows/pr-checks.yml .github/PULL_REQUEST_TEMPLATE.md " \
      ".gitea/workflows/ci.yml .gitea/PULL_REQUEST_TEMPLATE.md .claude/settings.json " \
      "scripts/ci/pr-size.sh scripts/ci/selftest.sh scripts/dev.sh skills/meldframe/SKILL.md", paths, " ")
  }
  function regex(g,    out, i, c, rest) {
    out = ""; i = 1
    while (i <= length(g)) {
      c = substr(g, i, 1); rest = substr(g, i)
      if (substr(rest, 1, 3) == "**/") { out = out "(.*/)?"; i += 3 }
      else if (substr(rest, 1, 2) == "**") { out = out ".*"; i += 2 }
      else if (c == "*") { out = out "[^/]*"; i++ }
      else if (c == "?") { out = out "[^/]"; i++ }
      else if (c == ".") { out = out "\\."; i++ }
      else { out = out c; i++ }
    }
    return out
  }
  {
    g = $0
    if (g ~ /[^A-Za-z0-9_.\/*?-]/) { print "cora-steering: cannot judge the glob \"" g "\" (use letters, digits and _ . / * ? - only)"; bad = 1; next }
    sub(/^\//, "", g); sub(/\/+$/, "", g)
    re = regex(g)
    if (g !~ /\//) re = "(.*/)?" re
    re = "^" re "(/.*)?$"
    for (k = 1; k <= n; k++)
      if (paths[k] ~ re) { print "cora-steering: the glob \"" $0 "\" ignores " paths[k] ", which steers an agent or CI and is always reviewed"; bad = 1 }
  }
  END { exit bad ? 1 : 0 }
'
