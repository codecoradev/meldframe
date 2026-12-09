# Operating the server

What an operator sets, and why. The server is one process: `meldframe-server` (`apps/server`). It serves REST, MCP and two kinds of WebSocket from one listener, and keeps files in memory or in Postgres.

Every variable below is read once, at start. A value that is not valid stops the server with a message that names the variable (exit code 1), whether or not it is going to serve. An unset variable keeps the default, which is the value this server had before the variable existed, so nothing changes until an operator sets one. A variable that is set but empty is an error too (unset it to take the default): a template that leaves it empty is a mistake worth showing. Surrounding whitespace is trimmed; the rest must be digits.

At start the server prints one line with the effective values, after `listening on ...`:

```
limits max_connections=512 max_connections_per_client=32 live_max_streams=1024 live_streams_per_file=64 db_pool=8 ws_idle_secs=120 shutdown_secs=10 client_kinds=web,desktop,agent
```

It holds numbers and kind names only. The parsing is `apps/server/src/settings.rs` (`parse_limit`, `Settings::from_lookup`) and its tests are `apps/server/tests/settings.rs` (the rules) and `apps/server/tests/start_env.rs` (the real binary).

## Variables

| Variable | Default | Bounds | What it protects | When to raise it |
|---|---|---|---|---|
| `MELDFRAME_MAX_CONNECTIONS` | 512 | 1 to 65,536 | The file descriptors and memory of the process: open TCP connections, REST, MCP and WebSocket together. A connection over the cap is answered at once with a short 503 (`connections_full`, `Retry-After: 1`) and closed; it waits for nothing and holds no place. | Clients are refused with `connections_full` while the server is idle. Raise `ulimit -n` (`LimitNOFILE` under systemd) first: each connection is a descriptor, and the database pool and the asset files need some too. |
| `MELDFRAME_MAX_CONNECTIONS_PER_CLIENT` | 32 | 1 to 65,536, and not above `MELDFRAME_MAX_CONNECTIONS` | One client taking every connection. A client is an IPv4 address or an IPv6 /64. A connection over the cap is answered 429 (`connections_per_address`) and closed at once. | Many people share one address (an office, a campus). Behind a reverse proxy in `MELDFRAME_TRUSTED_PROXIES` the cap still counts the proxy's connections, not the clients', so set it equal to `MELDFRAME_MAX_CONNECTIONS` there. |
| `MELDFRAME_LIVE_MAX_STREAMS` | 1,024 | 1 to 65,536 | Live streams across all files. One WebSocket on `/v1/live/{file}` is one stream. A subscribe over the cap is refused with a status before the upgrade. | Subscribes are refused while the connection cap has room. Raise it with `MELDFRAME_MAX_CONNECTIONS`, never alone (see below). |
| `MELDFRAME_LIVE_STREAMS_PER_FILE` | 64 | 1 to 65,536 | The streams on one file, so one popular file cannot use the whole server-wide cap. | A file is opened by more than 64 people and agents at once. |
| `MELDFRAME_DB_POOL` | 8 | 1 to 100 | The connections the process opens to Postgres. 100 is the `max_connections` a stock Postgres starts with, so a larger pool could not be served by a default database. Ignored without `DATABASE_URL`. | Calls wait on the pool (slow store calls with a quiet database) and Postgres has connections to spare: leave room for other clients of that database and for its own reserved ones. |
| `MELDFRAME_WS_IDLE_SECS` | 120 | 1 to 3,600 | A submit socket (`/v1/ws`) that has sent no frame for this long is closed. It does not apply to the live socket, which has its own silence rule (below). | Submit clients that stay quiet for minutes and should not reconnect. Lower it to free connections sooner. |
| `MELDFRAME_CLIENT_KINDS` | unset: `web,desktop,agent` | a comma separated list of `web`, `desktop` and `agent` (not a number: no bounds above apply) | Which kinds of client the server serves (U12). A call whose credential is of another kind is refused `client_kind_refused` (403) on REST, `/mcp` and both WebSocket routes, with a message that names the kind. The kind is read from the credential, never from what the caller sends. An empty value, an empty entry or an unknown name stops the server at start. | Add `desktop` when a desktop build is released. Narrow it to switch a kind off (for example `web,agent` while no desktop build is allowed) without removing any code. |
| `MELDFRAME_MIN_CLIENT_VERSION` | unset: no minimum for any kind | `kind=major.minor.patch` entries, comma separated (`desktop=0.3.0`); each version is three decimal numbers of 1 to 9 digits with no leading zero, no `v` and no pre-release part (not a number: no bounds above apply) | The least version of each kind of client (E8.1.8). A kind with an entry must state its version in the `X-Meldframe-Client-Version` header on every call (REST, `/mcp` and both WebSocket routes, on the upgrade request); a call that states none, states something unreadable or states an older version is refused `client_too_old` (403, not retryable) with a message that tells the person to update and names the minimum. A kind with no entry is never asked for a version, so a browser or an agent that does not send the header is not affected. The kind is the credential's (`MELDFRAME_CLIENT_KINDS` above), the version is the client's own claim: it is a courtesy that keeps honest old builds off, not a defence against a client that lies. An empty value, an unknown kind, a bad version and a kind named twice stop the server at start. | Raise it when a desktop release must replace the old ones (a protocol change, a security fix); a person on an older build sees the update message in the app's status line. Unset it to stop asking. |
| `MELDFRAME_PUBLIC_ORIGIN` | unset: no protected resource | one origin in its canonical spelling: `https`, a lower case host of at least two labels, no path, no trailing slash, no user, no query (`http://127.0.0.1:8080` is allowed for a development server) (not a number: no bounds above apply) | The origin the server is reached at (ADR-0022, slice 15b). `/mcp` is then an OAuth protected resource whose identifier is this and `/mcp`. It is the operator's word: nothing a request says (`Host`, `X-Forwarded-*`, `Forwarded`) changes it. It is also the origin the editor and the API are served from: it names the sign-in cookies, a `POST` of a page must come from it, and the redirect address to register at the provider is this and `/v1/auth/callback` (ADR-0022, slice 13a). Set together with `MELDFRAME_OIDC_ISSUER`, `MELDFRAME_OIDC_CLIENT_ID` and a client secret: any of the four alone, an empty value or a value that is not valid stops the server at start with a message that names the variable and repeats no value. Read in every build, with or without the `mcp` feature. | Set it to the public name when agents connect through Gatehouse; behind a reverse proxy that rewrites the host, set it to the name clients use. |
| `MELDFRAME_OIDC_ISSUER` | unset: no protected resource | the issuer of the authorization server (Gatehouse): `https` and a plain address with no query or fragment (`http` only on loopback) (not a number: no bounds above apply) | The one authorization server named in the metadata document that a client reads (`GET /.well-known/oauth-protected-resource/mcp`, and the root form without `/mcp`) and followed from the `WWW-Authenticate` challenge of a 401 of `/mcp`. The sign-in client discovers the provider's endpoints and keys from it and judges every ID token and access token against it (ADR-0022, slices 11 and 15). Until the build has TLS (slice 10) only an `http` loopback issuer is taken: an `https` issuer stops the server at start, naming this variable. Set together with `MELDFRAME_PUBLIC_ORIGIN`, as above. | Set it to the issuer of the Gatehouse tenant that issues agent tokens. |
| `MELDFRAME_OIDC_CLIENT_ID` | unset: no sign-in | the id of the confidential web client at the provider, printable ASCII with no space, at most 2,048 bytes (not a number: no bounds above apply) | The client that `GET /v1/auth/login` signs a person in as (ADR-0022, slice 13a). Required with `MELDFRAME_PUBLIC_ORIGIN` and `MELDFRAME_OIDC_ISSUER`; set alone it stops the server at start. | Set it to the client registered for this server's `<origin>/v1/auth/callback`. |
| `MELDFRAME_OIDC_CLIENT_SECRET` or `MELDFRAME_OIDC_CLIENT_SECRET_FILE` | unset: no sign-in | the secret itself, or the path of a file that holds it (one trailing line break is dropped; the secret is 1,024 bytes at most); exactly one of the two (not a number: no bounds above apply) | The secret of that client. It is read from the environment or from a file, never from the command line, printed nowhere and repeated by no error. Both set, neither set, or a file that cannot be read stops the server at start naming the variable. Rotating it is a restart. | Prefer the file (a mounted secret) to the variable, which every process of the same user can read in `/proc`. |
| `MELDFRAME_SIGNUP` | `allow-list` | `allow-list` or `open` (not a number: no bounds above apply) | Who may sign up (ADR-0022, owner question 7). `allow-list`: only subjects named by `meldframe-server admin allow-subject`. `open`: anyone the provider admits, while fewer than 50 people exist; past that a sign-up is refused as `signup_closed` (the auth log says which of the reasons it was). Set without the sign-in variables it stops the server at start. | Use `open` for a trial and the list for anything with real people in it. |
| `MELDFRAME_TIER_SCOPES` | unset: `off` | `off` or `required` (not a number: no bounds above apply) | Whether the three risk tiers travel as scopes (`meldframe:read`, `meldframe:change`, `meldframe:delete`). With `required` the metadata lists them in `scopes_supported` and a challenge asks for `offline_access` and the three; with `off` only `offline_access` is advertised and no challenge carries a `scope`. Needs the two variables above (set alone it stops the server at start). Any other value stops the server at start. | Turn it to `required` when Gatehouse issues the tier words as scopes. |
| `MELDFRAME_WEB_DIR` | unset: no pages | an absolute path to the built editor (`apps/web/dist`): a directory with a regular `index.html` in it (a symlink to the directory is fine) (not a number: no bounds above apply) | The editor's files, served from the API's own origin (ADR-0022, slice 13c; "What the server serves" below). Checked at start, before the database is touched: an empty value, a relative path, a path that does not exist, a file, and a directory with no `index.html` each stop the server with a message that names this variable. Unset, the server serves no pages and the paths it has no route for are refused as before. The server prints `editor in <directory>` when it serves one. | Set it to the build of the editor on the host that runs the server, and to nothing on a host that only serves the API. Rebuild the editor (`npm run build` in `apps/web`, after `just wasm-build`) and restart: the directory is read for each request, but its resolved path and its `index.html` are checked once, at start. |
| `MELDFRAME_SHUTDOWN_SECS` | 10 | 1 to 120 | The most time the server spends draining after SIGTERM or SIGINT before it exits (see "Stopping the server"). | Calls that take longer than 10 s are cut off by a stop. An orchestrator's stop timeout must be longer than this. |

