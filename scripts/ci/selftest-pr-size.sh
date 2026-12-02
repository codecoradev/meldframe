# shellcheck shell=sh disable=SC2154,SC2034
# The size count of pr-size.sh (sourced by selftest.sh; it shares `here` and `fail`).
ps=$(mktemp -d)
(
  cd "$ps" && git init -q -b main . \
    && git config user.name t && git config user.email t@example.com && git config commit.gpgsign false \
    && printf 'ignore:\n  files:\n    - "*.lock"\n    - "*.png"\n    - "**/tests/golden/**"\n' > .cora.yaml \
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
  *"3 files,"*) echo "pass  pr-size: with no config only package-lock.json is left out" ;;
  *) echo "FAIL  pr-size: with no config wanted 3 files, got: $out"; fail=1 ;;
esac
(cd "$ps" && git checkout -q topic && seq 1 1200 > b.rs && git add -A && git commit -q -m big)
out=$(cd "$ps" && sh "$here/pr-size.sh" main topic .cora.yaml 2>&1); rc=$?
if [ "$rc" -eq 0 ] && printf '%s' "$out" | grep -q '::warning::pr-size: .*1230 changed lines'; then echo "pass  pr-size: a size over 1,000 lines warns and exits 0"; else echo "FAIL  pr-size: wanted a warning for 1230 lines, got ($rc): $out"; fail=1; fi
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
