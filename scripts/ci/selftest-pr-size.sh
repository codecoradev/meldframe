# shellcheck shell=sh disable=SC2154,SC2034
# The size count of pr-size.sh and the steering-files rule of cora-steering.sh (sourced by selftest.sh; it shares `here` and `fail`).
ps=$(mktemp -d)
(
  cd "$ps" && git init -q -b main . \
    && git config user.name t && git config user.email t@example.com && git config commit.gpgsign false \
    && printf 'ignore:\n  files:\n    - "*.lock"\n    - "*.png"\n    - "package-lock.json"\n    - "**/tests/golden/**"\n' > .cora.yaml \
    && : > Cargo.lock && git add -A && git commit -q -m base && git checkout -q -b topic \
    && seq 1 30 > a.rs && mkdir -p crates/x/tests/golden && seq 1 5000 > crates/x/tests/golden/t.json \
    && seq 1 9 > Cargo.lock && seq 1 4 > package-lock.json \
    && git add -A && git commit -q -m topic
)
out=$(cd "$ps" && sh "$here/pr-size.sh" main topic .cora.yaml 2>&1)
case "$out" in
  "pr-size: 1 files, 30 changed lines (3 files not counted)") echo "pass  pr-size: goldens, a lockfile and package-lock.json are not counted" ;;
  *) echo "FAIL  pr-size: wanted 1 file and 30 lines with 3 not counted, got: $out"; fail=1 ;;
esac
out=$(cd "$ps" && sh "$here/pr-size.sh" main topic 2>&1)
case "$out" in
  *"4 files,"*) echo "pass  pr-size: with no config nothing is left out (there is no second list)" ;;
  *) echo "FAIL  pr-size: with no config wanted 4 files, got: $out"; fail=1 ;;
esac
(cd "$ps" && git checkout -q topic && seq 1 1200 > b.rs && git add -A && git commit -q -m big)
out=$(cd "$ps" && sh "$here/pr-size.sh" main topic .cora.yaml 2>&1); rc=$?
if [ "$rc" -eq 0 ] && [ "$out" = "pr-size: 2 files, 1230 changed lines (3 files not counted)" ]; then echo "pass  pr-size: a large pull request prints its count, no warning, exit 0"; else echo "FAIL  pr-size: wanted the plain count for 1230 lines and exit 0, got ($rc): $out"; fail=1; fi
out=$(cd "$ps" && sh "$here/pr-size.sh" main nosuchref .cora.yaml 2>&1); rc=$?
if [ "$rc" -ne 0 ]; then echo "pass  pr-size: a ref that does not resolve fails"; else echo "FAIL  pr-size: a bad ref passed"; fail=1; fi
(cd "$ps" && git checkout -q topic && mkdir -p frontends/rune sub && seq 1 7 > frontends/rune/Cargo.lock && seq 1 7 > sub/pic.png \
  && mkdir -p tests/golden && seq 1 99 > tests/golden/top.json && git add -A && git commit -q -m nested)
out=$(cd "$ps" && sh "$here/pr-size.sh" main topic .cora.yaml 2>&1 | head -1)
case "$out" in
  *"2 files, 1230 changed lines (6 files not counted)"*) echo "pass  pr-size: a lockfile in a subdirectory is not counted either" ;;
  *) echo "FAIL  pr-size: nested lockfile and top-level golden, got: $out"; fail=1 ;;
esac
rm -rf "$ps"

# cora-steering.sh: the files that steer an agent or CI are never on the ignore list. The .cora.yaml of this repository passes;
# each glob that would leave out one of them fails, and a glob that cannot be judged fails too.
st=$(mktemp -d)
if sh "$here/cora-steering.sh" "$here/../../.cora.yaml" > "$st/out" 2>&1 && [ ! -s "$st/out" ]; then echo "pass  cora steering: the .cora.yaml of this repository ignores no file that steers an agent or CI"; else echo "FAIL  cora steering: the .cora.yaml of this repository: $(cat "$st/out")"; fail=1; fi
steer() { # steer <label> <expect: ok|bad> <glob>
  printf 'ignore:\n  files:\n    - "*.lock"\n    - "%s"\n' "$3" > "$st/c.yaml"
  if sh "$here/cora-steering.sh" "$st/c.yaml" > "$st/out" 2>&1; then got=ok; else got=bad; fi
  if [ "$got" = "$2" ]; then echo "pass  cora steering: $1"; else echo "FAIL  cora steering: $1 (wanted $2, got $got: $(cat "$st/out"))"; fail=1; fi
}
steer "a golden glob is fine" ok '**/tests/golden/**'
steer "the protocol types are fine" ok 'packages/protocol/src/generated/**'
steer "package-lock.json is fine" ok 'package-lock.json'
steer "AGENTS.md by name fails" bad 'AGENTS.md'
steer "AGENTS.md at any depth fails" bad '**/AGENTS.md'
steer "CLAUDE.md fails" bad 'CLAUDE.md'
steer "CONTRIBUTING.md fails" bad 'CONTRIBUTING.md'
steer "every markdown file fails" bad '*.md'
steer "the whole of the .github directory fails" bad '.github/**'
steer "a directory name alone fails" bad '.github'
steer "the whole of the .gitea directory fails" bad '.gitea/**'
steer "workflow files by extension fail" bad '*.yml'
steer "scripts/ci fails" bad 'scripts/ci/**'
steer "one script of scripts/ci fails" bad 'scripts/ci/pr-size.sh'
steer "every shell script fails" bad '*.sh'
steer ".cora.yaml itself fails" bad '.cora.yaml'
steer "every yaml file fails" bad '*.yaml'
steer "skills fail" bad 'skills/**'
steer "everything fails" bad '**'
steer "a glob that cannot be judged fails" bad 'src/{a,b}.rs'
steer "a negated glob cannot be judged and fails" bad '!AGENTS.md'
if sh "$here/cora-steering.sh" "$st/no-such-file.yaml" >/dev/null 2>&1; then echo "FAIL  cora steering: a missing file passed"; fail=1; else echo "pass  cora steering: a missing file fails"; fi
rm -rf "$st"