A variable that has an upper bound has it as a guard against a typo, not as a statement of capacity. None of the ceilings was load tested.

### The kind of a development token

Only a build with the cargo feature `dev-tokens` reads `MELDFRAME_DEV_TOKENS`, `MELDFRAME_REVIEWERS` and `MELDFRAME_DEV_TOKEN_KINDS` (ADR-0022, slice 13a): a build without it, which is a release, stops at start when any of the three is set and names it, and a build with it in the release profile refuses development tokens with no override (`MELDFRAME_ALLOW_DEV_TOKENS` is gone). A server with no development tokens needs the sign-in variables below or it does not start. `MELDFRAME_DEV_TOKENS` entries are `token:workspace:actor` and stay as they are. A development token has no kind of its own, so it is an `agent`, the same as every principal that is not marked otherwise (it fails closed). The kind comes from a second variable, `MELDFRAME_DEV_TOKEN_KINDS`: `token=kind` entries separated by commas (`<editor-token>=web,<app-token>=desktop`), the token written as in `MELDFRAME_DEV_TOKENS`. It is read once at start, from the environment and never from argv, like the tokens. An entry for a token that is not listed, an unknown kind, a token listed twice and an entry that is not `token=kind` stop the server at start with a message that names the variable and does not repeat the token. `whoami` shows the kind as `clientKind`.

