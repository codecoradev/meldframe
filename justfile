# Daily commands. Install just: https://github.com/casey/just
# Cargo recipes honour an optional CARGO_TARGET_DIR from the environment (one per worktree when
# several build at once; see CONTRIBUTING.md). Unset, the target stays in target/.

default:
    @just --list

# Start Postgres (docker compose, or a local cluster without Docker) and seed it
dev-db:
    scripts/pg-start.sh
    scripts/dev-seed.sh

# One command for development: Postgres, seed, then the server on http://127.0.0.1:8080 (Ctrl-C stops
# the server; Postgres keeps running). The dev token is printed once on first run, saved in .dev-token.
dev:
    bash scripts/dev.sh

# Start the server against an already running dev database (reads .env; no seed, no token handling). Needs
# MELDFRAME_DEV_TOKENS; set MELDFRAME_REVIEWERS (actors, comma separated) to make those tokens people, who may review a batch.
dev-server:
    @set -a; [ -f .env ] && . ./.env; set +a; cargo run -p meldframe-server --features dev

# The LEGACY web client (Svelte, frozen; the front end is Rune, use `just web-rune-live`) against the dev server of `just dev`, through the guarded dev proxy: the token
# is read from the git-ignored .dev-token and added by the proxy, never sent to the browser.
web:
    @[ -f apps/web/.wasm/meldframe_wasm_bg.wasm ] || bash tools/build-wasm.sh
    @cd apps/web && { [ -f node_modules/.package-lock.json ] && [ ! package-lock.json -nt node_modules/.package-lock.json ]; } || npm ci
    @cd apps/web && if [ -s ../../.dev-token ]; then MELDFRAME_WEB_TOKEN="$(cat ../../.dev-token)" npm run dev; else echo "web: no .dev-token yet; run 'just dev' first to talk to the server (starting the client without a token)"; npm run dev; fi

dev-web: web

# The LEGACY web client (frozen) in its sign-in mode (ADR-0022, slice 19b) on Vite's dev server: no token, the browser's own cookies go to a server that must be started with
# MELDFRAME_PUBLIC_ORIGIN set to this page's origin (http://127.0.0.1:5173 by default). `meldframe-server` serves the sign-in routes since slice 13a; for the whole
# stack in one command (the fake provider, the real server and the built Rune page on one origin) use `just dev-signin`
web-signin:
    @[ -f apps/web/.wasm/meldframe_wasm_bg.wasm ] || bash tools/build-wasm.sh
    @cd apps/web && { [ -f node_modules/.package-lock.json ] && [ ! package-lock.json -nt node_modules/.package-lock.json ]; } || npm ci
    @cd apps/web && env -u MELDFRAME_WEB_TOKEN MELDFRAME_WEB_SIGNIN=1 npm run dev -- --host 127.0.0.1 --strictPort

# The real stack for trying the sign-in by hand (ADR-0022, M2 closing proof): the fake identity provider as a process, `meldframe-server` as `main.rs` starts it
# (sign-in configured, in memory) serving the built Rune web page (frontends/rune/apps/web-rune/.web) from its own origin; builds what is missing, prints the address
# to open (http://127.0.0.1:8085/?live=1, see MELDFRAME_DEV_SIGNIN_PORT) and stops both with Ctrl-C; see docs/operations.md, Trying the sign-in by hand
dev-signin:
    bash scripts/dev-signin.sh

# Browser check of the LEGACY page's sign-in (frozen client, apps/web) against the real server binary and the fake provider: sign in, an edit through the real controls, the
# provider's back-channel logout and Sign out closing the live and submit sockets with 4401 `session_ended`; needs the WASM bridge and Playwright on NODE_PATH, see AGENTS.md
web-signin-e2e:
    @[ -f apps/web/.wasm/meldframe_wasm_bg.wasm ] || bash tools/build-wasm.sh
    @cd apps/web && { { [ -f node_modules/.package-lock.json ] && [ ! package-lock.json -nt node_modules/.package-lock.json ]; } || npm ci; } && npm run build
    cargo build -p meldframe-server -p meldframe-fake-idp
    node packages/web-access/scripts/signin-e2e.mjs

