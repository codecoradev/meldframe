# The live page on a network that refuses the WebSocket (E8.4.2)

Box 1 of E8.4.2 asks for "an HTTP polling fallback documented for locked proxies". This page says what the Rune web build does on such a network, exactly when it starts to poll, what that costs, and what was and was not run. Read it with the status note of E8.4.2 in `docs/epics.md`.

## What a locked proxy is here

A network between the page and the server that lets plain HTTP through and refuses the WebSocket upgrade of `GET /v1/live/{file}` (or closes the socket at once, or holds the upgrade open and never answers). The page's own server (`apps/web-rune/scripts/proxy.mjs`, the development proxy) forwards the upgrade; a company proxy in front of a deployed server is the case this page is about, and no deployment of the Rune build is decided (`docs/rune-web-support.md`).

Before the fallback the page was then a stale view with no way to send an edit: measured once (Chromium 158 headless, the real development server, every live socket closed by Playwright for 45 s) it stayed Offline or Reconnecting, tried the socket 6 times and never showed a box that another actor added, because the app layer sends ops only while the connection is Live.

## What the fallback is

A read route and a transport, and no change to the app layer.

- **The route.** `GET /v1/files/{file}/changes?after=N` (`meldframe-http` `changes.rs`, `meldframe-protocol` `ChangesPage`) answers the ops after number `N` in order, as the live socket's `event` frames carry them, the head of the file (`seq`), whether more follow (`more`, a page is at most 256 ops, the size of a live replay page) and, for an `N` past the head, the marker the live socket sends such a client (`resync`, no op). It is a read of the log: nothing is opened and nothing is held between two calls, so a restart or a second server loses nothing and the cursor is the client's. `after` is required (never read as 0 when it is missing, which would send the whole log), exactly `after=<digits>` and no other query. The credential, the per-address and per-principal budgets, the slots for calls in flight and the workspace rule are those of the snapshot route (a file of another workspace looks like one that does not exist, a 404 in the server's own JSON). A file with no ops is a 404 as well, which the client reads as an empty file.
- **The transport.** `meldframe_net_core::link` is the connection of the browser half as a machine with no platform in it (`Link`: it takes the effects of the app layer, what a socket said, the answer of a request and the clock, and says what to do), and `meldframe-net-web` is its thin driver (`WebSocket`, `fetch`, one timer). When the link polls it carries out the app's `Subscribe` by asking for the changes after the number the app holds and tells the app what a socket would have told it: `Connected` at the first answer, an event frame for each op after the app's last, the resync marker as a resync frame, and a heartbeat for an answer with no op (the app's proof of life). A failed poll is a lost connection, so the app's own backoff decides when to try again, and its next `Subscribe` asks again from the number it holds. Ops go out as always (one `apply_commands` POST each, in order), and the confirming event comes in a poll, so the app's pending list empties as it does on the socket. The app layer sees one connection.
- **No token, nothing new for the proxy.** A poll is a GET with no header of its own, same-origin, so the dev proxy adds the token as it does for the file. The strict rules of `proxy.mjs` hold: one connection for each request (nothing assumes keep-alive), a request that the proxy answers with its marker or a gateway error that is not the server's JSON is no answer, and every request of the half has the 20 s abort.

## When it starts

After three attempts at the socket in a row that ended before the server answered the subscribe: the socket closed or failed first, the browser would not make it (its constructor threw), or the app gave the attempt up after its own 10 s (`ATTEMPT_MS`) and asked for a reconnect. The next `Subscribe` of the app is then carried out by polling. With the app's backoff (1 s, 2 s, 4 s, jittered) that is about 7 s when the upgrade is refused at once, and about 30 s plus the backoffs when it is black-holed (three attempts of 10 s each). A socket that was subscribed and then lost is not a failed attempt: the count starts again at each subscribe, so a good network with a dropped socket never polls. It is off when `?poll=off` is in the page's address (the socket only, what the page did before) and on from the first subscribe with `?poll=only` (a way to check it, with no socket attempt at all); any other value is the default.

## What it costs

- One request every 2 s while the file is quiet (30 a minute for a page, a small JSON each), against none on the socket. A page whose tab the browser has put to sleep polls as slowly as the browser runs its timers.
- A change reaches the page up to 2 s after it was made, against a frame at once; a page's own edit is confirmed within 250 ms after the server accepted it (the next poll comes soon after an op).
- A page that says `more` is asked again at once, so a long backlog is read at the server's pace, 256 ops a request; a page that says `more` and brings nothing new is not asked again at once (no spin).
- The server reads one page of its log for each request (at most 256 ops) and holds nothing. Against a snapshot route that reads the whole file, a poll's cost is in the size of the change, not of the file.
- A request spends one call of the client's address bucket (a burst of 60, then 30 a second: `docs/operations.md`) and one of the principal's (a burst of 120, then 60 a second). One page uses a thirtieth of the address bucket; sixty pages behind one proxy address that the server does not list in `MELDFRAME_TRUSTED_PROXIES` use all of it.

## Taking the socket back

Polling is a fallback and not a destination. A minute after polling came up (and then after 2, 4, 8 minutes, to a longest wait of 10), the link opens the socket on the side from the cursor it holds, while polling goes on. If the server answers the subscribe within 10 s the connection moves to that socket: the app is told nothing (it is one connection), nothing is resent, and polling ends. If it does not, the socket is closed and the next try is twice as far away. What the probe says before it is subscribed is not read, so the app never sees one op from two sources. A page started with `?poll=only` never probes.

## What was run

- `cargo test -p meldframe-net-core` (the link, natively, with a fake clock and a fake transport: 44 tests in `link_socket.rs`, `link_poll.rs` and `link_probe.rs`): connect, loss, the backoff, resume after the last number, the count of failed attempts, the switch to polling and the cursor of each poll (never 0 for a file the app holds), `more`, the heartbeat, a failed poll, a refused token, a missing route, a marker, the soon-after-an-op poll, a halted app, the probe and its doubling, adoption of the probe's socket with no word to the app, and a link that may not poll.
- `cargo test -p meldframe-server --test changes` (9, the real server and the route: authentication, another workspace, the query refusals, the page, paging over 300 ops, the marker for a cursor past the head including `u64::MAX`, parity with the live replay at several cursors, `no-store` on every answer, and a POST).
- `apps/web-rune/scripts/poll-e2e.mjs` (Chromium, the real server and the dev proxy, every socket the page makes closed at once): the page is Connected after three attempts, polls from the number of its load, shows another client's change and its own confirmed edit, polls a quiet file about every two seconds, sends no token, takes the socket back after the minute and stops polling, and the two query words. See `docs/epics.md` for the run.

## What was not run, or not proven

- A real locked network, a real corporate proxy, a real WebSocket upgrade that is black-holed (the e2e closes the socket from the page's side with Playwright; the black-hole case is the app's 10 s attempt limit, tested in the link with a fake clock, not in a browser), WebKit, Firefox, a real GPU.
- Many pages behind one proxy address: the budget numbers above are read from the code, not measured under load.
- A tab put to sleep, and a page whose clock is stepped: the link's timers run on the monotonic clock, as the socket's did, and the polling timers were not tried under a stepped clock in a browser.
- The route has no Postgres run of its own (it reads the store trait the live replay reads, which the contract tests cover for both stores) and no timing.
- A proxy that buffers a poll's answer, or serves a cached one: the request is a GET with no cache header of its own and the route's answers are `no-store` (tested), but a shared cache that ignores that would show an old head, and the page does not check for it.
