#!/bin/sh
# The release binary holds no development token (ADR-0022, slice 13a). Usage: release-binary.sh [release|dev]
# (the profile it builds; CI builds release, `dev` is for a quick local run of the same checks). It builds the server as a
# release is built (`--no-default-features --features release`: every tool a deployment serves, no `example`, no
# `dev-tokens`), and proves the absence instead of a Rust test that cannot build both variants:
#   1. `cargo tree -e features` for that build names neither `dev-tokens` nor `example`;
#   2. the binary holds neither the `DevTokens` symbol nor the text of the parse error of a development token list, and
#      a control build of the same profile with `dev-tokens` holds all of them (a search that cannot find what is there
#      proves nothing);
#   3. it behaves as the build says: a set MELDFRAME_DEV_TOKENS, MELDFRAME_REVIEWERS or MELDFRAME_DEV_TOKEN_KINDS stops the
#      start and names the variable, a start with no way to sign in stops, and with the sign-in configuration it listens,
#      answers /v1/health and says 401 to /v1/session with no cookie.
# Every start of the binary runs in the background and is killed after ten seconds if it has not stopped when it must, so
# a refusal that stops happening fails the script and does not hang the job. Prints one line for each check and exits 1
# at the first that fails. Needs cargo, curl and a free loopback port; nothing here is GNU only (a stock Mac runs it).
set -eu

profile="${1:-release}"
case "$profile" in
  release) pflag="--release"; dir=release ;;
  dev) pflag=""; dir=debug ;;
  *) echo "release-binary: the profile is release or dev" >&2; exit 2 ;;
esac
features="--no-default-features --features release"

fail() { echo "FAIL  release-binary: $1" >&2; exit 1; }
pass() { echo "pass  release-binary: $1"; }

