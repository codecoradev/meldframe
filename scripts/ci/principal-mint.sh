#!/bin/sh
# Who may build a person (ADR-0022, slice 1). `meldframe-principal` builds a `Person` in one function with a
# distinctive name, `Principal::__mint_person` (cargo feature `mint`), and offers `Principal::person` to tests
# (feature `test-support`). Four checks, on text only (no cargo, so it runs in the fast `checks (rules)` job):
#
#   1. Call sites. `__mint_person` may appear in a Rust file only in `crates/core/meldframe-principal/` (the
#      definition, the wrapper and its tests) and `crates/core/meldframe-auth/` (the one crate that has verified a
#      cookie; not there yet, listed so that the slice that adds it needs no change here). `Principal::person` and an
#      alias of `Principal` (`Principal as P`, which would hide it) may also appear in a `tests` directory directly
#      under a crate root (a Cargo.toml beside it: `apps/server/src/tests/` is not one) and in a file named
#      `*_test.rs`. A line that starts with `//` is a comment and is not read.
#   2. Feature graph. In every Cargo.toml of the repository (both workspaces): `test-support` of
#      `meldframe-principal` may be enabled in a `[dev-dependencies]` table only, and `mint` in a `[dev-dependencies]`
#      table or by `meldframe-auth`; `apps/server` never enables `mint`, in any table. A dependency table, a
#      `[workspace.dependencies]` table, a `[target.*.dependencies]` table, a `[dependencies.meldframe-principal]`
#      table, a dotted key, a features array over several lines and a `[features]` entry that forwards
#      (`meldframe-principal/mint`, `meldframe-principal?/mint`) are all read. A dependency renamed with
#      `package = "meldframe-principal"` is refused outright, because the name is how this check finds it.
#   3. The features themselves. The manifest of `meldframe-principal` has `mint = []` and `test-support = ["mint"]`
#      and nothing else: no `default`, no other feature, no optional dependency (it makes a feature of its own).
#   4. Command lines. `meldframe-principal/mint` or `meldframe-principal/test-support` (the form of
#      `--features`) in a workflow, the justfile or a script under `scripts/` or `tools/` enables the feature for a
#      whole build; a line that starts with `#` is not read.
#
# It prints each violation as `path:line: message` and exits 1; it prints nothing and exits 0 when clean. A tool that
# fails (find, grep, awk) is not a clean run: it prints `principal-mint: ...` on stderr and exits 2. Usage:
# `sh scripts/ci/principal-mint.sh [root]` (the root defaults to the repository).
#
# A convention with checks and not a seal. What it does not see: a line that splits `Principal` and `::person` over
# two lines; a type alias (`type P = meldframe_principal::Principal; P::person(..)`); `Self::person(..)` inside an
# `impl Trait for Principal` outside the crate; text built by a macro; a manifest whose table header is spread over
# several lines; a feature enabled on a command line that is typed by hand or lives in a file of another kind (a
# Makefile, a Dockerfile); `Principal::person` in a `*_test.rs` file that a production module includes. Files under
# `target`, `node_modules` and `.git` are skipped. The exact follow-up is a check of the resolved feature graph:
# `cargo metadata` read by `cargo xtask deps-check`, which knows for each package whether `mint` or `test-support`
# is on in its normal and in its dev build, whatever way it was switched on. Tested by `selftest-principal-mint.sh`,
# with a mutant for each rule.
set -u
die() { echo "principal-mint: $1" >&2; exit 2; }
root=${1:-$(cd "$(dirname "$0")/../.." && pwd)}
cd "$root" || die "cannot enter $root"
tmp=$(mktemp -d) || die "cannot make a temporary directory"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
out="$tmp/out"
: > "$out"

# The files of one name, NUL separated, in a list file; the directories of build output and of other people's code
# are left out. A failing find is not an empty list.
list_named() { # pattern, list file
  find . \( -name target -o -name node_modules -o -name .git \) -prune -o -type f -name "$1" -print0 > "$2" || die "find failed"
}

# grep_list <list file> <extended regex> <hits file>: grep -n over the listed files. grep says 1 for no match and 2
# for a failure, and xargs says 123 for either (so its own status cannot tell them apart): the wrapper turns a
# failure into 255, which stops xargs with a status that is not 0.
grep_list() {
  xargs -0 sh -c 'grep -nE -- "$0" "$@" /dev/null; [ $? -le 1 ] || exit 255' "$2" < "$1" > "$3" || die "grep failed"
}

# in_tests <file>: the file is in a `tests` directory that sits directly under a crate root.
in_tests() {
  d=$1
  while :; do
    case $d in */*) d=${d%/*} ;; *) return 1 ;; esac
    case $d in
      tests | */tests)
        p=${d%tests}
        p=${p%/}
        [ -f "${p:-.}/Cargo.toml" ] && return 0
        ;;
    esac
  done
}

