#!/usr/bin/env bash
# The real stack for trying the sign-in by hand (ADR-0022, the M2 closing proof): the fake identity provider as a process
# (the binary `meldframe-fake-idp-serve` of `meldframe-fake-idp`) and the real `meldframe-server` with its sign-in routes, in memory, serving the built Rune
# web page (`frontends/rune/apps/web-rune/.web`, E8.4) from its own origin, which is what the cookie and the `Origin` check need. It starts both, waits until
# each is up, prints the address to open and one machine readable line, and stops both when it is stopped (Ctrl-C).
#
#   just dev-signin             (builds what is missing, then runs this)
#   bash scripts/dev-signin.sh
#
# Open the printed address (the page's live mode, `/?live=1`: without it the page shows its scene file and asks no server), press Sign in: the provider
# signs the scripted person in with no screen and the editor opens, with the bar of Approvals, Connected agents and Sign out.
# `<issuer>/end-session?client_id=<id>` ends that sign-in at the provider and delivers the back-channel logout to the server.
#
# Settings (environment): MELDFRAME_DEV_SIGNIN_PORT (default 8085; the server's port, which its public origin names),
# MELDFRAME_SERVER_BIN and MELDFRAME_FAKE_IDP_BIN (binaries to run; unset: built by cargo and found through
# `cargo metadata`), MELDFRAME_WEB_DIR (the build to serve; unset: frontends/rune/apps/web-rune/.web, built when missing by
# `bash frontends/rune/apps/web-rune/build.sh`, which needs the wasm-bindgen CLI of the Rune lock, see AGENTS.md),
# MELDFRAME_DEV_SIGNIN_NO_BUILD=1 (build nothing: a missing binary or build is an error; the browser check sets it).
# The client secret is made here from /dev/urandom for the run, handed to both processes through their environment, and
# never put on a command line, in a file or in the output. Loopback only: the fake signs with fixed test keys.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD

PORT=${MELDFRAME_DEV_SIGNIN_PORT:-8085}
case "$PORT" in
  ''|*[!0-9]*) echo "dev-signin: MELDFRAME_DEV_SIGNIN_PORT must be a number" >&2; exit 2 ;;
esac
{ [ "$PORT" -ge 1024 ] && [ "$PORT" -le 65535 ]; } || { echo "dev-signin: MELDFRAME_DEV_SIGNIN_PORT must be 1024 to 65535" >&2; exit 2; }
ORIGIN="http://127.0.0.1:$PORT"
CLIENT_ID=meldframe-web
NO_BUILD=${MELDFRAME_DEV_SIGNIN_NO_BUILD:-}
RUNE_WEB=$ROOT/frontends/rune/apps/web-rune/.web
WEB=${MELDFRAME_WEB_DIR:-$RUNE_WEB}

if [ -z "${MELDFRAME_SERVER_BIN:-}" ] || [ -z "${MELDFRAME_FAKE_IDP_BIN:-}" ]; then
  [ -n "$NO_BUILD" ] || cargo build -q -p meldframe-server -p meldframe-fake-idp
  TARGET=$(cargo metadata --format-version 1 --no-deps | grep -o '"target_directory":"[^"]*"' | sed 's/.*:"\(.*\)"/\1/')
  BINS="$TARGET/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}debug"
  : "${MELDFRAME_SERVER_BIN:=$BINS/meldframe-server}"
  : "${MELDFRAME_FAKE_IDP_BIN:=$BINS/meldframe-fake-idp-serve}"
