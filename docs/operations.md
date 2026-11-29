# Operating the server

What an operator sets, and why. The server is one process: `meldframe-server` (`apps/server`). It serves REST, MCP and two kinds of WebSocket from one listener, and keeps files in memory or in Postgres.

Every variable below is read once, at start. A value that is not valid stops the server with a message that names the variable (exit code 1), whether or not it is going to serve. An unset variable keeps the default, which is the value this server had before the variable existed, so nothing changes until an operator sets one. A variable that is set but empty is an error too (unset it to take the default): a template that leaves it empty is a mistake worth showing. Surrounding whitespace is trimmed; the rest must be digits.

At start the server prints one line with the effective values, after `listening on ...`:

```
limits max_connections=512 max_connections_per_client=32 live_max_streams=1024 live_streams_per_file=64 db_pool=8 ws_idle_secs=120 shutdown_secs=10
```

It holds numbers only. The parsing is `apps/server/src/settings.rs` (`parse_limit`, `Settings::from_lookup`) and its tests are `apps/server/tests/settings.rs` (the rules) and `apps/server/tests/start_env.rs` (the real binary).

## Variables

| Variable | Default | Bounds | What it protects | When to raise it |
|---|---|---|---|---|
| `MELDFRAME_MAX_CONNECTIONS` | 512 | 1 to 65,536 | The file descriptors and memory of the process: open TCP connections, REST, MCP and WebSocket together. A connection over the cap waits in the OS backlog; it is not refused. | Clients wait to connect while the server is idle. Raise `ulimit -n` (`LimitNOFILE` under systemd) first: each connection is a descriptor, and the database pool and the asset files need some too. |
| `MELDFRAME_MAX_CONNECTIONS_PER_CLIENT` | 32 | 1 to 65,536, and not above `MELDFRAME_MAX_CONNECTIONS` | One client taking every connection. A client is an IPv4 address or an IPv6 /64. A connection over the cap is closed at once. | Many people share one address (an office, a campus). Behind a reverse proxy in `MELDFRAME_TRUSTED_PROXIES` the cap still counts the proxy's connections, not the clients', so set it equal to `MELDFRAME_MAX_CONNECTIONS` there. |
| `MELDFRAME_LIVE_MAX_STREAMS` | 1,024 | 1 to 65,536 | Live streams across all files. One WebSocket on `/v1/live/{file}` is one stream. A subscribe over the cap is refused with a status before the upgrade. | Subscribes are refused while the connection cap has room. Raise it with `MELDFRAME_MAX_CONNECTIONS`, never alone (see below). |
| `MELDFRAME_LIVE_STREAMS_PER_FILE` | 64 | 1 to 65,536 | The streams on one file, so one popular file cannot use the whole server-wide cap. | A file is opened by more than 64 people and agents at once. |
| `MELDFRAME_DB_POOL` | 8 | 1 to 100 | The connections the process opens to Postgres. 100 is the `max_connections` a stock Postgres starts with, so a larger pool could not be served by a default database. Ignored without `DATABASE_URL`. | Calls wait on the pool (slow store calls with a quiet database) and Postgres has connections to spare: leave room for other clients of that database and for its own reserved ones. |
| `MELDFRAME_WS_IDLE_SECS` | 120 | 1 to 3,600 | A submit socket (`/v1/ws`) that has sent no frame for this long is closed. It does not apply to the live socket, which has its own silence rule (below). | Submit clients that stay quiet for minutes and should not reconnect. Lower it to free connections sooner. |
| `MELDFRAME_SHUTDOWN_SECS` | 10 | 1 to 120 | The most time the server spends draining after SIGTERM or SIGINT before it exits (see "Stopping the server"). | Calls that take longer than 10 s are cut off by a stop. An orchestrator's stop timeout must be longer than this. |

A variable that has an upper bound has it as a guard against a typo, not as a statement of capacity. None of the ceilings was load tested.

### Relationships the server checks

