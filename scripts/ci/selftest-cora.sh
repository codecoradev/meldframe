# shellcheck shell=sh disable=SC2154,SC2034
# The Cora cases of selftest.sh (the review of cora-review.yml): which globs .cora.yaml ignores, the key of the verdict
# cache, whether a pull request has anything to read, and what a run of the action amounts to. Sourced by selftest.sh, which
# gives it `here` and `fail`; it is not run on its own.
# The Cora review of cora-review.yml: which globs .cora.yaml ignores, the key of the verdict cache, whether a pull request
# has anything to review, and what a run of the action amounts to.
# globs <label> <want, globs joined by a space> <.cora.yaml text>
globs() {
  printf '%s\n' "$3" > "$cora/cfg.yaml"
  got=$(sh "$here/cora-ignore-globs.sh" "$cora/cfg.yaml" | tr '\n' ' ' | sed 's/ $//')
  if [ "$got" = "$2" ]; then echo "pass  cora globs: $1"; else echo "FAIL  cora globs: $1 (wanted '$2', got '$got')"; fail=1; fi
}
cora=$(mktemp -d)
globs "double quotes, single quotes, a bare item and trailing comments" '*.lock *.png plain/**' 'focus:
  - security
ignore:
  files:
    - "*.lock"   # a comment
    # a line comment
    - '"'"'*.png'"'"'
    - plain/**
  rules:
    - rule: r
      files:
        - "**/tests/**"
hook:
  mode: block'
globs "the files of a rule are not listed" '' 'ignore:
  rules:
    - rule: index-breaking-change
      files:
        - "**/*.rs"'
globs "a flow list is not read" '' 'ignore:
  files: ["*.lock", "*.png"]'
globs "files of another key are not read" '*.lock' 'other:
  files:
    - "x"
ignore:
  files:
    - "*.lock"
later:
  files:
    - "y"'
globs "no ignore key" '' 'focus:
  - security'
globs "an empty file" '' ''
if [ -z "$(sh "$here/cora-ignore-globs.sh" "$cora/does-not-exist.yaml")" ]; then echo "pass  cora globs: a missing file lists nothing"; else echo "FAIL  cora globs: a missing file"; fail=1; fi
root_globs=$(sh "$here/cora-ignore-globs.sh" "$here/../../.cora.yaml" | tr '\n' ' ')
case "$root_globs" in
  *'*.lock'*) ;;
  *) echo "FAIL  cora globs: the .cora.yaml of this repository lists no *.lock (got '$root_globs')"; fail=1 ;;
esac
case " $root_globs" in
  *' **/tests/** '* | *'*.rs'*) echo "FAIL  cora globs: the .cora.yaml of this repository lists the files of a rule (got '$root_globs')"; fail=1 ;;
  *) echo "pass  cora globs: the .cora.yaml of this repository lists files and no rule's files" ;;
esac

# The key of the verdict cache, in a scratch repository: `main` has src/a.rs, src/c.rs, x/tests/golden/g.txt and tests/golden/r.txt;
# `feature` starts from it.
g() { git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"; }
repo="$cora/repo"; mkdir -p "$repo/src/golden" "$repo/x/tests/golden" "$repo/tests/golden"
(
  cd "$repo" && git init -q -b main . \
    && printf 'one\n' > src/a.rs && printf 'two\n' > src/c.rs && printf 'g\n' > x/tests/golden/g.txt && printf 'r\n' > tests/golden/r.txt && printf 'm\n' > src/golden/mod.rs && printf 'p\n' > src/golden_path.rs && printf 'l\n' > Cargo.lock \
    && g add -A && g commit -q -m base && g checkout -q -b feature && printf 'new\n' > src/n.rs && g add -A && g commit -q -m n
) >/dev/null 2>&1
printf 'ignore:\n  files:\n    - "*.lock"\n    - "**/tests/golden/**"\n' > "$cora/c.yaml"
printf 'workflow\n' > "$cora/w.yml"
# key <label> <want: same|differ|none> <reference key> <args of cora-cache-key.sh after the refs> ...  (the refs are main and HEAD)
ckey() { (cd "$repo" && sh "$here/cora-cache-key.sh" main HEAD "$@" 2>/dev/null); }
k0=$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)
case "$k0" in
  key=cora-verdict-v1-????????????????????????????????????????????????????????????????) echo "pass  cora key: a key of the right shape" ;;
  *) echo "FAIL  cora key: shape (got '$k0')"; fail=1 ;;