# One directory for what the script makes: the log, the copy of the binary and the assets directory.
work=$(mktemp -d)
log="$work/log"
assets="$work/assets"
mkdir "$assets"
pid=""
cleanup() { [ -z "$pid" ] || kill "$pid" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT

target=$(cargo metadata --format-version 1 --no-deps | grep -o '"target_directory":"[^"]*"' | sed 's/.*:"\(.*\)"/\1/')
built="$target/$dir/meldframe-server"

# shellcheck disable=SC2086
cargo build --locked -p meldframe-server $features $pflag
[ -x "$built" ] || fail "no binary at $built"
# The control build below writes the same path: this copy is the binary that every check but the control is about.
bin="$work/meldframe-server"
cp "$built" "$bin"

# 1. The feature graph.
# `-i` inverts the tree so that the features enabled on the server itself are listed: without it the root's own features
# are not shown and the check could not fail. The listing must hold the feature we know is there, or it proves nothing.
# shellcheck disable=SC2086
graph=$(cargo tree --locked -p meldframe-server $features -e features -i meldframe-server)
printf '%s\n' "$graph" | grep -q 'feature "release"' || fail "the feature graph does not list the release feature (the check is blind)"
for feature in dev-tokens example; do
  if printf '%s\n' "$graph" | grep -q "feature \"$feature\""; then
    fail "the feature graph of a release build holds $feature"
  fi
done
pass "the feature graph names neither dev-tokens nor example"

# 2. The binary. `-a` reads it as text, `-F` takes the pattern as it is.
# The symbol name is judged in the release profile only: a debug build keeps the debug info of every type of every linked
# crate, `DevTokens` of `meldframe-auth` included, whether or not the server uses it.
needles='invalid development token list
an entry is not token:workspace:actor
an entry has an empty part'
[ "$profile" != release ] || needles="DevTokens
$needles"
# The control: the same needles must be in a build that has the development tokens, in the same profile.
# shellcheck disable=SC2086
cargo build --locked -p meldframe-server --no-default-features --features release,dev-tokens $pflag
printf '%s\n' "$needles" | while IFS= read -r needle; do
  grep -a -q -F "$needle" "$built" || fail "the control build with dev-tokens does not hold \"$needle\": the search is blind"
done
printf '%s\n' "$needles" | while IFS= read -r needle; do
  if grep -a -q -F "$needle" "$bin"; then fail "the binary holds \"$needle\""; fi
done
pass "the binary holds no DevTokens symbol and no token list error text (a build with dev-tokens holds them all)"

# 3. What it does. The sign-in variables of a deployment, with an issuer nobody listens on (the start does not call it).
# A release build keeps the assets under an explicit directory and refuses to start without one, before it looks at who
# may sign in, so every start below names one.
port=$(awk 'BEGIN { srand(); print 20000 + int(rand() * 30000) }')
origin="http://127.0.0.1:$port"
# Every use is in the background, where a function runs in a subshell of its own: `exec` makes the server that subshell, so `$!` is the
# server's pid and the trap's `kill` reaches it. Without it `$!` is the subshell's and the server it started outlived the script (and,
# after a failed check, kept the port), because `kill` of a subshell does not reach its child.
oidc() {
  exec env -i MELDFRAME_LISTEN="127.0.0.1:$port" MELDFRAME_PUBLIC_ORIGIN="$origin" MELDFRAME_OIDC_ISSUER="http://127.0.0.1:9" \
    MELDFRAME_OIDC_CLIENT_ID=meldframe-web MELDFRAME_OIDC_CLIENT_SECRET=release-binary-check-secret-0123456789 \
    MELDFRAME_ASSETS_DIR="$assets" "$@"
}

# stops WHAT COMMAND...: runs a command that must stop by itself with a failure, in the background; fails if it is
# still running after ten seconds (the trap kills it) or if it exited with 0. Its output is in $log.
stops() {
  what=$1
  shift
  "$@" >"$log" 2>&1 &
  pid=$!
  waited=0
  while kill -0 "$pid" 2>/dev/null; do
    waited=$((waited + 1))
    [ "$waited" -le 100 ] || { cat "$log" >&2; fail "$what: the server was still running after ten seconds"; }
    sleep 0.1
  done
  if wait "$pid"; then status=0; else status=$?; fi
  pid=""
  [ "$status" != 0 ] || fail "$what: the server exited with 0"
}

for var in MELDFRAME_DEV_TOKENS MELDFRAME_REVIEWERS MELDFRAME_DEV_TOKEN_KINDS; do
  stops "$var did not stop the start" oidc "$var=0123456789abcdef-token:ws_1:agent:t" "$bin"
  grep -q "$var" "$log" || fail "the refusal of $var does not name it"
  if grep -q "listening on" "$log"; then fail "$var stopped nothing: the server listened"; fi
done
pass "a development variable stops the start and names itself"

stops "a start with no way to sign in" env -i MELDFRAME_LISTEN="127.0.0.1:$port" MELDFRAME_ASSETS_DIR="$assets" "$bin"
grep -q "no way to sign in" "$log" || { cat "$log" >&2; fail "the refusal of a start with no way to sign in says something else"; }
pass "a start with no way to sign in is refused"

oidc "$bin" >"$log" 2>&1 &
pid=$!
up=0
for _ in $(seq 1 100); do
  if grep -q "listening on" "$log"; then up=1; break; fi
  kill -0 "$pid" 2>/dev/null || break
  sleep 0.1
done
[ "$up" = 1 ] || { cat "$log" >&2; fail "the server did not listen with the sign-in configuration"; }
health=$(curl -s -o /dev/null -w '%{http_code}' "$origin/v1/health" || true)
[ "$health" = 200 ] || fail "/v1/health answered $health"
session=$(curl -s -o /dev/null -w '%{http_code}' "$origin/v1/session" || true)
[ "$session" = 401 ] || fail "/v1/session with no cookie answered $session"
if grep -q "release-binary-check-secret" "$log"; then fail "the server printed the client secret"; fi
pass "with the sign-in configuration it listens, is healthy and refuses a stranger"