- `MELDFRAME_MAX_CONNECTIONS_PER_CLIENT` above `MELDFRAME_MAX_CONNECTIONS` is refused at start: the per-client cap could never bind, so one of the two is a mistake. Equal is how a deployment turns the per-client cap off.
- When only `MELDFRAME_MAX_CONNECTIONS` is set, and below 32, the per-client cap follows it down (it takes the lower of 32 and the connection cap), so setting a small connection cap alone is not an error.
- `MELDFRAME_LIVE_STREAMS_PER_FILE` above `MELDFRAME_LIVE_MAX_STREAMS` is accepted: the lower one binds, and nothing breaks.
- `MELDFRAME_LIVE_MAX_STREAMS` above `MELDFRAME_MAX_CONNECTIONS` is accepted, and it is the default (1,024 against 512): see the next section for what that means.

### Not settable yet

These are still constants in the code: the request rate buckets per client address and per principal, the slots for calls in flight (32 in all and 4 per principal for REST and the live handshake, 16 and 8 for live calls after it, 8 and 2 for `seen`), the header read timeout (10 s), the send timeout of a WebSocket (10 s), the heartbeat (15 s) and the silence limit of a live stream (45 s), the number of open files (256) and the body size. Change them in the code, with a test, when a deployment needs another value.

## How the limits fit together

Each statement is marked **code** when it was read in the source and checked by a test or by reading, or **reasoning** when it follows from the code but nobody measured it. Nothing on this page comes from a load test.

1. **Connections come first.** (code) `CappedListener` takes a slot from one global count before it accepts, and a slot from a per-client count after. Every WebSocket is a connection, so there can never be more live streams than connections: one socket is one stream. The default stream cap (1,024) is above the default connection cap (512), so by default the connection cap binds first and the server-wide stream cap is a second line that is not reached. The per-file cap (64) can bind earlier, on a busy file. Raising only `MELDFRAME_MAX_CONNECTIONS` therefore raises the live capacity up to 1,024 and no further; raise both to go beyond.
2. **The per-client cap counts addresses, and a proxy is one address.** (code) Without `MELDFRAME_TRUSTED_PROXIES` every client behind a proxy shares the proxy's address, for the connection cap and for the request rate bucket of that address (a burst of 60, then 30 a second). With the proxy listed, the rate bucket counts the real client, but the connection cap still counts the proxy. (reasoning) A reconnect after a restart, from many clients behind one unlisted address, is therefore paced by that bucket and not by this server's speed.
3. **Calls that touch the store go through slots.** (code) A REST or MCP call, and the handshake of a live socket, wait for one of 32 slots (4 for one principal) and run on tokio's blocking threads; calls made on a live socket after the handshake have 16 slots of their own, so sockets cannot take the places REST needs. A call without a slot is answered `unavailable`.
4. **One lock sits in front of the rooms.** (code) `SharedServer` holds the whole `Server` behind one mutex, so the writes and reads that go through it run one at a time, whatever the number of slots or pool connections. (reasoning) The store calls made inside that lock therefore use one pool connection at a time. The pool can be used in parallel only by code that reaches a store without that lock. Which paths those are was not traced; the batch headers, the checkpoints, the critique lists and the asset accounting are the candidates, since they have their own stores. This is why the default pool of 8 is not obviously too small for 56 slots, and why raising it is useful only when those paths are busy. The answer is a measurement on your deployment, not a rule.
5. **The pool and Postgres.** (code) The pool opens at most `MELDFRAME_DB_POOL` connections when it needs them. (reasoning) The sum over all server processes and other clients must stay under Postgres's `max_connections`. A pool of 1 is accepted; a store test with one connection writes and restores a file (`apps/server/tests/pg_pool.rs`), which does not prove every path works with one.
6. **Memory.** (code) Each live stream has a queue of at most 256 frames and a hub keeps a window of 256 durable frames per file; a client that falls behind is resynced and then dropped when it stalls for 30 s. (reasoning) The memory of a stream is therefore bounded, and its size depends on the frames; it was not measured. Size `MELDFRAME_LIVE_MAX_STREAMS` from the memory you give the process and a measured resident size under your own load.
7. **Silence.** (code) A submit socket is closed after `MELDFRAME_WS_IDLE_SECS` with no frame. A live socket is not: the client must send a JSON `ping` within 45 s or the timer drops its stream. The two limits are independent, so changing the first does not change how soon a quiet live client is dropped.

