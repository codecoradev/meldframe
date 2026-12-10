# The Meldframe server and its Rune web editor in one image (docs/operations.md, "Running the image").
#
#   docker build -t meldframe-server .        or        scripts/image.sh build
#
# Three stages:
#   server-build  the server, built the way a release is built: `cargo build --release --locked -p meldframe-server
#                 --no-default-features --features release` (no `dev-tokens`, no `example`; scripts/ci/release-binary.sh
#                 checks that a build of that recipe holds neither).
#   web-build     the Rune web page (`frontends/rune/apps/web-rune/build.sh`), with the toolchain of its own workspace.
#                 The Svelte and React clients are frozen (decision 58) and are not in the image.
#   runtime       debian-slim with the binary and the page, as a user with no login, the page owned by root.
#
# Bumping what is pinned (each bump is its own change; the image has to be built again and run, see the checks in
# docs/operations.md):
#   RUST_IMAGE            must carry the toolchain of rust-toolchain.toml at the repository root (the build stops when it
#                         does not). `docker buildx imagetools inspect rust:<version>-bookworm` prints the digest.
#   RUNTIME_IMAGE         `docker buildx imagetools inspect debian:bookworm-slim` prints the digest; take the one of the
#                         index (the manifest list), not of one platform, so the same pin works on amd64 and arm64.
#   WASM_BINDGEN_VERSION  must be the `wasm-bindgen` of frontends/rune/Cargo.lock (build.sh stops when it is not).
# The toolchain of the Rune workspace is read from frontends/rune/rust-toolchain.toml, not pinned here.
#
# Both build stages use BuildKit cache mounts (the cargo registry, the cargo git checkouts, the target directory), so a
# rebuild after a small change is incremental; the cache is not in the image, and a build with no cache is the same build.

ARG RUST_IMAGE=rust:1.97.0-bookworm@sha256:8fa55b2f3ddf97471ab6a767bfa3f37e6bad0986ba823e75fea57e2a2a5c3073
ARG RUNTIME_IMAGE=debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e

# ---------------------------------------------------------------------------------------------------------------------
FROM ${RUST_IMAGE} AS server-build
# bash, stopping at the first failure, also inside a pipe.
SHELL ["/bin/bash", "-euo", "pipefail", "-c"]
WORKDIR /src
# The workspace of the main toolchain: the manifests, the crates and what they embed (the migrations), nothing else.
# `packages/` holds the manifests of the web clients' Rust shells only (.dockerignore keeps the TypeScript out).
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY .cargo .cargo
COPY migrations migrations
COPY xtask xtask
COPY xtask-licences xtask-licences
COPY packages packages
COPY apps apps
COPY crates crates
# Paths of the builder's machine stay out of the binary (panic messages carry them).
ENV RUSTFLAGS="--remap-path-prefix=/src=/build --remap-path-prefix=/usr/local/cargo=/cargo" \
    CARGO_PROFILE_RELEASE_STRIP=symbols
RUN --mount=type=cache,id=meldframe-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=meldframe-cargo-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=meldframe-server-target,target=/src/target \
    want=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml); \
    rustup toolchain list | grep -q "^$want-" \
      || { echo "Dockerfile: RUST_IMAGE does not hold the $want of rust-toolchain.toml (it has: $(rustup toolchain list | tr '\n' ' '))" >&2; exit 1; }; \
    export RUSTUP_TOOLCHAIN="$want"; \
    cargo build --release --locked -p meldframe-server --no-default-features --features release; \
    install -D target/release/meldframe-server /out/meldframe-server

# ---------------------------------------------------------------------------------------------------------------------
FROM ${RUST_IMAGE} AS web-build
SHELL ["/bin/bash", "-euo", "pipefail", "-c"]
ARG WASM_BINDGEN_VERSION=0.2.129
# The toolchain of the Rune workspace (not the main one), from the file that names it, with the wasm target. Before the
# sources are copied, so it is cached until that file changes.
COPY frontends/rune/rust-toolchain.toml /tmp/rune-toolchain.toml
RUN rune_toolchain=$(sed -n 's/^channel = "\(.*\)"/\1/p' /tmp/rune-toolchain.toml); \
    rustup toolchain install "$rune_toolchain" --profile minimal --target wasm32-unknown-unknown; \
    echo "$rune_toolchain" > /rune-toolchain
# The wasm-bindgen CLI at the version of the Rune lock, where build.sh looks for it first (~/.cargo-rune/bin), so the
# one of the main workspace (another version) would not be mistaken for it.
RUN --mount=type=cache,id=meldframe-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=meldframe-cargo-git,target=/usr/local/cargo/git \
    cargo install wasm-bindgen-cli --version "$WASM_BINDGEN_VERSION" --locked --root /root/.cargo-rune