# Browser check of the sign-in gate and the access screens against the example server (`apps/server/examples/access_seam.rs`, the fake provider) and the dev server in its sign-in mode; needs the WASM bridge (`just wasm-build`) and Playwright on NODE_PATH, see AGENTS.md
web-access-e2e:
    @[ -f apps/web/.wasm/meldframe_wasm_bg.wasm ] || bash tools/build-wasm.sh
    cargo build -p meldframe-server --example access_seam
    node packages/web-access/scripts/access-e2e.mjs

# Smoke test of the server binary on Postgres (skips without DATABASE_URL; run 'just dev-db' first)
dev-smoke:
    bash tools/dev-smoke.sh

# Run the test suite (Rust and web parts)
test:
    @if [ -f Cargo.toml ]; then cargo test --workspace --features meldframe-server/dev; else echo "test (rust): the workspace arrives in E1.x"; fi
    @if [ -f apps/web/package.json ]; then cd apps/web && ({ [ -f node_modules/.package-lock.json ] && [ ! package-lock.json -nt node_modules/.package-lock.json ]; } || npm ci) && npm test; else echo "test (web): no web client"; fi

# The core crates' tests under WASM on Node (needs wasm-bindgen-test-runner; see AGENTS.md)
wasm-test:
    cargo test --target wasm32-unknown-unknown --tests -p meldframe-order -p meldframe-css -p meldframe-text -p meldframe-core -p meldframe-layout -p meldframe-render -p export -p meldframe-history -p meldframe-variables-tests -p meldframe-variables-rename-tests -p meldframe-app -p variables-import -p activity-store -p html-import -p meldframe-headless -p meldframe-identity -p meldframe-auth -p meldframe-oidc -p meldframe-app-access

# Build the wasm bridge for the web client into apps/web/.wasm (git-ignored); needs wasm-bindgen-cli, see AGENTS.md
wasm-build:
    bash tools/build-wasm.sh

# Build the Rune web app (E8.4.1) into frontends/rune/apps/web-rune/.web (git-ignored); needs the wasm-bindgen CLI of the Rune lock, see AGENTS.md
web-rune-build:
    bash frontends/rune/apps/web-rune/build.sh

# Serve the Rune web app on its own port (127.0.0.1:8090, `--port` is the script's); apps/web and `just web` are not touched
web-rune:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/serve.mjs

# Serve the Rune web app with `/v1` of the dev server on its port (127.0.0.1:8091, the token of .dev-token is added to what is forwarded; needs `just dev` on 8080). `?live=1` on the page connects
web-rune-live:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/proxy.mjs

# Unit tests of the dev proxy of the Rune web app (E8.4.2): a fake server behind it, no browser, no build
web-rune-proxy-test:
    node --test frontends/rune/apps/web-rune/scripts/proxy.test.mjs frontends/rune/apps/web-rune/scripts/proxy-strict.test.mjs

# Open the Rune web app with `?live=1` in Chromium against a development server of this revision started in memory, and assert the load, Connected, an op of the page in the server's log and a second page that sees it (needs Playwright on NODE_PATH, a build and `cargo build -p meldframe-server`, see AGENTS.md)
web-rune-live-smoke:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/smoke-live.mjs

# The editor root of the Rune web app against the real server (E8.4.2, E8.4.5): the Layers panel, an edit through the controls, a second page, the reconnect banner, the empty state and the error page; about a minute (same needs as web-rune-live-smoke)
web-rune-live-editor:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/smoke-live-editor.mjs

# The file list page of the Rune web app against the real server (ADR-0029, slice 2): the list, Create file, Rename, Refresh, Open, Delete with its question, and a file deleted while another page has it open; about a minute and a half (same needs as web-rune-live-editor)
web-rune-files-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/files-e2e.mjs

# The reconnect proof of the Rune web app (E8.4.2): the cursor of the socket, a server that stays down, an op in flight when it dies, no token in the page; takes about two minutes (same needs as web-rune-live-smoke)
web-rune-live-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/live-e2e.mjs