## Suggested order when a limit is hit

1. Read the `limits` line of the log, to be sure of the values in force.
2. Raise the descriptor limit of the process above the new connection cap plus the pool size plus a margin (a hundred or so).
3. Change one variable at a time and watch the memory of the process, the count of connections and the wait for the pool before changing the next.

## Stopping the server

The server stops cleanly on SIGTERM and SIGINT (Ctrl-C); it needs no other signal handling from an orchestrator. In order:

1. **Stop accepting.** The listening socket is closed, so a new connection is refused by the operating system. Connections that are idle between requests are closed.
2. **Tell every WebSocket to go away.** The live socket (`/v1/live/{file}`) and the submit socket (`/v1/ws`) each send a close frame with code 1001 ("going away") and the reason "the server is shutting down, reconnect", and end. A client sees the close at once, instead of finding out from 45 s of silence, and starts its normal reconnect: the editor backs off from 1 s, doubling to 30 s, and asks for what it missed with `after=N` (code: `meldframe-app`, `link/timing.rs`). Nothing the client has not been sent is lost: accepted ops are in the store before they are announced.
3. **Let calls in flight finish.** A REST or MCP request that was being served when the signal came is answered as usual, and its connection closes after it. A call cut by the exit at the end of the time is a store transaction that commits or does not (reasoning from the code of `PgStore::append`; the process was not killed in the middle of one to see).
4. **Wait for the connections to end,** at most `MELDFRAME_SHUTDOWN_SECS` (10 by default). The count is that of the slots of `MELDFRAME_MAX_CONNECTIONS`, so an upgraded socket counts until its connection is gone. A client that never reads the close does not hold the server: its socket is dropped after the close is sent (or after the 10 s send time of a socket that does not read), and the wait ends at the limit in any case.
5. **End the Postgres pool and exit 0.** Idle connections are closed and a call still running is given up to 2 s. The log says `stopped: every connection ended`, or `stopped: N connection(s) still open were left` when the time ran out.

A second signal while this runs ends the process at once with exit code 1. A server that was told to stop and has nothing open exits as soon as step 4 sees no connection, so a stop is usually far shorter than the limit.

What an orchestrator sets: a stop timeout longer than `MELDFRAME_SHUTDOWN_SECS` plus a few seconds (Kubernetes `terminationGracePeriodSeconds`, Docker `--stop-timeout`, systemd `TimeoutStopSec`), so the process leaves by itself with code 0 and is not killed in the middle of step 4. Send SIGTERM, which is what each of them does first.

What clients do: every client that had a socket reconnects, all at about the same moment, to the new process. (reasoning) The first retry is after about 1 s, so a restart is a herd of reconnects; the limits that bound it are the per-address request bucket of the next process (the handshake of a live socket is a call), the slots for calls in flight and the connection caps above. A rolling restart of several processes behind a proxy spreads the herd; one process does not. This was not measured.

Not covered: a request that stays open for longer than the limit (a long answer, a client that sends its body slowly) is left when the time ends, because nothing here cancels a call. The server does not hand open sockets to a new process; a restart without a gap needs a proxy that holds new connections for the time of the swap.

Tests: `apps/server/tests/shutdown_serve.rs` and `shutdown_live.rs` (the seam, `serve_with_shutdown`, with a flag set by hand), `shutdown_signals.rs` (what the first and the second signal do) and `shutdown_process.rs` (the real binary and the real SIGTERM, Unix only).