Why `agent` is the default: with `MELDFRAME_CLIENT_KINDS` unset every kind is served, so a token with no kind keeps working and nothing changes. `.dev-token` is one token that `just web` (the editor) and `tools/connect-claude.sh` (an agent) both use, so no kind is right for all of its users; leaving it an `agent` means that narrowing `MELDFRAME_CLIENT_KINDS` to `web,desktop` refuses it until the operator marks it (`<.dev-token>=web`) or gives the editor a token of its own. Gatehouse replaces this with the kind of the credential itself (a native OAuth client registration, a sign-in cookie, an agent grant); the registration for a native client does not exist yet.

### Building and starting a release

The default features of `apps/server` are the release set, so `cargo build --release -p meldframe-server` has every module a deployment serves and neither the placeholder tool `example_edit` nor development tokens. The recipe the CI job `release-binary` builds and checks (`scripts/ci/release-binary.sh`) is the exact one an operator uses: `cargo build --release --locked -p meldframe-server --no-default-features --features release`. A developer adds `--features dev` (the placeholder tool and the development tokens); a release never does.

Every refusal that the environment, the address and the profile can make happens before the server opens its database (ADR-0022, slice 13a): an address that does not parse, no way to sign in, development tokens in a release profile or on a public address, a sign-in configuration that cannot be wired, a release build with no `MELDFRAME_ASSETS_DIR`. A host that is misconfigured stops with nothing connected and nothing migrated; only then does the server connect to Postgres, apply its migrations and serve. A release build needs `MELDFRAME_ASSETS_DIR` (an absolute path it can write to) and, unless it is meant to keep nothing, `DATABASE_URL`; without the sign-in variables below it does not start.

