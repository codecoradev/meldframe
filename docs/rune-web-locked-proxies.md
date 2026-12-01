# The live page on a network that refuses the WebSocket (E8.4.2)

Box 1 of E8.4.2 asks for "an HTTP polling fallback documented for locked proxies". This page says what the Rune web build does today on such a network, what a fallback would have to be, and that it is not built. Read it with the status note of E8.4.2 in `docs/epics.md`.

## What a locked proxy is here

A network between the page and the server that lets plain HTTP through and refuses the WebSocket upgrade of `GET /v1/live/{file}` (or closes the socket at once). The page's own server (`apps/web-rune/scripts/proxy.mjs`, the development proxy) forwards the upgrade; a company proxy in front of a deployed server is the case this page is about, and no deployment of the Rune build is decided (`docs/rune-web-support.md`).

## What happens today

Measured once, Chromium 158 headless, the real development server in memory, the release build, every live socket of the page closed by Playwright at once, for 45 s: the status stayed Offline or Reconnecting, the page tried the socket 6 times (the app's own backoff), asked for the file once, and a box that another actor added meanwhile never appeared. Nothing polls by itself: the app layer asks for the file again only on a subscribe that follows a lost connection, and the reconnect that follows needs a socket. The page is then a stale view with no way to send an edit, because the app layer sends ops only while the connection is Live (`App::refresh` in `meldframe-app`). The script of that measurement is not in the repository; `scripts/live-e2e.mjs` pins the other direction (a server that stays down, then comes back).

## What a fallback would need

The routes exist: `GET /v1/files/{file}` returns the whole file with its number, and `POST /v1/files/{file}/tools/apply_commands` sends ops (the server has no route that returns only the ops after a number, and the batches route lists batch headers, not ops). A page could read the file every N seconds and post ops with no socket. What does not exist, and is a decision of the app layer more than of the browser half:

- a connection state for "connected by polling" in `meldframe-app` (today Live, Reconnecting, Offline and Halted; ops go out only in Live), and its words in the status line;
- a rule for replacing the page's file while ops are not confirmed yet (the replica's unconfirmed ops sit on top of what the server held; a reload of the file under them is what a reconnect does, from a number the replica knows, and that path assumes the socket's replay after it);
- a cost the owner accepts: a full file per poll (4 nodes in the scene, megabytes for a large file), against one frame per change on the socket;
- a test: Playwright can refuse every socket of a page and change the file from another actor, as the measurement above did.

## Decision

Not built in this slice. The box text stays unproven for this part. To build it, start with the connection state in the app layer and its tests, then a poll timer in `meldframe-net-web` that asks for the file while the socket is refused, then a check in `live-e2e.mjs`. Revisit when an owner names a network that blocks the WebSocket, or when the app layer gets a second transport.

## What is and is not covered

The browser half reads an answer as no answer, a lost connection that the app recovers from by sending its ops again, when it carries the development proxy's marker, and when it is a 502, 503 or 504 whose body is not a JSON error of the Meldframe server (a reverse proxy in front of a real server answers in HTML or in nothing; the server writes every error as `{"error": ...}`). A reverse proxy that answers its own error in JSON with an `error` field is still read as the server's word: the app layer retries such an op a few times and then drops the edit. That case, and a proxy that refuses the WebSocket, are what a deployment behind a gateway would meet first, and no deployment is decided.