esac
# expect <label> <want: same|differ|none> <key>
kexp() {
  case "$2" in
    same) [ "$3" = "$k0" ] && got=same || got=wrong ;;
    differ) { [ -n "$3" ] && [ "$3" != "$k0" ]; } && got=differ || got=wrong ;;
    none) [ -z "$3" ] && got=none || got=wrong ;;
  esac
  if [ "$got" = "$2" ]; then echo "pass  cora key: $1"; else echo "FAIL  cora key: $1 (wanted $2, got '$3')"; fail=1; fi
}
kexp "the same inputs give the same key" same "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
kexp "another Cora version" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v2 m)"
kexp "another model" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 other)"
printf 'workflow2\n' > "$cora/w2.yml"
kexp "another workflow file" differ "$(ckey "$cora/c.yaml" "$cora/w2.yml" v1 m)"
printf 'ignore:\n  files:\n    - "*.lock"\n' > "$cora/c2.yaml"
kexp "another configuration" differ "$(ckey "$cora/c2.yaml" "$cora/w.yml" v1 m)"
kexp "no configuration still gives a key, another one" differ "$(ckey "$cora/none.yaml" "$cora/w.yml" v1 m)"
kexp "no workflow file gives no key" none "$(ckey "$cora/c.yaml" "$cora/none.yml" v1 m)"
kexp "no version gives no key" none "$(ckey "$cora/c.yaml" "$cora/w.yml" '' m)"
if (cd "$repo" && sh "$here/cora-cache-key.sh" nosuchref HEAD "$cora/c.yaml" "$cora/w.yml" v1 m >/dev/null 2>&1); then echo "FAIL  cora key: a base that does not exist gave a key"; fail=1; else echo "pass  cora key: a base that does not exist gives no key"; fi
# A change to an ignored file does not change the key; a change to a file the review reads does.
(cd "$repo" && printf 'g2\n' > x/tests/golden/g.txt && printf 'l2\n' > Cargo.lock && g commit -q -am goldens) >/dev/null 2>&1
kexp "a change of a golden and of a lock file" same "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && printf 'r2\n' > tests/golden/r.txt && g commit -q -am rootgolden) >/dev/null 2>&1
kexp "a tests/golden at the root is not left out (a leading **/ needs a directory before it)" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
# A golden deeper than the one the working directory has (the glob is not expanded against the files that are there).
(cd "$repo" && mkdir -p a/b/tests/golden && printf 'z\n' > a/b/tests/golden/z.txt && g add -A && g commit -q -m deepgolden) >/dev/null 2>&1
kexp "a golden in a deeper directory than any golden of the working directory" same "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
# Code whose name has golden in it is code: it is in the key.
(cd "$repo" && printf 'm2\n' > src/golden/mod.rs && g commit -q -am m2) >/dev/null 2>&1
kexp "a change of src/golden/mod.rs (code, not a golden)" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1 && printf 'p2\n' > src/golden_path.rs && g commit -q -am p2) >/dev/null 2>&1
kexp "a change of src/golden_path.rs (code, not a golden)" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
# The name of the base is in the key: a pass into develop is not a pass into main (here the same commit under two names).
(cd "$repo" && g branch -q other main) >/dev/null 2>&1
kexp "another base branch name, the same commit" differ "$(cd "$repo" && sh "$here/cora-cache-key.sh" other HEAD "$cora/c.yaml" "$cora/w.yml" v1 m 2>/dev/null)"
(cd "$repo" && printf 'new2\n' > src/n.rs && g commit -q -am src) >/dev/null 2>&1
kexp "a change of a source file" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
kexp "the state of the start again" same "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
# The base moves and the branch is brought up to date by a merge: same diff, same key.
(cd "$repo" && g checkout -q main && printf 'later\n' > src/c.rs && g commit -q -am later && g checkout -q feature && g merge -q --no-edit main) >/dev/null 2>&1
kexp "the branch is brought up to date (the base commit is not in the key)" same "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
# A rename counts as the deletion of the old path and the addition of the new one, whatever the paths are.
(cd "$repo" && g mv src/a.rs src/b.rs && g commit -q -m rename) >/dev/null 2>&1
kexp "a renamed file" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1 && g mv src/a.rs x/tests/golden/a.rs && g commit -q -m torename) >/dev/null 2>&1
kexp "a file renamed into an ignored directory (the old path is gone from the code)" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
# A glob that cannot be turned into an exact pathspec is not used: its files stay in the key.
printf 'ignore:\n  files:\n    - "src/[n].rs"\n    - "!src/**"\n    - "src/{n,m}.rs"\n' > "$cora/c3.yaml"
base3=$(ckey "$cora/c3.yaml" "$cora/w.yml" v1 m)
(cd "$repo" && printf 'new3\n' > src/n.rs && g commit -q -am n3) >/dev/null 2>&1
if [ -n "$base3" ] && [ "$base3" != "$(ckey "$cora/c3.yaml" "$cora/w.yml" v1 m)" ]; then echo "pass  cora key: a glob with a class, a negation or braces leaves nothing out"; else echo "FAIL  cora key: an unusable glob left a file out"; fail=1; fi
(cd "$repo" && g reset -q --hard HEAD~1) >/dev/null 2>&1
# Nothing to key: an empty diff, and a diff of ignored files only.
kexp "an empty diff gives no key" none "$(cd "$repo" && sh "$here/cora-cache-key.sh" HEAD HEAD "$cora/c.yaml" "$cora/w.yml" v1 m 2>/dev/null)"
(cd "$repo" && g checkout -q -b onlygolden main && printf 'g3\n' > x/tests/golden/g.txt && g commit -q -am og) >/dev/null 2>&1
if (cd "$repo" && sh "$here/cora-cache-key.sh" main onlygolden "$cora/c.yaml" "$cora/w.yml" v1 m >/dev/null 2>&1); then echo "FAIL  cora key: a diff of ignored files only gave a key"; fail=1; else echo "pass  cora key: a diff of ignored files only gives no key"; fi
# A file name with a space and a binary file are part of the diff.
(cd "$repo" && g checkout -q feature && printf 'sp\n' > "src/a b.rs" && g add -A && g commit -q -m sp) >/dev/null 2>&1
kexp "a file name with a space" differ "$(ckey "$cora/c.yaml" "$cora/w.yml" v1 m)"
rm -rf "$cora"

