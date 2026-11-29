#!/bin/bash
# Start / stop the release server for one measurement (BIN: the binary, default $CARGO_TARGET_DIR/release/meldframe-server;
# DIR: where server.pid and server.log go, default /tmp/ws-load; PORT: default 18080). Tokens go through the environment, never argv.
#   server.sh start [ulimit-n]   -> prints the pid, writes server.pid and server.log
#   server.sh stop
BIN=${BIN:-${CARGO_TARGET_DIR:-target}/release/meldframe-server}
DIR=${DIR:-/tmp/ws-load}
mkdir -p "$DIR"
PORT=${PORT:-18080}
case "$1" in
  start)
    # one random secret for this machine; the client derives the same tokens from it (wsload.mjs), nothing is in the source
    [ -s "$DIR/secret" ] || { umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$DIR/secret"; }
    secret=$(cat "$DIR/secret")
    tok() { printf '%s' "$secret-$1" | sha256sum | cut -c1-32; }
    spec=""
    for w in 0 1 2 3; do for k in $(seq 0 11); do kk=$(printf %02d $k); spec+="t${w}x${k}-$(tok token-$w-$k):ws_meas$w:agent:s$w$kk,"; done; done
    for w in 0 1 2 3; do spec+="w${w}-$(tok writer-$w):ws_meas0:agent:w$w,"; done
    spec=${spec%,}
    [ -n "$2" ] && ulimit -n "$2"
    export MELDFRAME_LISTEN=127.0.0.1:$PORT MELDFRAME_DEV_TOKENS="$spec" MELDFRAME_ALLOW_DEV_TOKENS=1
    unset DATABASE_URL
    # a fresh asset dir keeps the run away from the default one
    export MELDFRAME_ASSETS_DIR=$DIR/assets
    nohup "$BIN" > "$DIR/server.log" 2>&1 &
    echo $! > "$DIR/server.pid"
    for _ in $(seq 1 50); do grep -q "^listening" "$DIR/server.log" && break; sleep 0.2; done
    cat "$DIR/server.pid"
    ;;
  stop)
    [ -f "$DIR/server.pid" ] && kill "$(cat "$DIR/server.pid")" 2>/dev/null; sleep 0.5; rm -f "$DIR/server.pid"
    ;;
esac