### What the server serves

The server serves the API, MCP and the two sockets. With `MELDFRAME_WEB_DIR` set it also serves the built editor from the same origin (ADR-0022, slice 13c), which the cookie and the `Origin` check need: the page and the API are one origin, `MELDFRAME_PUBLIC_ORIGIN`. Unset, it serves no pages.

- **What is a file and what is the API.** A request that no route took is answered by the site (a file of the build, or a 404 in the API's error shape), except under the API's own names: `/v1`, `/mcp`, `/captures` and `/.well-known`. A request there that no route took is refused as it was before the editor was mounted (a 401 with no credential, from the gate of `/mcp`). A file of the build is never served on those paths, and never shadows a route. There is no fallback to `index.html`: the editor's pages are query strings of `/`, and a missing asset is a 404.
- **Headers.** Every answer of the site carries `Content-Security-Policy` (`default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` and, when `MELDFRAME_PUBLIC_ORIGIN` is `https`, `Strict-Transport-Security: max-age=31536000`. The API's own answers do not carry them: the policy is the page's, and a second `Content-Security-Policy` on one response is enforced together with the first. A reverse proxy in front of the server must not add a different one.
- **TLS.** The server has none. A deployment terminates TLS in a reverse proxy and sets `MELDFRAME_PUBLIC_ORIGIN` to the `https` name clients use, which is also what makes the server send HSTS for the pages. The proxy should compress (the editor's `.wasm` is about 5 MB and goes out as it is) and may add headers of its own beyond the four, but not another policy. A request that hyper refuses before the site sees it (a malformed request line) has none of the headers; the proxy sets them on those answers.
- **The build directory** is the deployer's: the server's user must not be able to write to it, and nor must anyone who should not change the editor (a name swapped for a link between the check of a path and its open is out of reach of the server).

### Trying the sign-in by hand

`just dev-signin` (`scripts/dev-signin.sh`) runs the real stack of the sign-in on one machine, in memory (ADR-0022, the M2 closing proof): the fake identity provider as a process (`meldframe-fake-idp-serve`, a tool that nothing in a product depends on) and `meldframe-server` as `main.rs` starts it in a deployment, with the sign-in variables above and `MELDFRAME_WEB_DIR` on `apps/web/dist`. It builds the two binaries and the editor when they are missing (`just wasm-build` first builds the bridge), makes a throwaway client secret for the run and hands it to both processes through their environment (never a command line, a file or the output), prints the address to open (`http://127.0.0.1:8085/`; `MELDFRAME_DEV_SIGNIN_PORT` changes the port, which the public origin names) and stops both on Ctrl-C. Open it, press Sign in: the provider signs the scripted person in with no screen and the editor opens. `curl '<issuer>/end-session?client_id=meldframe-web'` (the issuer is printed) ends that sign-in at the provider, which posts the back-channel logout to the server: the sockets close with 4401 `session_ended` and the page shows the gate. The provider is a fake with fixed test keys, so this proves the server's side of the flow and says nothing about Gatehouse. `just web-signin-e2e` drives the same recipe in Chromium (`packages/web-access/scripts/signin-e2e.mjs`). (`packages/web-access/scripts/signin-e2e.mjs`). A Gatehouse instance on the same machine stands in for the provider at the sign-in steps: run its dev stack (`docker compose -f docker-compose.dev.yml up -d` for Postgres 18 — mount the volume at `/var/lib/postgresql`, not `/data`; `bun run dev` with `OAUTH_PROVIDER_ENABLED=true`, `OAUTH_ISSUER=http://127.0.0.1:8787/api/auth`, `ADMIN_EMAILS`, and `STATIC_WEB_DIR=dashboard/build`), apply its `migrations/0011_stepup_markers.sql` (better-auth's own migrate leaves `verification.identifier` unindexed, which the admin step-up proof needs), create the client at `POST /api/admin/oauth2/clients` (an admin user with 2FA; a `native` client takes the loopback http redirect), and name the issuer and the client in the sign-in variables. The provider's ID tokens carry 10 hours (`OAUTH_ID_TOKEN_TTL_S` default 36000), which is over the one hour the OIDC client recommends: set `MELDFRAME_OIDC_ID_TOKEN_TTL_S=36000` to accept them.

### Relationships the server checks

- `MELDFRAME_MAX_CONNECTIONS_PER_CLIENT` above `MELDFRAME_MAX_CONNECTIONS` is refused at start: the per-client cap could never bind, so one of the two is a mistake. Equal is how a deployment turns the per-client cap off.
- When only `MELDFRAME_MAX_CONNECTIONS` is set, and below 32, the per-client cap follows it down (it takes the lower of 32 and the connection cap), so setting a small connection cap alone is not an error.
- `MELDFRAME_LIVE_STREAMS_PER_FILE` above `MELDFRAME_LIVE_MAX_STREAMS` is accepted: the lower one binds, and nothing breaks.
- `MELDFRAME_LIVE_MAX_STREAMS` above `MELDFRAME_MAX_CONNECTIONS` is accepted, and it is the default (1,024 against 512): see the next section for what that means.

### Not settable yet

These are still constants in the code: the request rate buckets per client address and per principal, the slots for calls in flight (32 in all and 4 per principal for REST and the live handshake, 16 and 8 for live calls after it, 8 and 2 for `seen`), the header read timeout (10 s), the send timeout of a WebSocket (10 s), the heartbeat (15 s) and the silence limit of a live stream (45 s), the number of open files (256) and the body size. Change them in the code, with a test, when a deployment needs another value.

## How the limits fit together

Each statement is marked **code** when it was read in the source and checked by a test or by reading, or **reasoning** when it follows from the code but nobody measured it. The numbers of the next section were measured (one run each, on one machine); the statements here were not.

1. **Connections come first.** (code) `CappedListener` takes every connection off the OS queue and gives it a slot from one global count and then one from a per-client count; a connection that finds either count full is answered with a fixed refusal (503 `connections_full`, 429 `connections_per_address`) and closed, with no task and no place held (`refuse.rs`: one non-blocking read of at most 1 KiB, one write, a shutdown). Every WebSocket is a connection, so there can never be more live streams than connections: one socket is one stream. The default stream cap (1,024) is above the default connection cap (512), so by default the connection cap binds first and the server-wide stream cap is a second line that is not reached. The per-file cap (64) can bind earlier, on a busy file. Raising only `MELDFRAME_MAX_CONNECTIONS` therefore raises the live capacity up to 1,024 and no further; raise both to go beyond.
2. **The per-client cap counts addresses, and a proxy is one address.** (code) Without `MELDFRAME_TRUSTED_PROXIES` every client behind a proxy shares the proxy's address, for the connection cap and for the request rate bucket of that address (a burst of 60, then 30 a second). With the proxy listed, the rate bucket counts the real client, but the connection cap still counts the proxy. (reasoning) A reconnect after a restart, from many clients behind one unlisted address, is therefore paced by that bucket and not by this server's speed.
3. **Calls that touch the store go through slots.** (code) A REST or MCP call, and the handshake of a live socket, wait for one of 32 slots (4 for one principal) and run on tokio's blocking threads; calls made on a live socket after the handshake have 16 slots of their own, so sockets cannot take the places REST needs. A call without a slot is answered `unavailable` (the live handshake: `server_busy`, with `Retry-After: 1`).
4. **One lock sits in front of the rooms.** (code) `SharedServer` holds the whole `Server` behind one mutex, so the writes and reads that go through it run one at a time, whatever the number of slots or pool connections. (reasoning) The store calls made inside that lock therefore use one pool connection at a time. The pool can be used in parallel only by code that reaches a store without that lock. Which paths those are was not traced; the batch headers, the checkpoints, the critique lists and the asset accounting are the candidates, since they have their own stores. This is why the default pool of 8 is not obviously too small for 56 slots, and why raising it is useful only when those paths are busy. The answer is a measurement on your deployment, not a rule.
5. **The pool and Postgres.** (code) The pool opens at most `MELDFRAME_DB_POOL` connections when it needs them. (reasoning) The sum over all server processes and other clients must stay under Postgres's `max_connections`. A pool of 1 is accepted; a store test with one connection writes and restores a file (`apps/server/tests/pg_pool.rs`), which does not prove every path works with one.
6. **Memory.** (code) Each live stream has a queue of at most 256 frames and a hub keeps a window of 256 durable frames per file; a client that falls behind is resynced and then dropped when it stalls for 30 s. (reasoning) The memory of a stream is therefore bounded, and its size depends on the frames; the resident size per connection measured below is about 150 KB. Size `MELDFRAME_LIVE_MAX_STREAMS` from the memory you give the process and a measured resident size under your own load.
7. **Silence.** (code) A submit socket is closed after `MELDFRAME_WS_IDLE_SECS` with no frame. A live socket is not: the client must send a JSON `ping` within 45 s or the timer drops its stream. The two limits are independent, so changing the first does not change how soon a quiet live client is dropped.

## What was measured

Measured on 28 Nov 2026 by `tools/ws-load` against a release build of `meldframe-server` at `86a7cbff` (thin LTO), in-memory store, plain HTTP on loopback, on a virtual machine with 4 cores (Xeon 2.30 GHz) and 16 GB of RAM, `ulimit -n` 20,000. The client and the server shared the cores, so the delays are an upper bound, and they include the client's own scheduling and no network or TLS. Every run used a fresh server process. CPU is the server process's own CPU seconds; memory is `VmRSS` from `/proc`. The commands are in `tools/ws-load/README.md`. Nothing was measured with Postgres, TLS, a proxy, a browser client or a client on another machine, and no run lasted more than a few minutes.

### Idle live connections (60 s after connecting, one heartbeat every 15 s)

| Connections | RSS at the end | Per connection | CPU of one core | Descriptors |
|---|---|---|---|---|
| 0 | 6.5 to 7.4 MB | | 0.02 % | 10 |
| 50 | 15.4 to 16.3 MB | 178 KB | 2 to 3 % | 60 |
| 100 | 22.6 to 23.5 MB | 161 KB | 3.4 to 5 % | 110 |
| 250 | 44.6 to 45.0 MB | 151 KB | 7.5 to 10 % | 260 |
| 500 | 80.1 to 80.8 MB | 147 KB | 14.5 to 16.5 % | 510 |

Every connection connected and stayed up, and each received its heartbeats. A least squares line over 13 runs gives about 8.6 MB plus 144 KB per connection, and 0.026 to 0.029 % of a core per idle connection. The number of files (1 to 100) made no visible difference, and RSS was flat in steady state (whether it falls after the connections close was not measured). Descriptors are the connections plus 10. The idle CPU is the biggest CPU term at the cap: 500 idle connections cost about 15 % of a core with nobody writing. It is most likely the 250 ms look for new frames that each live connection makes through a blocking call (`live_poll`, an estimate of about 68 microseconds per look, not instrumented). The 144 KB per connection is consistent with a 128 KiB read buffer per socket (a hypothesis, not verified).

### Writes and fan-out (60 s, one file, REST `apply_commands`, every run delivered exactly ops times subscribers frames: 0 lost, 0 duplicated, 0 resyncs)

| Subscribers | Ops a second | Delay p50 | p99 | Server CPU of one core | RSS growth |
|---|---|---|---|---|---|
| 0 | 60 | | | 2.0 % | +5.0 MB |
| 10 | 5 / 20 / 60 | 1.7 / 1.5 / 1.2 ms | 3.8 / 4.0 / 3.9 ms | 1.0 / 3.6 / 8.8 % | +1.6 / +3.0 / +6.3 MB |
| 50 | 5 / 20 / 60 | 2.2 / 2.0 / 1.7 ms | 201 / 52 / 19 ms | 2.5 / 9.2 / 25.8 % | +3.0 / +5.3 / +9.5 MB |
| 64 | 5 / 20 / 60 | 2.5 / 2.3 / 2.0 ms | 203 / 53 / 19 ms | 3.1 / 11.3 / 32.4 % | +2.9 / +5.4 / +10.5 MB |

A write costs about 0.34 ms of CPU and a delivered frame about 0.073 ms (the slope between 10 and 64 subscribers at 60 ops a second). With 50 or 64 subscribers on one file the tail is the problem, not the median: the p99 steps are about the time between ops (200, 50 and 17 ms), and with all 64 subscribers on one identity at 5 ops a second 17.5 % of the deliveries took over 100 ms (p99 404 ms, longest 1.2 s). The likely cause, from reading `live/ws.rs` and `live/config.rs` and not confirmed by instrumentation: an op wakes every connection of the file at once, each needs one of the 16 live-call slots (8 per principal), and a connection that finds none sends its frame at the next wake-up or at the 250 ms timer. RSS growth is mostly the in-memory store keeping every op (about 1.4 KB an op with no subscriber); Postgres would differ. Writes are also limited per address (30 a second, burst 60), per principal (60 a second, burst 120) and per workspace (6,000 ops a minute), so 60 ops a second needed three writer identities.

### A client that stops reading (10 other subscribers reading, 20 ops a second)

| Client | Dropped | What it saw afterwards |
|---|---|---|
| silent, 20 KB events | 25.4 s after it stopped reading | the frames already in its buffers, then the end of the stream with no close frame (a browser reports 1006; the frame is tried for the second 10 s and is sent only if the client reads again in that time, with code 1013) |
| pinging but not reading, 20 KB events | 25.4 s | the same |
| silent, 350 B events | 45.5 s (`dead_after_ms`) | the frames, then a close frame with no status code (1005) |
| pinging but not reading, 350 B events | not within 100 s | the buffers absorbed about 660 KB (about 5 minutes at this rate, an estimate) |

The 25.4 s fits about 5 s of writes filling the buffers, then 10 s of `ws_send_timeout` for the blocked frame, then 10 s for the close-frame attempt under the same timeout (read from the code, the two steps were not instrumented). The other ten subscribers were never affected (0 resyncs), and memory stayed bounded: the stalled stream cost at most about 5.7 MB (its 256-frame queue of 20 KB events is about 5.1 MB, an estimate).

### Many clients at one instant (400 clients, fresh server)

| Start | Refused with 503 of 400 | Time to finish | Connect p99 |
|---|---|---|---|
| all at once | 0 to 76 (many identities), up to 284 (one identity) | 1.04 to 1.08 s | about 1,040 ms |
| spread over 0 to 300 ms | 0 in 12 runs | 0.30 s | 8 to 59 ms |

The kernel's accept queue of the listener held 128 connections here, so a herd of 400 lost 25 to 46 SYNs and those clients connected one second later (the TCP retransmit): that is the 1,040 ms. The 503 is `unavailable` (since then `server_busy`): the handshake's blocking-call slots are 32 in all and 4 per principal, so one principal with 400 clients was refused up to 284 times. A start spread over 300 ms refused nothing and overflowed nothing, with many principals or one. Clients that were refused and retried a second later, or after a second plus a random 0 to 1 s, all got in on the second try. The reconnect of the client is spread since #570; the accept queue is the kernel's (`net.core.somaxconn` and the listen backlog), not this server's.

### The limits, observed

| Limit | Observed |
|---|---|
| 512 connections | 512 served with 522 descriptors. A client over the cap is not refused: the server stops accepting, the kernel completes the TCP handshake (while the accept queue has room) and the HTTP request gets no answer until a connection closes (3 waiting clients got `101` 2 ms after three connections closed). Beyond the accept queue new connects hang. |
| 32 per address | The 33rd and 34th connection from one address were accepted by the kernel and closed by the server with no HTTP answer (the client sees a reset). 32 stayed open. |
| 64 streams per file | The 65th and 66th subscriber of a file got 503 `unavailable`, retryable true, at the handshake. 64 stayed open. |
| 32 open files per workspace | Found by accident: the first connection to the 33rd distinct file of one workspace got the same 503. A room closes after 5 minutes idle. |
| 1,024 streams in all | Not tested: the connection cap binds first. |

These rows are what was observed at the measurement. Three things changed afterwards and were checked by tests at the real server, not measured again under load: a connection over a cap (the first two rows) is now answered at once with a short 503 or 429 and closed (known limit 4, closed); the 503 of the last three causes below it has a code of its own, `stream_limit`, `file_limit` or `server_busy` (known limit 3, closed); and the close frame of a client that stops reading carries code 1013 when the client reads again in time (known limit 5, narrowed). A herd that arrives while the server is at its connection cap is now refused with `Retry-After: 1` and not queued, so a client has to retry; the client's reconnect (1 s, doubling, spread) does.

The minimum `ulimit -n` for the in-memory server at 512 connections was 522 (it ran at 522, 523, 524 and 600). With `ulimit -n 400` it neither crashed nor logged: 390 connections were served and the rest waited, with no spinning. A Postgres pool, log files and the asset store were not measured: give the process 1,024 or more.

### A sizing rule of thumb (from the slopes above; linear, in-memory store, no TLS, one virtual core)

- **Memory:** about 9 MB plus 0.15 MB per live connection (512 connections: about 85 MB), plus what the store holds (in memory about 1.4 to 3 KB an op).
- **CPU:** about 0.03 % of a core per idle connection; about 0.34 ms per write and 0.07 ms per delivered frame. An estimate, extrapolated and not measured: the full cap as 8 files of 64 subscribers at 20 ops a second each is about 1 core.
- **Descriptors:** the connections plus 10; set `ulimit -n` to 1,024 or more.
- **Latency:** with 10 subscribers on a file 99 % of deliveries arrived within 4 ms; with 50 to 64 on a file the p99 was 200 ms at 5 ops a second. If tail latency under 50 ms matters, keep a file to about 10 simultaneous subscribers.
- **After a restart:** the first reconnect is spread over at least 300 ms by the client since #570; behind a proxy raise `net.core.somaxconn` (the accept queue) if many clients arrive together.

### Known limits that stay open

These were found by the measurement and are recorded in decision 50; none is a defect that loses data.

1. **Idle CPU per connection** (0.03 % of a core, the 250 ms look). A cost of the design; a wake on publish with a longer timer would lower it.
2. **Tail latency with 50 or more subscribers on one file**, probably the live-call slots (16 in all, 8 per principal). A client does not lose frames: they come at the next wake-up.
3. **The app layer cannot tell a refused handshake from a lost connection.** The 503 of a live handshake now says why (`stream_limit`, `file_limit`, `server_busy`, in the body, and `Retry-After` on the last), but the app layer sees only `Action::Disconnected`, so its reconnect backoff is the same for all of them. Telling them apart there needs a reason on that action, which is a protocol change that reaches the generated TypeScript; it was left out. REST and MCP keep `unavailable` for a full file cap or no free call place.
4. **A client that reads nothing at all is closed without a close frame** (a browser reports 1006), about 25 s after its buffers fill. The close frame is written into what the client's connection can still take, and a connection whose client reads nothing has no room for it; holding the socket open longer to wait for room would hold a place per stalled client, which is what the send timeout is there to prevent. A client that reads again within the second send timeout (10 s) gets the frame, with code 1013 and a reason. A fix would be to bound the bytes in flight per socket (a send buffer the server sizes), so a frame always has room: a change of the transport, not done.

## Suggested order when a limit is hit

1. Read the `limits` line of the log, to be sure of the values in force.
2. Raise the descriptor limit of the process above the new connection cap plus the pool size plus a margin (a hundred or so).
3. Change one variable at a time and watch the memory of the process, the count of connections and the wait for the pool before changing the next.

## Admin commands (ADR-0022, slice 12)

`meldframe-server admin <command>` runs one command against the database the server serves and exits; it never starts a
server. It reads `DATABASE_URL` (a command with no database is refused, never run against memory) and, for
`allow-subject`, `MELDFRAME_OIDC_ISSUER`. Exit code 0 is done, 2 a bad command line or setup, 1 a failure.

- `admin disable-person <person_id>`: the person cannot sign in again, every session of theirs ends in the database and
  every live grant of theirs is revoked. A second run changes nothing. **It runs in another process, so a server that
  is already running keeps the sessions it has indexed, and their open sockets, until the idle or absolute limit of the
  session or a restart** (the command prints that when it ends sessions); an agent's open socket is closed by an index
  in the memory of the server, which the command cannot reach either. To cut a person off at once, restart the server
  after the command.
- `admin list-refused [--limit N]` (1 to 500, 50 by default): the subjects refused sign-up, the latest first, one line
  each (the time in milliseconds, a tab, the subject cleaned for a terminal). The log keeps one row for each subject for
  each day.
- `admin allow-subject <subject>`: puts a subject of the provider named by `MELDFRAME_OIDC_ISSUER` on the allow-list, so
  that its next sign-in makes the person. Idempotent.

The janitor (`meldframe_http_oidc::Janitor`, from `SignInRoutes::janitor()`; every hour by default) removes ended and
expired sessions and expired login attempts and the auth events older than 90 days. The server does not spawn it yet:
wiring it is slice 13a.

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