# scope <label> <want: true|false> <files, one per line> [base]   (does the Cora review have anything to read?)
scope() {
  got=$(printf '%s\n' "$3" | sh "$here/cora-scope.sh" "${4:-develop}")
  if [ "$got" = "review=$2" ]; then echo "pass  cora scope: $1"; else echo "FAIL  cora scope: $1 (wanted review=$2, got $got)"; fail=1; fi
}
scope "notes under docs/" false "docs/epics.md
docs/adr/0001-x.md"
scope "a golden" false "frontends/rune/crates/features/activity-ui-rune/tests/golden/a.txt"
scope "a golden of the desktop app" false "frontends/rune/apps/desktop/tests/golden/a.txt"
scope "a lock file" false "frontends/rune/Cargo.lock
Cargo.lock"
scope "the generated types" false "packages/protocol/src/generated/Action.ts"
scope "all four kinds together" false "docs/prd.md
a/tests/golden/b.txt
Cargo.lock
packages/protocol/src/generated/Event.ts"
scope "one source file among notes" true "docs/prd.md
crates/core/meldframe-render/src/lib.rs"
scope "one source file among goldens" true "a/tests/golden/b.txt
crates/x/src/lib.rs"
scope "no file names (the list could not be read)" true ""
scope "a release into main is always reviewed" true "docs/prd.md" main
scope "AGENTS.md" true "AGENTS.md"
scope "CLAUDE.md among notes" true "docs/prd.md
CLAUDE.md"
scope "CONTRIBUTING.md" true "CONTRIBUTING.md"
scope "an AGENTS.md under docs/" true "docs/AGENTS.md"
scope "a SKILL.md" true "skills/meldframe/SKILL.md"
scope "a file under skills/" true "skills/meldframe/other.md"
scope "a workflow" true ".github/workflows/ci.yml"
scope "a lock file under .github/" true ".github/workflows/x.lock"
scope "a script" true "scripts/ci/selftest.sh"
scope "a golden under scripts/" true "scripts/x/tests/golden/a.json"
scope "a golden under .github/" true ".github/tests/golden/a.json"
scope "a golden under .gitea/" true ".gitea/tests/golden/a.json"
scope "a golden under skills/" true "skills/x/tests/golden/a.json"
scope "a golden under .claude/" true ".claude/tests/golden/a.json"
scope "a lock file under .gitea/" true ".gitea/x.lock"
scope "a lock file under .claude/" true ".claude/x.lock"
scope "a lock file under skills/" true "skills/x.lock"
scope "a lock file under scripts/" true "scripts/x.lock"
scope "a file named golden_path.rs" true "src/golden_path.rs"
scope "src/golden/mod.rs is code" true "src/golden/mod.rs"
scope "a golden directory that is not under tests/" true "a/golden/b.txt"
scope "a tests/golden at the root is reviewed (a leading directory is needed)" true "tests/golden/b.txt"
scope ".cora.yaml" true ".cora.yaml"
scope "a file that only looks like docs/" true "docs.md"
scope "a directory that only looks like docs/" true "documents/a.md"
scope "a name that only looks like a lock" true "a.locked"
scope "a name that only looks like a golden directory" true "a/tests/goldens/b.txt"
scope "the renamed file out of the code into docs/" true "docs/x.md
crates/x/src/lib.rs"
# A name with a `*` in it is a name: in a directory that holds a lock file, `*` must not turn into that file's name.
sd=$(mktemp -d); : > "$sd/x.lock"
got=$(cd "$sd" && printf '*\n' | sh "$here/cora-scope.sh" develop); rm -rf "$sd"
if [ "$got" = "review=true" ]; then echo "pass  cora scope: a file named * is not expanded against the working directory"; else echo "FAIL  cora scope: a file named * (got $got)"; fail=1; fi
scope "the generated types folder but another one" true "packages/protocol/src/other.ts"