# The polling fallback of the Rune web app (E8.4.2): every socket refused, the page polls the changes route and takes the socket back; takes about two and a half minutes (same needs as web-rune-live-e2e)
web-rune-poll-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/poll-e2e.mjs

# The Rune web page against the real sign-in stack (`scripts/dev-signin.sh`: the real server and the fake provider): the gate, Sign in, an edit, the bar and the two access screens with an agent's grant and approval, the provider's logout and Sign out closing the sockets, and the server's page policy; needs the build of the page, `cargo build -p meldframe-server -p meldframe-fake-idp`, and Playwright on NODE_PATH, see AGENTS.md
web-rune-signin-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server -p meldframe-fake-idp
    node frontends/rune/apps/web-rune/scripts/signin-e2e.mjs

# Paste and drop of files on the live Rune page against the real server (E8.4.2): the upload, the fill, the limit of 10 MiB and what the page claims (same needs as web-rune-live-smoke)
web-rune-intake-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    cargo build -p meldframe-server --features dev
    node frontends/rune/apps/web-rune/scripts/intake-e2e.mjs

# The browser I/O of the Rune web app in Chromium (E8.4.2): a Blob download, the clipboard from a click, what is refused (needs Playwright on NODE_PATH and a build, no server)
web-rune-io-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/io-e2e.mjs

# Export through the browser's own save and copy, in the editor of the Rune page (E8.3.7, E8.3.8): Chromium, no server
web-rune-export-e2e:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/export-e2e.mjs

# Count the lines of JavaScript glue of the browser I/O crate: under 40 (E8.4.2); `node --test scripts/glue-lines.test.mjs` holds the limit
web-rune-glue-lines:
    node frontends/rune/apps/web-rune/scripts/glue-lines.mjs

# Open the built Rune web app in Chromium and assert its element tree (needs Playwright on NODE_PATH, see AGENTS.md)
web-rune-smoke:
    node frontends/rune/apps/web-rune/scripts/smoke.mjs

# Open the built Rune web app in Chromium and assert its accessibility tree by name and the keyboard path (E8.4.5; needs Playwright on NODE_PATH, see AGENTS.md)
web-rune-a11y:
    node frontends/rune/apps/web-rune/scripts/a11y.mjs

# The same for the editor root the page opens by default: the tree, the Tab walk and the focus ring, the keys, the empty state, the reconnect banner and the error page (E8.4.5; needs Playwright on NODE_PATH and a build, about 80 seconds)
web-rune-a11y-editor:
    @[ -f frontends/rune/apps/web-rune/.web/app_bg.wasm ] || bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/a11y-editor.mjs

# Sensitivity of the editor accessibility script (E8.4.5): it must fail when an expectation is changed on purpose; about 2.5 minutes
web-rune-a11y-editor-sensitivity:
    node frontends/rune/apps/web-rune/scripts/a11y-editor-sensitivity.mjs

# Unit tests of the browser support check of the Rune web app (E8.4.3): the pure function in web/support.js, no browser, no build
web-rune-support-test:
    node --test frontends/rune/apps/web-rune/scripts/support.test.mjs

# The pages of the Rune web build carry nothing the editor server's Content-Security-Policy refuses (inline script, handler, style): no browser, no build
web-rune-csp-test:
    node --test frontends/rune/apps/web-rune/scripts/page-csp.test.mjs

# Serve the built Rune web app with the editor server's real policy (the `serve` example of meldframe-http-web) and open it in Chromium: no violation (needs Playwright on NODE_PATH and a build)
web-rune-csp:
    cargo build -p meldframe-http-web --example serve
    node frontends/rune/apps/web-rune/scripts/csp-page.mjs

# Open the built Rune web app in Chromium under phone, tablet and Firefox user agent emulations and assert which page each gets and that a refused browser never asks for the wasm (needs Playwright on NODE_PATH and a build, see AGENTS.md)
web-rune-support:
    node frontends/rune/apps/web-rune/scripts/support.mjs