rule_calls() {
  list_named '*.rs' "$tmp/rs.list"
  grep_list "$tmp/rs.list" '__mint_person|Principal>?[[:space:]]*::[[:space:]]*person([^A-Za-z0-9_]|$)|Principal[[:space:]]+as[[:space:]]' "$tmp/rs.hits"
  while IFS= read -r hit; do
    file=${hit%%:*}
    rest=${hit#*:}
    line=${rest%%:*}
    text=${rest#*:}
    file=${file#./}
    case $file in
      crates/core/meldframe-principal/* | crates/core/meldframe-auth/*) continue ;;
    esac
    code=${text#"${text%%[![:space:]]*}"}
    case $code in
      //*) continue ;;
    esac
    case $text in
      *__mint_person*) msg='`__mint_person` builds a person: only meldframe-auth may call it, tests use `Principal::person` (ADR-0022)' ;;
      *)
        case $file in
          *_test.rs) continue ;;
        esac
        in_tests "$file" && continue
        case $text in
          *Principal*as*) msg='an alias of `Principal` hides `Principal::person` from scripts/ci/principal-mint.sh: use the name' ;;
          *) msg='`Principal::person` is for tests: use it in the tests/ directory of a crate or a *_test.rs file (ADR-0022)' ;;
        esac
        ;;
    esac
    printf '%s:%s: %s\n' "$file" "$line" "$msg" >> "$out"
  done < "$tmp/rs.hits"
}

cat > "$tmp/manifest.awk" <<'AWK'
# One manifest at a time. A "unit" is the text of one dependency (a key and its value, which may run over several
# lines) or the whole of a `[dependencies.name]` table or one `[features]` entry; a unit that names
# meldframe-principal and carries the feature `mint` or `test-support` is judged by the table it is in.

# The line without its # comment (a # inside a string stays).
function strip(s,   i, c, q, o) {
  q = ""; o = ""
  for (i = 1; i <= length(s); i++) {
    c = substr(s, i, 1)
    if (q != "") {
      if (c == q) q = ""
      else if (c == "\\" && q == "\"") { o = o c; i++; c = substr(s, i, 1) }
    } else if (c == "\"" || c == "'") q = c
    else if (c == "#") break
    o = o c
  }
  return o
}

# Opening brackets minus closing ones, outside strings: a value that is not closed goes on to the next line.
function bal(s,   i, c, q, n) {
  q = ""; n = 0
  for (i = 1; i <= length(s); i++) {
    c = substr(s, i, 1)
    if (q != "") {
      if (c == q) q = ""
      else if (c == "\\" && q == "\"") i++
    } else if (c == "\"" || c == "'") q = c
    else if (c == "[" || c == "{") n++
    else if (c == "]" || c == "}") n--
  }
  return n
}

function complain(line, text) { printf "%s:%d: %s\n", path, line, text }

# The manifest of meldframe-principal itself: the features `mint = []` and `test-support = ["mint"]` and nothing else
# (no `default`, no other feature, no optional dependency, which makes an implicit feature of its own).
function strict(   e, k, v) {
  if (path != "crates/core/meldframe-principal/Cargo.toml") return
  if (umode == "features") {
    e = index(u, "=")
    k = substr(u, 1, e - 1); v = substr(u, e + 1)
    gsub(/[ \t"']/, "", k); gsub(/[ \t]/, "", v); gsub(/'/, "\"", v); gsub(/,\]/, "]", v)
    if (e == 0 || !((k == "mint" && v == "[]") || (k == "test-support" && v == "[\"mint\"]")))
      complain(ustart, "meldframe-principal has only the features `mint = []` and `test-support = [\"mint\"]`: no `default`, no other feature and nothing that forwards to them (ADR-0022)")
  } else if (u ~ /optional[ \t]*=[ \t]*true/) {
    complain(ustart, "an optional dependency of meldframe-principal makes a feature of its own: it has only `mint` and `test-support` (ADR-0022)")
  }
}

# Judge the unit that has just ended.
function finish(   hasmint, hastest) {
  if (!inunit) return
  inunit = 0
  if (u ~ /package[ \t]*=[ \t]*["']meldframe-principal["']/) {
    complain(ustart, "a dependency renamed with package = \"meldframe-principal\" hides its features from scripts/ci/principal-mint.sh")
    return
  }
  strict()
  if (u !~ /meldframe-principal([^A-Za-z0-9_-]|$)/) return
  if (umode == "features") {
    hasmint = (u ~ /meldframe-principal\??\/mint/)
    hastest = (u ~ /meldframe-principal\??\/test-support/)
  } else {
    hasmint = (u ~ /["']mint["']/)
    hastest = (u ~ /["']test-support["']/)
  }
  if (hasmint && path == "apps/server/Cargo.toml") {
    complain(lmint, "apps/server never enables `mint` of meldframe-principal, in any table: a person comes from meldframe-auth (ADR-0022)")
    return
  }
  if (udev) return
  if (hasmint && path != "crates/core/meldframe-auth/Cargo.toml")
    complain(lmint, "`mint` of meldframe-principal is enabled outside a dev-dependency: only crates/core/meldframe-auth may (ADR-0022)")
  if (hastest)
    complain(ltest, "`test-support` of meldframe-principal belongs in [dev-dependencies] only: put it in the [dev-dependencies] of the crate whose tests need a person, or share one through a tests/common module (ADR-0022)")
}

# Remember the line of the first feature a unit names, for the report.
function note(t) {
  if (umode == "features") {
    if (!lmint && t ~ /meldframe-principal\??\/mint/) lmint = FNR
    if (!ltest && t ~ /meldframe-principal\??\/test-support/) ltest = FNR
  } else {
    if (!lmint && t ~ /["']mint["']/) lmint = FNR
    if (!ltest && t ~ /["']test-support["']/) ltest = FNR
  }
}

function begin(mode, dev, firsttext) {
  finish()
  inunit = 1; umode = mode; udev = dev; ustart = FNR; lmint = 0; ltest = 0; u = firsttext
  note(firsttext)
}

FNR == 1 { finish(); path = FILENAME; sub(/^\.\//, "", path); mode = ""; depth = 0; inunit = 0 }

{
  t = strip($0)
  sub(/^[ \t\r]+/, "", t); sub(/[ \t\r]+$/, "", t)
  if (t == "") next
  if (depth == 0 && substr(t, 1, 1) == "[") {
    finish()
    h = t
    if (substr(h, 1, 2) == "[[") { mode = "other"; next }
    sub(/^\[[ \t]*/, "", h); sub(/[ \t]*\].*$/, "", h)
    d = "." h
    if (d ~ /[.]dev-dependencies$/) mode = "flat_dev"
    else if (d ~ /[.](build-)?dependencies$/) mode = "flat"
    else if (d ~ /[.]dev-dependencies[.][^.]+$/) { mode = "named_dev"; begin("named", 1, h) }
    else if (d ~ /[.](build-)?dependencies[.][^.]+$/) { mode = "named"; begin("named", 0, h) }
    else if (h == "features") mode = "features"
    else mode = "other"
    next
  }
  if (mode == "other" || mode == "") next
  if (mode == "named" || mode == "named_dev") {
    u = u " " t
    note(t)
    depth += bal(t)
    next
  }
  # A flat table (dependencies, dev-dependencies, features): a new key starts a new unit at depth 0.
  if (depth == 0) begin((mode == "features") ? "features" : "flat", (mode == "flat_dev") ? 1 : 0, t)
  else { u = u " " t; note(t) }
  depth += bal(t)
  if (depth == 0 && (mode == "flat" || mode == "flat_dev" || mode == "features")) finish()
}