WORKDIR /src
# The Rune workspace takes path dependencies into the main one (the core, the app layer, the protocol and the render
# crates), so the main workspace is copied beside it; GLOSSARY.md is embedded by the kit's glossary scan.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY .cargo .cargo
COPY migrations migrations
COPY xtask xtask
COPY xtask-licences xtask-licences
COPY packages packages
COPY apps apps
COPY crates crates
COPY GLOSSARY.md GLOSSARY.md
COPY frontends/rune frontends/rune
# `/` of a deployment is the sign-in gate and the editor, not the standalone scene file (build.sh rewrites the live check of
# the copy of boot.js, and stops when that line has changed); `?live=0` opens the scene.
ENV MELDFRAME_WEB_LIVE_DEFAULT=1
RUN --mount=type=cache,id=meldframe-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=meldframe-cargo-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=meldframe-web-target,target=/src/frontends/rune/target \
    RUSTUP_TOOLCHAIN=$(cat /rune-toolchain); \
    export RUSTUP_TOOLCHAIN; \
    cargo fetch --locked --target wasm32-unknown-unknown --manifest-path frontends/rune/Cargo.toml; \
    bash frontends/rune/apps/web-rune/build.sh --out /out/web; \
    chmod -R go-w,a+rX /out/web

# ---------------------------------------------------------------------------------------------------------------------
FROM ${RUNTIME_IMAGE} AS runtime
# ca-certificates: the server calls the sign-in provider over https and trusts the system's CA store (the TLS client builds
# its verifier at start, and with no store it does not start at all). The package files are root's and world-readable.
# No login, no home, fixed numbers (so a volume or a bind mount can be given to them: chown 10001:10001).
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 meldframe \
    && useradd --system --uid 10001 --gid 10001 --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin meldframe \
    && install -d -o meldframe -g meldframe -m 0750 /var/lib/meldframe/assets
COPY --from=server-build --chown=root:root --chmod=0755 /out/meldframe-server /usr/local/bin/meldframe-server
# The editor's files belong to root and are not writable by the server's user (docs/operations.md: the build directory).
COPY --from=web-build --chown=root:root /out/web /opt/meldframe/web
COPY --chown=root:root --chmod=0755 docker/healthcheck.sh /usr/local/bin/meldframe-healthcheck

# The defaults of the container: listen on every interface (the container's own network namespace; publish the port only
# to a reverse proxy, the server has no TLS), serve the editor from the image, keep the uploaded images in the volume.
# Nothing about who may sign in is set here: a release server does not start without MELDFRAME_PUBLIC_ORIGIN,
# MELDFRAME_OIDC_ISSUER, MELDFRAME_OIDC_CLIENT_ID and a client secret (docs/operations.md).
ENV MELDFRAME_LISTEN=0.0.0.0:8080 \
    MELDFRAME_WEB_DIR=/opt/meldframe/web \
    MELDFRAME_ASSETS_DIR=/var/lib/meldframe/assets

# The assets are the one place the server writes (with --read-only, mount a volume here). Postgres holds the files.
VOLUME ["/var/lib/meldframe/assets"]
EXPOSE 8080
USER 10001:10001
# bash and /dev/tcp: the image has no curl. The script asks GET /v1/health on the address the server listens on.
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s --retries=3 CMD ["/usr/local/bin/meldframe-healthcheck"]
# SIGTERM drains: sockets get a 1001 close and calls in flight finish, for at most MELDFRAME_SHUTDOWN_SECS (10 by default).
# Give the container a stop timeout longer than that (docker run --stop-timeout 20, compose stop_grace_period).
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/meldframe-server"]

# Build arguments with no defaults: scripts/image.sh fills them from the working tree; nothing here is invented. Last,
# so that a new revision changes the metadata and no layer above.
ARG IMAGE_SOURCE=
ARG IMAGE_REVISION=
ARG IMAGE_VERSION=
ARG IMAGE_CREATED=
ARG IMAGE_LICENSES=
LABEL org.opencontainers.image.title="meldframe-server" \
      org.opencontainers.image.description="The Meldframe server with the Rune web editor" \
      org.opencontainers.image.source="${IMAGE_SOURCE}" \
      org.opencontainers.image.revision="${IMAGE_REVISION}" \
      org.opencontainers.image.version="${IMAGE_VERSION}" \
      org.opencontainers.image.created="${IMAGE_CREATED}" \
      org.opencontainers.image.licenses="${IMAGE_LICENSES}"