# Build the Rune web app and judge its wasm size (E8.4.4): gzip level 9 against 5,500,000 bytes and the baseline of size-budget.json; pass `--base-ref origin/develop` to judge growth against the base branch
web-rune-size *args:
    bash frontends/rune/apps/web-rune/build.sh
    node frontends/rune/apps/web-rune/scripts/size-budget.mjs {{args}}

# Load times of the Rune web app next to the legacy client, cold and warm, unthrottled and on 4G (E8.4.4); needs the Rune build, apps/web/dist and the server binary, see the header of the script
web-rune-load-times *args:
    node frontends/rune/apps/web-rune/scripts/load-times.mjs {{args}}

# The first wheel after idle, frames at rest, and pan and zoom frame times of the Rune web build (E8.4.4): `just web-rune-frames wheel|rest|frames [options]`, see the header of the script
web-rune-frames *args:
    node frontends/rune/apps/web-rune/scripts/wheel-and-frames.mjs {{args}}

# Unit tests of the scripts of the Rune web app that have them (E8.4.4; node:test, fake sizes, no browser)
web-rune-scripts-test:
    node --test frontends/rune/apps/web-rune/scripts/*.test.mjs

# Build the container image of the server and the Rune web editor (Dockerfile; docs/operations.md, "Running the image"): tag meldframe-server:<commit>, or
# $MELDFRAME_REGISTRY/meldframe-server:<commit> when MELDFRAME_REGISTRY is set. Needs docker. Extra `docker build` arguments go after `--` on `sh scripts/image.sh build`
image-build *args:
    sh scripts/image.sh build {{args}}

# Run the image and check it (the user, the refusal of a start with no way to sign in, the health check, the page and its headers, a read-only root, a clean stop)
image-verify:
    sh scripts/image.sh verify

# Push the tags that `just image-build` made to $MELDFRAME_REGISTRY (host[:port][/namespace]). Refuses a dirty tree and an unset registry; `docker login` is yours. CI never pushes.
image-push *args:
    sh scripts/image.sh push {{args}}

# Build the wasm bridge for Node and drive it (the JSON boundary of the web client)
wasm-smoke:
    bash tools/check-wasm.sh

# Run locally before opening a pull request: the fast checks that pull request CI runs (including
# the protocol drift check and the web client's `npm run check`), plus build-matrix, portable-check,
# size-check, mm-check, toolkit-swap, ui-literals, the wasm smoke test and the seed guards.
# Left to CI and the nightly: `just wasm-test` (nightly), `cargo xtask licences --check` (pull
# request CI and nightly) and `bash tools/check-migrations.sh` (the CI migrations job, needs
# Postgres); run them by hand when you touch what they cover
check:
    sh scripts/ci/selftest.sh
    sh scripts/ci/principal-mint.sh
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --features meldframe-server/dev -- -D warnings
    cargo test --workspace --features meldframe-server/dev
    for c in deps-check mm-check toolkit-swap build-matrix portable-check size-check ui-literals; do cargo xtask $c || exit 1; done
    bash tools/check-protocol.sh
    bash tools/check-wasm.sh
    cd apps/web && npm ci && npm run check
    bash scripts/dev-seed-test.sh
    bash scripts/pg-start-test.sh
    bash scripts/mutation-check-portable-test.sh
    bash scripts/connect-claude-test.sh
    bash scripts/dev-env-test.sh
    @for f in scripts/pg-start.sh scripts/pg-start-test.sh scripts/portable-shell-test.sh scripts/mutation-check-portable-test.sh tools/mutation-check-sync.sh tools/mutation-check-auth.sh scripts/dev-seed.sh scripts/dev.sh scripts/dev-env.sh scripts/dev-env-test.sh tools/dev-smoke.sh tools/connect-claude.sh scripts/connect-claude-test.sh scripts/image.sh; do bash -n "$f" || exit 1; done && echo "check (scripts): syntax ok"
    @echo "left to CI and the nightly: 'just wasm-test', 'cargo xtask licences --check', 'bash tools/check-migrations.sh' (after 'just dev-db')"