END { finish() }
AWK

rule_manifests() {
  list_named 'Cargo.toml' "$tmp/toml.list"
  xargs -0 awk -f "$tmp/manifest.awk" /dev/null < "$tmp/toml.list" >> "$out" || die "awk failed"
}

# The places a cargo command line lives: the workflows, the justfile and the scripts.
rule_cmdline() {
  set --
  for p in .github .gitea scripts tools justfile; do
    [ -e "$p" ] && set -- "$@" "$p"
  done
  [ $# -gt 0 ] || return 0
  find "$@" \( -name target -o -name node_modules \) -prune -o -type f \( -name '*.yml' -o -name '*.yaml' -o -name '*.sh' -o -name '*.mjs' -o -name justfile \) -print0 > "$tmp/cmd.list" || die "find failed"
  grep_list "$tmp/cmd.list" 'meldframe-principal\??/(mint|test-support)' "$tmp/cmd.hits"
  while IFS= read -r hit; do
    file=${hit%%:*}
    rest=${hit#*:}
    line=${rest%%:*}
    text=${rest#*:}
    file=${file#./}
    case $file in
      scripts/ci/principal-mint.sh | scripts/ci/selftest-principal-mint.sh) continue ;;
    esac
    code=${text#"${text%%[![:space:]]*}"}
    case $code in
      '#'*) continue ;;
    esac
    printf '%s:%s: %s\n' "$file" "$line" 'a feature of meldframe-principal switched on from a command line or a script enables it for the whole build: use [dev-dependencies] (ADR-0022)' >> "$out"
  done < "$tmp/cmd.hits"
}

rule_calls
rule_manifests
rule_cmdline

if [ -s "$out" ]; then
  sort -t: -k1,1 -k2,2n "$out" || die "sort failed"
  exit 1
fi
exit 0
