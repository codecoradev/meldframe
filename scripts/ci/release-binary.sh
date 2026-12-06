#!/bin/sh
# The release binary holds no development token (ADR-0022, slice 13a). Usage: release-binary.sh [release|dev]
# (the profile it builds; CI builds release, `dev` is for a quick local run of the same checks). It builds the server as a
# release is built (`--no-default-features --features release`: every tool a deployment serves, no `example`, no
# `dev-tokens`), and proves the absence instead of a Rust test that cannot build both variants:
#   1. `cargo tree -e features` for that build names no `dev-tokens` feature;
#   2. the binary holds neither the `DevTokens` symbol nor the text of the parse error of a development token list;
#   3. it behaves as the build says: a set MELDFRAME_DEV_TOKENS, MELDFRAME_REVIEWERS or MELDFRAME_DEV_TOKEN_KINDS stops the
#      start and names the variable, a start with no way to sign in stops, and with the sign-in configuration it listens,
#      answers /v1/health and says 401 to /v1/session with no cookie.
# Prints one line for each check and exits 1 at the first that fails. Needs cargo, curl and a free loopback port.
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

# shellcheck disable=SC2086
cargo build --locked -p meldframe-server $features $pflag

target=$(cargo metadata --format-version 1 --no-deps | grep -o '"target_directory":"[^"]*"' | sed 's/.*:"\(.*\)"/\1/')
bin="$target/$dir/meldframe-server"
[ -x "$bin" ] || fail "no binary at $bin"

# 1. The feature graph.
# `-i` inverts the tree so that the features enabled on the server itself are listed: without it the root's own features
# are not shown and the check could not fail. The listing must hold the feature we know is there, or it proves nothing.
# shellcheck disable=SC2086
graph=$(cargo tree --locked -p meldframe-server $features -e features -i meldframe-server)
printf '%s\n' "$graph" | grep -q 'feature "release"' || fail "the feature graph does not list the release feature (the check is blind)"
if printf '%s\n' "$graph" | grep -q 'feature "dev-tokens"'; then
  fail "the feature graph of a release build holds dev-tokens"
fi
pass "the feature graph names no dev-tokens"

# 2. The binary. `-a` reads it as text, `-F` takes the pattern as it is.
for needle in 'DevTokens' 'invalid development token list' 'an entry is not token:workspace:actor' 'an entry has an empty part'; do
  if grep -a -q -F "$needle" "$bin"; then fail "the binary holds \"$needle\""; fi
done
pass "the binary holds no DevTokens symbol and no token list error text"

# 3. What it does. The sign-in variables of a deployment, with an issuer nobody listens on (the start does not call it).
port=$(awk 'BEGIN { srand(); print 20000 + int(rand() * 30000) }')
origin="http://127.0.0.1:$port"
oidc() {
  env -i MELDFRAME_LISTEN="127.0.0.1:$port" MELDFRAME_PUBLIC_ORIGIN="$origin" MELDFRAME_OIDC_ISSUER="http://127.0.0.1:9" \
    MELDFRAME_OIDC_CLIENT_ID=meldframe-web MELDFRAME_OIDC_CLIENT_SECRET=release-binary-check-secret-0123456789 \
    MELDFRAME_ASSETS_DIR="$assets" "$@"
}
log=$(mktemp)
# A release build keeps the assets under an explicit directory and refuses to start without one, before it looks at
# who may sign in, so every start below names one (and the check of a start with no way to sign in would otherwise
# read the refusal of the directory).
assets=$(mktemp -d)
pid=""
cleanup() { [ -z "$pid" ] || kill "$pid" 2>/dev/null || true; rm -rf "$log" "$assets"; }
trap cleanup EXIT

for var in MELDFRAME_DEV_TOKENS MELDFRAME_REVIEWERS MELDFRAME_DEV_TOKEN_KINDS; do
  if oidc "$var=0123456789abcdef-token:ws_1:agent:t" "$bin" >"$log" 2>&1; then fail "$var did not stop the start"; fi
  grep -q "$var" "$log" || fail "the refusal of $var does not name it"
  grep -q "listening on" "$log" && fail "$var stopped nothing: the server listened"
done
pass "a development variable stops the start and names itself"

if env -i MELDFRAME_LISTEN="127.0.0.1:$port" MELDFRAME_ASSETS_DIR="$assets" "$bin" >"$log" 2>&1; then fail "a start with no way to sign in succeeded"; fi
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
grep -q "release-binary-check-secret" "$log" && fail "the server printed the client secret"
pass "with the sign-in configuration it listens, is healthy and refuses a stranger"