# classify <label> <want> <step outcome> <sarif text, or -none- for no file, -empty- for an empty file>
sarif_ok='{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"cora"}},"results":[]}]}'
sarif_warn='{"runs":[{"results":[{"level":"warning","message":{"text":"a style point"}}]}]}'
sarif_err='{"runs":[{"results":[{"level":"warning","message":{"text":"a"}},{"level":"error","message":{"text":"b"}}]}]}'
sarif_fallback='{"runs":[{"results":[{"level":"warning","message":{"text":"Cora AI review could not complete - LLM API was unavailable after 3 retry attempts."}}]}]}'
sarif_two='{"runs":[{"results":[{"level":"warning","message":{"text":"could not complete"}},{"level":"warning","message":{"text":"b"}}]}]}'
classify() {
  d=$(mktemp -d)
  case "$4" in
    -none-) ;;
    -empty-) : > "$d/r.sarif" ;;
    -link-) printf '%s' "$sarif_ok" > "$d/real"; ln -s real "$d/r.sarif" ;;
    *) printf '%s' "$4" > "$d/r.sarif" ;;
  esac
  got=$(sh "$here/cora-outcome.sh" classify "$3" "$d/r.sarif")
  rm -rf "$d"
  if [ "$got" = "class=$2" ]; then echo "pass  cora class: $1"; else echo "FAIL  cora class: $1 (wanted $2, got $got)"; fail=1; fi
}
classify "a review with no finding" pass success "$sarif_ok"
classify "a review with a finding below the line" pass success "$sarif_warn"
classify "a blocking verdict (the step failed, as the action ends it)" verdict-fail failure "$sarif_err"
classify "a step that succeeded with a blocking result" verdict-fail success "$sarif_err"
classify "a step that failed after a complete result" verdict-fail failure "$sarif_ok"
classify "the fallback of the action, step succeeded" no-verdict success "$sarif_fallback"
classify "the fallback of the action, step failed" no-verdict failure "$sarif_fallback"
classify "one result of two says could not complete" pass success "$sarif_two"
classify "no result file, step failed" no-verdict failure -none-
classify "no result file, step succeeded" no-verdict success -none-
classify "an empty result file (the action opens it before it runs)" no-verdict failure -empty-
classify "an empty result file, step succeeded" no-verdict success -empty-
classify "a file that is not JSON" no-verdict success "not json"
classify "JSON with no run" no-verdict success '{"runs":[]}'
classify "JSON that is not a result" no-verdict success '[1,2]'
classify "a run with results that are not objects" no-verdict success '{"runs":[{"results":[1]}]}'
classify "a timed out step with no file" no-verdict cancelled -empty-
classify "a cancelled step with a complete file and no error" no-verdict cancelled "$sarif_ok"
classify "a symbolic link in place of the file" no-verdict success -link-
classify "an outcome that is not known, complete file" no-verdict "" "$sarif_ok"
classify "a skipped step" no-verdict skipped "$sarif_ok"
if [ "$(sh "$here/cora-outcome.sh" classify success "/no/such/dir/r.sarif")" = "class=no-verdict" ]; then echo "pass  cora class: a file in a directory that is not there"; else echo "FAIL  cora class: no directory"; fail=1; fi

