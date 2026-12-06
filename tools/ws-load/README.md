# ws-load

The load generator that measured the live sockets of `meldframe-server` (`docs/operations.md`, "What was measured"). Node 22, no dependencies: a hand-written WebSocket client over `net`, so that each connection can bind its own loopback source address (127.0.x.y), which the per-client cap of the server (32 connections per address) needs. `slowclient.py` is the one client that stops reading (a 2 KiB receive buffer); `server.sh` starts and stops a release server with the identities the scenarios use. Measurement only: nothing here is part of the product or of any CI job.

Run it against a release build on loopback, with the in-memory store, as the client and the server then share the cores, so the delays it reports are an upper bound and contain no network or TLS.

```
# the tokens need the feature, and a release profile refuses them, so keep the debug assertions on (speed is the same)
CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo build --release -p meldframe-server --features dev-tokens
cd tools/ws-load
export BIN=../../target/release/meldframe-server   # or $CARGO_TARGET_DIR/release/meldframe-server
./server.sh start                                  # prints the pid; tokens go through the environment, never argv
node wsload.mjs idle   --port 18080 --pid $(cat /tmp/ws-load/server.pid) --n 500 --files 20 --window 60
./server.sh stop                                   # use a fresh server for every run
```

Scenarios (options after the name; each prints one JSON document with the samples of `/proc/<pid>`: RSS, threads, descriptors, CPU):

| Scenario | Options | What it does |
|---|---|---|
| `idle` | `--n 500 --files 20 --window 60` | N live connections over some files, then a window of silence (heartbeats only) |
| `fanout` | `--n 64 --rate 20 --dur 60 [--single 1]` | N subscribers on one file and writers over REST at a rate; delay from request start to frame receipt, p50 to p99 |
| `slow` | `--n 10 --rate 20 --dur 120 --pad 20000 --ping 1 --resume 110` | one subscriber that stops reading, the others read; when it is dropped and what it sees |
| `storm` | `--n 400 --files 8 --jitter 300 [--single 1]` | N clients connect at one instant, or spread over `--jitter` ms |
| `limits` | | the caps: 34 connections from one address, 66 subscribers on one file |
| `backlog` | `--extra 1200` | raw connects with the server full: what the accept queue holds |
| `cap512` | | 512 connections and the descriptors they use; start the server with `./server.sh start <ulimit-n>` |

`--single 1` puts every client on one identity (one workspace and actor), which shows the per-principal limits. The writers and subscribers use dev tokens that `server.sh` puts in `MELDFRAME_DEV_TOKENS` (through the environment, never argv). No token is written in the source: `server.sh start` makes a random secret once (`$DIR/secret`, mode 600, `DIR` defaults to `/tmp/ws-load`), the tokens of both sides are a SHA-256 of that secret and a name, and `wsload.mjs` reads the same file (or `WSLOAD_SECRET`); the slow client gets its token through its environment. Release builds refuse dev tokens without `MELDFRAME_ALLOW_DEV_TOKENS=1`, which `server.sh` sets (loopback only: never use it on a public address). Several workers or builds running on the same host change the idle numbers, so say what else ran when you record a result.