fi
# The server runs from a scratch directory (it keeps uploaded assets in `.dev-assets` of its working directory), so the paths are absolute.
case "$MELDFRAME_SERVER_BIN" in /*) ;; *) MELDFRAME_SERVER_BIN="$ROOT/$MELDFRAME_SERVER_BIN" ;; esac
case "$MELDFRAME_FAKE_IDP_BIN" in /*) ;; *) MELDFRAME_FAKE_IDP_BIN="$ROOT/$MELDFRAME_FAKE_IDP_BIN" ;; esac
case "$WEB" in /*) ;; *) WEB="$ROOT/$WEB" ;; esac
[ -x "$MELDFRAME_SERVER_BIN" ] || { echo "dev-signin: no server binary at $MELDFRAME_SERVER_BIN (cargo build -p meldframe-server)" >&2; exit 1; }
[ -x "$MELDFRAME_FAKE_IDP_BIN" ] || { echo "dev-signin: no provider binary at $MELDFRAME_FAKE_IDP_BIN (cargo build -p meldframe-fake-idp)" >&2; exit 1; }

if [ ! -f "$WEB/index.html" ]; then
  [ -z "$NO_BUILD" ] || { echo "dev-signin: no build of the Rune page at $WEB (bash frontends/rune/apps/web-rune/build.sh)" >&2; exit 1; }
  [ "$WEB" = "$RUNE_WEB" ] || { echo "dev-signin: MELDFRAME_WEB_DIR has no index.html: $WEB" >&2; exit 1; }
  bash frontends/rune/apps/web-rune/build.sh
fi

SECRET=$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')
LOGS=$(mktemp -d)
IDP_PID=""
SERVER_PID=""

cleanup() {
  [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null && wait "$SERVER_PID" 2>/dev/null || true
  [ -n "$IDP_PID" ] && kill "$IDP_PID" 2>/dev/null && wait "$IDP_PID" 2>/dev/null || true
  rm -rf "$LOGS"
}
trap cleanup EXIT
trap 'exit 143' INT TERM
fail() {
  echo "dev-signin: $1" >&2
  for f in idp server; do [ -s "$LOGS/$f.log" ] && { echo "--- $f ---" >&2; cat "$LOGS/$f.log" >&2; }; done
  exit 1
}

# The provider first: the server needs its issuer, and the provider needs the server's origin for its redirect address.
(
  export MELDFRAME_FAKE_IDP_CLIENT_ID="$CLIENT_ID" MELDFRAME_FAKE_IDP_CLIENT_SECRET="$SECRET"
  exec "$MELDFRAME_FAKE_IDP_BIN" --origin "$ORIGIN"
) >"$LOGS/idp.log" 2>&1 &
IDP_PID=$!
ISSUER=""
for _ in $(seq 100); do
  ISSUER=$(sed -n 's/^READY //p' "$LOGS/idp.log" | head -n 1)
  [ -n "$ISSUER" ] && break
  kill -0 "$IDP_PID" 2>/dev/null || fail "the provider exited at start"
  sleep 0.1
done
[ -n "$ISSUER" ] || fail "the provider did not say where it listens"

# The real server, as a deployment starts it: the sign-in variables, the editor's build, and no database (memory).
(
  export MELDFRAME_LISTEN="127.0.0.1:$PORT" MELDFRAME_PUBLIC_ORIGIN="$ORIGIN" MELDFRAME_OIDC_ISSUER="$ISSUER"
  export MELDFRAME_OIDC_CLIENT_ID="$CLIENT_ID" MELDFRAME_OIDC_CLIENT_SECRET="$SECRET"
  export MELDFRAME_SIGNUP=open MELDFRAME_WEB_DIR="$WEB"
  cd "$LOGS"
  exec "$MELDFRAME_SERVER_BIN"
) >"$LOGS/server.log" 2>&1 &
SERVER_PID=$!
# The server prints where it listens once it has the port, and stops at start when it cannot have it: wait for that line first,
# so that another process on the port can never pass for the server in the health check below.
LISTENING=""
for _ in $(seq 300); do
  grep -q "^listening on 127.0.0.1:$PORT\$" "$LOGS/server.log" 2>/dev/null && { LISTENING=1; break; }
  kill -0 "$SERVER_PID" 2>/dev/null || fail "the server exited at start (is port $PORT in use? MELDFRAME_DEV_SIGNIN_PORT changes it)"
  sleep 0.2
done
[ -n "$LISTENING" ] || fail "the server did not say where it listens"
UP=""
for _ in $(seq 100); do
  kill -0 "$SERVER_PID" 2>/dev/null || fail "the server exited at start"
  curl -sf "$ORIGIN/v1/health" >/dev/null 2>&1 && { UP=1; break; }
  sleep 0.1
done
[ -n "$UP" ] || fail "the server did not answer /v1/health"

echo "Sign-in stack up (in memory; uploaded assets go to a scratch directory that is removed on exit). The provider is a fake with fixed test keys."
echo "  open       $ORIGIN/?live=1"
echo "  provider   $ISSUER (client $CLIENT_ID)"
echo "  end the sign-in at the provider (back channel): curl '$ISSUER/end-session?client_id=$CLIENT_ID'"
echo "Stop with Ctrl-C."
echo "READY {\"origin\":\"$ORIGIN\",\"issuer\":\"$ISSUER\",\"clientId\":\"$CLIENT_ID\"}"

# Stop when the server stops; a stopped provider is no reason to keep serving a page that cannot sign in.
wait "$SERVER_PID" || true
SERVER_PID=""
fail "the server stopped"