# final <label> <want: ok|bad> <reuse> <class 1> <class 2>   (the end of the job)
final() {
  if sh "$here/cora-outcome.sh" final "$3" "$4" "$5" >/dev/null 2>&1; then got=ok; else got=bad; fi
  if [ "$got" = "$2" ]; then echo "pass  cora final: $1"; else echo "FAIL  cora final: $1 (wanted $2, got $got)"; fail=1; fi
}
final "an identical diff passed before" ok true "" ""
final "an identical diff passed, attempts that did not run" ok true skipped skipped
final "the first attempt passed" ok "" pass ""
final "the first attempt passed, the second did not run" ok false pass ""
final "the first attempt blocked" bad "" verdict-fail ""
final "the first attempt blocked and a second one passed (it must not have run)" bad "" verdict-fail pass
final "no verdict, then a pass" ok "" no-verdict pass
final "an empty class (the classifier failed), then a pass" ok "" "" pass
final "no verdict, then a block" bad "" no-verdict verdict-fail
final "no verdict twice" bad "" no-verdict no-verdict
final "no verdict, the second attempt skipped" bad "" no-verdict ""
final "nothing at all" bad "" "" ""
final "reuse is only the word true" bad yes "" ""
final "reuse is only the word true (1)" bad 1 no-verdict ""
final "a class that is not known" bad "" passed ""
if sh "$here/cora-outcome.sh" nonsense >/dev/null 2>&1; then echo "FAIL  cora outcome: an unknown command passed"; fail=1; else echo "pass  cora outcome: an unknown command fails"; fi

# The scope list and .cora.yaml agree: what the scope calls a golden or a generated file, the key leaves out, with the
# configuration of this repository (a scratch repository with the same layout).
cora=$(mktemp -d); repo="$cora/repo"; mkdir -p "$repo/frontends/rune/apps/desktop/tests/golden" "$repo/packages/protocol/src/generated" "$repo/src"
printf 'w\n' > "$cora/w.yml"
(
  cd "$repo" && git init -q -b main . && printf 'a\n' > src/a.rs && printf 'g\n' > frontends/rune/apps/desktop/tests/golden/a.txt && printf 'e\n' > packages/protocol/src/generated/A.ts \
    && g add -A && g commit -q -m base && g checkout -q -b feature && printf 'n\n' > src/n.rs && g add -A && g commit -q -m n
) >/dev/null 2>&1
real="$here/../../.cora.yaml"
k1=$(cd "$repo" && sh "$here/cora-cache-key.sh" main HEAD "$real" "$cora/w.yml" v1 m 2>/dev/null)
(cd "$repo" && printf 'g2\n' > frontends/rune/apps/desktop/tests/golden/a.txt && printf 'e2\n' > packages/protocol/src/generated/A.ts && g commit -q -am og) >/dev/null 2>&1
k2=$(cd "$repo" && sh "$here/cora-cache-key.sh" main HEAD "$real" "$cora/w.yml" v1 m 2>/dev/null)
if [ -n "$k1" ] && [ "$k1" = "$k2" ]; then echo "pass  cora scope and key: a golden and a generated file are left out of the key by the .cora.yaml of this repository"; else echo "FAIL  cora scope and key: the .cora.yaml of this repository does not leave a golden and a generated file out of the key"; fail=1; fi
rm -rf "$cora"
