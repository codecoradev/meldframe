# The self-test of the container image's files (sourced by selftest.sh, which has `here` and `fail`; no daemon needed):
# which files make the `image` job run (changed-paths.sh), what scripts/image.sh refuses and builds (against a fake
# `docker` on the PATH, in a repository made for the test), and that the Dockerfile, .dockerignore and the compose file keep
# the promises that nothing else checks without a build (the release recipe, no development token, no frozen client,
# pinned images, a user with no login, no usable default secret).

# imgpaths <label> <want: true|false> <files, one per line> [base-branch]   (the `image` line of changed-paths.sh)
imgpaths() {
  got=$(printf '%s\n' "$3" | sh "$here/changed-paths.sh" ${4:-} | sed -n 3p)
  if [ "$got" = "image=$2" ]; then echo "pass  image paths: $1"; else echo "FAIL  image paths: $1 (wanted image=$2, got $got)"; fail=1; fi
}
imgpaths "the Dockerfile" true "Dockerfile"
imgpaths "its ignore file" true ".dockerignore"
imgpaths "the health check" true "docker/healthcheck.sh"
imgpaths "the script" true "scripts/image.sh"
imgpaths "the main toolchain" true "rust-toolchain.toml"
imgpaths "the Rune toolchain" true "frontends/rune/rust-toolchain.toml"
imgpaths "the main lock" true "Cargo.lock"
imgpaths "the Rune lock" true "frontends/rune/Cargo.lock"
imgpaths "the cargo config" true ".cargo/config.toml"
imgpaths "the server's manifest" true "apps/server/Cargo.toml"
imgpaths "the Rune web build script" true "frontends/rune/apps/web-rune/build.sh"
imgpaths "the Rune web page" true "frontends/rune/apps/web-rune/web/boot.js"
imgpaths "the CI file" true ".github/workflows/ci.yml"
imgpaths "a Rust file of a core crate (it is compiled into the server)" true "crates/core/meldframe-render/src/lib.rs"
imgpaths "a file of the server" true "apps/server/src/main.rs"
imgpaths "a Rune view crate (it is compiled into the page)" true "frontends/rune/crates/ui/meldframe-ui-rune/src/lib.rs"
imgpaths "a Rune test scene" true "frontends/rune/tools/snap/scenes/fixture.json"
imgpaths "the glossary the Rune kit embeds" true "GLOSSARY.md"
imgpaths "a migration" true "migrations/0001_init.sql"
imgpaths "xtask" true "xtask/src/main.rs"
imgpaths "the Rust stub of the frozen web client" true "apps/web/rust/main.rs"
imgpaths "the manifest of a web package" true "packages/web-document/Cargo.toml"
imgpaths "the Gitea copy of the CI file" true ".gitea/workflows/ci.yml"
imgpaths "the Svelte sources of the frozen client (not in the build context)" false "apps/web/src/Editor.svelte"
imgpaths "the TypeScript of a web package (not in the build context)" false "packages/web-document/src/layout.ts"
imgpaths "a note" false "docs/operations.md"
imgpaths "the compose file (it is not built)" false "docker-compose.deploy.yml"
imgpaths "a name that only looks like the Dockerfile" false "Dockerfile.bak"
imgpaths "the web client's manifest" false "apps/web/package.json"
# Every source the Dockerfile copies from the context makes the job run: a case for each COPY line, taken from the file itself,
# so an input added to the Dockerfile and not to changed-paths.sh fails here (the path is a file under it, or the file).
if [ -f "$here/../../Dockerfile" ]; then
  for src in $(grep -E '^COPY ' "$here/../../Dockerfile" | grep -v -- '--from' | sed 's/^COPY[[:space:]]*\(--[a-z]*=[^ ]*[[:space:]]*\)*//' | awk '{ for (i = 1; i < NF; i++) print $i }'); do
    case "$src" in
      */*.* | *.toml | *.lock | *.md | *.sh) probe=$src ;;
      *) probe=$src/some/file.rs ;;
    esac
    # `apps` and `packages` are let through in part by .dockerignore: the probe is a path that the allow-list lets through.
    case "$src" in
      apps) probe=apps/server/src/main.rs ;;
      packages) probe=packages/web-document/rust/main.rs ;;
    esac
    imgpaths "the Dockerfile copies $src" true "$probe"
  done
fi
imgpaths "an unreadable diff builds" true ""
imgpaths "a release builds, whatever the files" true "crates/core/meldframe-render/src/lib.rs" main

# The script, in a repository of its own with a fake docker (and a fake curl, for `verify`).
img=$(mktemp -d)
imglog=$(mktemp)
mkdir -p "$img/scripts" "$img/bin"
cp "$here/../image.sh" "$img/scripts/image.sh"
# The fake docker logs each call twice, as one line and with each argument in brackets (so an argument with a space is seen
# as one), and answers what the script asks of a healthy image, unless a FAKE_* variable says otherwise.
cat > "$img/bin/docker" <<'FAKE'
#!/bin/sh
echo "docker $*" >> "$FAKE_DOCKER_LOG"
{ printf 'argv'; for a in "$@"; do printf ' [%s]' "$a"; done; printf '\n'; } >> "$FAKE_DOCKER_LOG"
all=" $* "
case "$1" in
  image)
    [ "${FAKE_DOCKER_INSPECT:-0}" = 0 ] || exit "$FAKE_DOCKER_INSPECT"
    case "$all" in
      *Labels*) echo "${FAKE_REVISION-}" ;;
      *Config.User*) echo "${FAKE_USER:-10001:10001}" ;;
      *Healthcheck*) echo 1 ;;
      *ExposedPorts*) echo '{"8080/tcp":{}}' ;;
    esac
    exit 0 ;;
  run)
    case "$all" in
      *MELDFRAME_DEV_TOKENS*)
        [ "${FAKE_DEV_RUN_OK:-0}" = 0 ] || exit 0
        echo "${FAKE_DEV_TEXT:-meldframe-server: MELDFRAME_DEV_TOKENS is set, but this build has no development tokens (the dev-tokens cargo feature is off): unset it}"; exit 1 ;;
      *--entrypoint*) [ "${FAKE_NO_CA:-0}" = 0 ] || exit 1; exit 0 ;;
      *--detach*) echo fakeid; exit 0 ;;
      *) echo "meldframe-server: no way to sign in: set MELDFRAME_PUBLIC_ORIGIN"; exit 1 ;;
    esac ;;
  port) echo 127.0.0.1:34567; exit 0 ;;
  inspect)
    case "$all" in
      *ReadonlyRootfs*) echo "${FAKE_RO:-true}" ;;
      *State.ExitCode*) echo "${FAKE_EXIT:-0}" ;;
      *) echo true ;;
    esac
    exit 0 ;;
  exec)
    case "$all" in
      *" --user 0 "*) [ "${FAKE_ROOT_WRITABLE:-0}" = 1 ] && exit 0; exit 1 ;;
      *" id -u "*) echo 10001 ;;
      *" ls -ld "*) echo "drwxr-xr-x 3 root root 4096 Jan 1 00:00 /opt/meldframe/web" ;;
      *" find "*) exit 1 ;;
    esac
    exit 0 ;;
  logs)
    echo "listening on 0.0.0.0:8080"
    [ "${FAKE_LOG_EMPTY:-0}" = 1 ] || echo "module capture"
    [ "${FAKE_LOG_EXAMPLE:-0}" = 0 ] || { echo "module example"; echo "tool example_edit (change)"; }
    [ "${FAKE_LOG_SECRET:-0}" = 0 ] || echo "secret ${MELDFRAME_OIDC_CLIENT_SECRET-}"
    echo "stopped: every connection ended"
    exit 0 ;;
  stop) [ -z "${FAKE_STOP_SLEEP:-}" ] || sleep "$FAKE_STOP_SLEEP"; exit 0 ;;
esac
exit 0
FAKE
cat > "$img/bin/curl" <<'FAKE'
#!/bin/sh
# Only what image.sh asks: -s, -D file, -o file, -w '%{http_code}', and the address last.
hdr=""; body=""; code=0
while [ $# -gt 1 ]; do
  case "$1" in -D) hdr=$2; shift ;; -o) body=$2; shift ;; -w) code=1; shift ;; esac
  shift
done
path=${1#http://127.0.0.1:34567}
status=200; [ "$path" != /v1/session ] || status=401
if [ -n "$hdr" ]; then
  { echo "HTTP/1.1 $status OK"
    case "$path" in
      /app_bg.wasm) echo "content-type: application/wasm" ;;
      *) echo "content-security-policy: default-src 'self'; script-src 'self'"; echo "x-content-type-options: nosniff"; echo "referrer-policy: no-referrer" ;;
    esac; } > "$hdr"
fi
if [ -n "$body" ] && [ "$body" != /dev/null ]; then echo '<script src="boot.js"></script>' > "$body"; fi
[ "$code" = 0 ] || printf '%s' "$status"
exit 0
FAKE
chmod +x "$img/bin/docker" "$img/bin/curl"
: > "$img/Dockerfile"
imggit() { git -C "$img" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -c tag.gpgsign=false "$@"; }
imggit init -q 2>/dev/null
imggit add Dockerfile scripts/image.sh bin/docker bin/curl 2>/dev/null
imggit commit -q -m init 2>/dev/null
sha=$(imggit rev-parse HEAD)
short=$(imggit rev-parse --short=12 HEAD)

# imgsh <label> <want exit> <pattern that the output holds, or -> <pattern that it must not hold, or -> then the arguments;
# the environment is the one in $imgenv (words KEY=VALUE).
imgsh() {
  label=$1; want=$2; has=$3; hasnt=$4; shift 4
  : > "$imglog"
  # shellcheck disable=SC2086
  out=$(cd "$img" && env -u MELDFRAME_REGISTRY -u MELDFRAME_IMAGE_TAG -u MELDFRAME_IMAGE_NAME -u MELDFRAME_IMAGE_SOURCE \
    PATH="$img/bin:$PATH" FAKE_DOCKER_LOG="$imglog" $imgenv sh scripts/image.sh "$@" 2>&1)
  rc=$?
  ok=1
  [ "$rc" = "$want" ] || ok=0
  if [ "$has" != - ] && ! printf '%s\n%s\n' "$out" "$(cat "$imglog")" | grep -qF -- "$has"; then ok=0; fi
  if [ "$hasnt" != - ] && printf '%s\n%s\n' "$out" "$(cat "$imglog")" | grep -qF -- "$hasnt"; then ok=0; fi
  if [ "$ok" = 1 ]; then echo "pass  image.sh: $label"; else echo "FAIL  image.sh: $label (exit $rc, wanted $want; has '$has', must not have '$hasnt')"; printf '%s\n' "$out" | sed 's/^/      /'; fail=1; fi
}
imgenv=""
imgsh "no command" 2 "say build, push or verify" -
imgsh "two commands" 2 "one command at a time" - build push
imgsh "an unknown option" 2 "unknown option" - --force build
imgsh "build, dry run: the command, the labels, no docker call" 0 "--build-arg IMAGE_REVISION=$sha" - --dry-run build
[ ! -s "$imglog" ] && echo "pass  image.sh: a dry run calls no docker" || { echo "FAIL  image.sh: a dry run called docker"; fail=1; }
if grep -q '^DOCKER_BUILDKIT=1$' "$here/../image.sh" && grep -q '^export DOCKER_BUILDKIT$' "$here/../image.sh"; then echo "pass  image.sh: sets and exports DOCKER_BUILDKIT=1 (the Dockerfile has cache mounts)"; else echo "FAIL  image.sh: does not export DOCKER_BUILDKIT=1"; fail=1; fi
imgsh "build: tagged with the short commit" 0 "--tag meldframe-server:$short" ":latest" build
imgsh "build: latest only when asked" 0 "--tag meldframe-server:latest" - build --latest
imgsh "build: no origin, so an empty source label" 0 "IMAGE_SOURCE=" - build
imgsh "build: the licences label stays empty" 0 "IMAGE_LICENSES= " - build
imgenv="MELDFRAME_IMAGE_LICENSES=Apache-2.0 MELDFRAME_IMAGE_NAME=ns/meldframe"
imgsh "build: the licences label and the name come from the environment" 0 "IMAGE_LICENSES=Apache-2.0" - build
imgsh "build: a name under a namespace" 0 "--tag ns/meldframe:$short" - build
imgenv="MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "build: the registry prefixes the tag" 0 "--tag zot.example.internal:5000/team/meldframe-server:$short" - build
imgsh "build: extra arguments go to docker build" 0 "--network=host" - build -- --network=host --build-arg RUST_IMAGE=mirror/rust:1
imgsh "build: an extra argument with a space stays one argument" 0 "[X=a b  c]" - build -- --build-arg "X=a b  c"
imgsh "build: an extra argument with a glob character is not expanded" 0 "[--label=a*b]" - build -- "--label=a*b"
imgsh "build: the context is the last argument" 0 "[.]" - build
imgenv="MELDFRAME_IMAGE_TAG=bad..tag/x"
imgsh "an invalid tag" 2 "not a valid tag" - build
rev="FAKE_REVISION=$sha"
imgenv="$rev MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: pushes the tag of the commit and nothing else" 0 "docker push zot.example.internal:5000/team/meldframe-server:$short" ":latest" push
imgsh "push --latest: pushes latest too" 0 "docker push zot.example.internal:5000/team/meldframe-server:latest" - push --latest
imgsh "push: no docker login, ever" 0 - "docker login" push
imgenv="FAKE_DOCKER_INSPECT=1 $rev MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: an image that was not built here" 2 "run scripts/image.sh build first" "docker push" push
imgenv="FAKE_REVISION=0000000000000000000000000000000000000000 MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: an image built from another commit is refused" 2 "not from HEAD" "docker push" push
imgenv="FAKE_REVISION= MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: an image with no revision label is refused" 2 "no revision label" "docker push" push
imgenv=""
imgsh "push: no registry" 2 "set MELDFRAME_REGISTRY" "docker push" push
imgsh "push: no registry is refused in a dry run too" 2 "set MELDFRAME_REGISTRY" - push --dry-run
imgenv="MELDFRAME_REGISTRY=user:hunter2secret@zot.example.internal"
imgsh "push: a registry with a password is refused, and not repeated" 2 "no name and password" "hunter2secret" push
imgenv="MELDFRAME_REGISTRY=https://zot.example.internal"
imgsh "push: a registry with a scheme" 2 "no scheme" "docker push" push
imgenv="MELDFRAME_REGISTRY=Zot.Example"
imgsh "push: a registry in upper case" 2 "in lower case" - push
imgenv="$rev MELDFRAME_REGISTRY=zot.example.internal:5000 DOCKER_PASSWORD=never-printed-value"
imgsh "push: no credential of the environment is printed" 0 - "never-printed-value" push
# A tree with changes: untracked files count (the build context would carry them).
: > "$img/extra.txt"
imgenv="$rev MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "a dirty tree gets a -dirty tag" 0 "--tag zot.example.internal:5000/team/meldframe-server:$short-dirty" - build
imgsh "build --latest: a dirty tree is refused" 2 "--latest on a tree with changes" "docker build" build --latest
imgsh "build --latest: a dirty tree is refused in a dry run too" 2 "--latest on a tree with changes" - build --latest --dry-run
imgsh "push --latest: a dirty tree is refused" 2 "--latest on a tree with changes" "docker push" push --latest
imgsh "push: a dirty tree is refused" 2 "the working tree has changes" "docker push" push
imgsh "push: a dirty tree is refused in a dry run too" 2 "the working tree has changes" - push --dry-run
rm -f "$img/extra.txt"
imggit tag v0.1.0 2>/dev/null
imgsh "build: a tag on HEAD is a tag of the image and its version" 0 "IMAGE_VERSION=v0.1.0" - build
imgsh "build: the tag of a release as a second tag" 0 "--tag zot.example.internal:5000/team/meldframe-server:v0.1.0" - build
imggit tag -d v0.1.0 >/dev/null 2>&1
imggit tag rel/1 2>/dev/null
imgsh "build: a release tag that is no image tag is skipped with a note, not a failure" 0 "not a valid image tag" "rel/1:" build
imgsh "build: ... and it is not the version label either" 0 "IMAGE_VERSION=$short" "IMAGE_VERSION=rel" build
imgenv=""
imgsh "verify: a dry run says what it would do" 0 "would run" "docker run" verify --dry-run

# verify against the fake: a healthy image passes, and each thing it checks fails it when the fake says otherwise.
imgsh "verify: a healthy image passes" 0 "pass  image: a development token list stops it" "FAIL" verify
imgsh "verify: ... and checks that the start log has no example module" 0 "the start log has no example module and no example tool" - verify
imgsh "verify: the client secret goes to docker by name, never in a command line" 0 - "OIDC_CLIENT_SECRET=" verify
imgenv="FAKE_DEV_RUN_OK=1"
imgsh "verify: a development token list that starts the server fails it (the image has dev-tokens)" 1 "image has the dev-tokens feature" - verify
imgenv="FAKE_DEV_TEXT=meldframe-server:no-way-to-sign-in-or-so"
imgsh "verify: a refusal in other words than a build without the feature fails it" 1 "says something else" - verify
imgenv="FAKE_LOG_EXAMPLE=1"
imgsh "verify: an example module or tool in the start log fails it" 1 "built with the example feature" - verify
imgenv="FAKE_LOG_EMPTY=1"
imgsh "verify: a start log that lists no module fails it (the check must not be blind)" 1 "lists no module" - verify
imgenv="FAKE_ROOT_WRITABLE=1"
imgsh "verify: a root file system that root can write fails it" 1 "root included" - verify
imgenv="FAKE_NO_CA=1"
imgsh "verify: an image with no CA store fails it" 1 "the image has no CA store" - verify
imgenv="FAKE_RO=false"
imgsh "verify: a container not started read-only fails it" 1 "not started with a read-only root" - verify
imgenv="FAKE_LOG_SECRET=1"
imgsh "verify: the client secret in a log line fails it" 1 "secret is in the log" - verify
imgenv="FAKE_USER=root"
imgsh "verify: an image that runs as root fails it" 1 "not 10001:10001" - verify
imgenv="FAKE_EXIT=137"
imgsh "verify: a stop that does not end with 0 fails it" 1 "exit code 0" - verify
imgenv=""
# An interrupt ends verify with a failure, after the cleanup: a slow `docker stop` is the moment to send it.
: > "$imglog"
( cd "$img" && PATH="$img/bin:$PATH" FAKE_DOCKER_LOG="$imglog" FAKE_STOP_SLEEP=3 sh scripts/image.sh verify >/dev/null 2>&1 ) &
verify_pid=$!
sleep 1.5
kill -TERM "$verify_pid" 2>/dev/null
wait "$verify_pid"
rc=$?
if [ "$rc" = 143 ] && grep -q '^docker rm -f meldframe-verify-' "$imglog"; then echo "pass  image.sh: verify, interrupted, cleans up and exits 143"; else echo "FAIL  image.sh: verify, interrupted, exited $rc (wanted 143 after a cleanup)"; fail=1; fi
rm -rf "$img" "$imglog"

# The files of the image keep the promises that a build would otherwise have to show.
root="$here/../.."
df="$root/Dockerfile"
if [ -f "$df" ]; then
  has() { grep -qE -- "$2" "$df" && echo "pass  Dockerfile: $1" || { echo "FAIL  Dockerfile: $1"; fail=1; }; }
  hasnt() { if grep -vE '^[[:space:]]*#' "$df" | grep -qE -- "$2"; then echo "FAIL  Dockerfile: $1"; fail=1; else echo "pass  Dockerfile: $1"; fi; }
  has "builds the release recipe of docs/operations.md" 'cargo build --release --locked -p meldframe-server --no-default-features --features release'
  hasnt "has no development feature (dev, dev-tokens, example)" '(--features[ =]+(dev|example)|dev-tokens|release,)'
  has "builds the Rune page with its own script" 'frontends/rune/apps/web-rune/build\.sh'
  hasnt "does not build or copy a frozen client (apps/web, packages, npm)" '(apps/web([^-]|$)|npm |vite|packages/web)'
  has "pins the build image by digest" '^ARG RUST_IMAGE=.*@sha256:[0-9a-f]{64}'
  has "pins the runtime image by digest" '^ARG RUNTIME_IMAGE=.*@sha256:[0-9a-f]{64}'
  has "runs as a user with a number" '^USER 10001:10001'
  has "has a health check" '^HEALTHCHECK '
  has "stops on SIGTERM" '^STOPSIGNAL SIGTERM'
  has "names the web directory" 'MELDFRAME_WEB_DIR=/opt/meldframe/web'
  has "makes the live file the default of the page in the web stage (/ is the sign-in gate, not the demonstration scene)" '^ENV MELDFRAME_WEB_LIVE_DEFAULT=1$'
  hasnt "sets no sign-in variable, token or secret" 'MELDFRAME_(OIDC|PUBLIC_ORIGIN|DEV|REVIEWERS)|DATABASE_URL|PASSWORD|SECRET'
  # Every directory the Dockerfile copies from the context is let through by .dockerignore (else the build copies nothing).
  di="$root/.dockerignore"
  for src in $(grep -E '^COPY ' "$df" | grep -v -- '--from' | sed 's/^COPY[[:space:]]*\(--[a-z]*=[^ ]*[[:space:]]*\)*//' | awk '{ for (i = 1; i < NF; i++) print $i }' | sed 's|/.*||'); do
    if grep -qxF "!$src" "$di" || grep -qE "^!$src/" "$di"; then echo "pass  .dockerignore lets through $src"; else echo "FAIL  .dockerignore does not let through $src, which the Dockerfile copies"; fail=1; fi
  done
  if grep -qxF '*' "$di"; then echo "pass  .dockerignore starts from everything excluded"; else echo "FAIL  .dockerignore is not an allow-list (no '*' line)"; fail=1; fi
  # The frozen client's Rust stub is a workspace member (its manifest and rust/ are let through); its sources are not.
  if grep -E '^!apps/web' "$di" | grep -vxE '!apps/web/(Cargo\.toml|rust)'; then echo "FAIL  .dockerignore lets through the sources of the frozen client"; fail=1; else echo "pass  .dockerignore lets through the manifest and the Rust stub of the frozen client only"; fi
  if grep -qE '^!(\.env|docker/deploy\.env|secrets|\.dev-token)' "$di"; then echo "FAIL  .dockerignore lets through a secret"; fail=1; else echo "pass  .dockerignore keeps out the secrets"; fi
fi
cf="$root/docker-compose.deploy.yml"
if [ -f "$cf" ]; then
  if grep -E '^[[:space:]]+image:[[:space:]]+postgres' "$cf" | grep -qE '@sha256:[0-9a-f]{64}'; then echo "pass  compose: Postgres is pinned by digest"; else echo "FAIL  compose: Postgres is not pinned by digest"; fail=1; fi
  if grep -qE '^[[:space:]]+ports:' "$cf" && awk '/^  postgres:/{p=1;next} /^  [a-z]/{p=0} p&&/ports:/{f=1} END{exit !f}' "$cf"; then echo "FAIL  compose: Postgres publishes a port"; fail=1; else echo "pass  compose: Postgres publishes no port"; fi
  if grep -qE 'POSTGRES_PASSWORD(:[[:space:]]+|=)[^$[:space:]]' "$cf"; then echo "FAIL  compose: a literal Postgres password"; fail=1; else echo "pass  compose: no literal Postgres password"; fi
  if grep -qE '\$\{(POSTGRES_PASSWORD|MELDFRAME_IMAGE|MELDFRAME_OIDC_CLIENT_ID):-' "$cf"; then echo "FAIL  compose: a required value has a default"; fail=1; else echo "pass  compose: required values have no default"; fi
  if grep -q 'MELDFRAME_OIDC_CLIENT_SECRET:' "$cf"; then echo "FAIL  compose: the client secret is an environment variable"; fail=1; else echo "pass  compose: the client secret is a file"; fi
  if grep -q 'MELDFRAME_DEV_TOKENS' "$cf"; then echo "FAIL  compose: development tokens"; fail=1; else echo "pass  compose: no development token"; fi
  # Behind a reverse proxy the per-client connection cap is the whole deployment's: the compose file defaults it to the total cap.
  if grep -qE '^[[:space:]]+MELDFRAME_MAX_CONNECTIONS_PER_CLIENT: \$\{MELDFRAME_MAX_CONNECTIONS_PER_CLIENT:-\$\{MELDFRAME_MAX_CONNECTIONS:-512\}\}$' "$cf"; then echo "pass  compose: the per-client connection cap defaults to the total cap"; else echo "FAIL  compose: the per-client connection cap does not default to MELDFRAME_MAX_CONNECTIONS (behind a proxy it would be 32 for everyone)"; fail=1; fi
  for v in MELDFRAME_TRUSTED_PROXIES MELDFRAME_SHUTDOWN_SECS MELDFRAME_WS_IDLE_SECS MELDFRAME_OIDC_ID_TOKEN_TTL_S MELDFRAME_LIVE_MAX_STREAMS MELDFRAME_LIVE_STREAMS_PER_FILE; do
    if grep -qE "^[[:space:]]+$v:[[:space:]]*\$" "$cf"; then echo "pass  compose: passes $v through when set"; else echo "FAIL  compose: does not pass $v through"; fail=1; fi
  done
  if head -n 12 "$cf" | grep -q 'STAGING AND INTERNAL USE ONLY'; then echo "pass  compose: the header says it is a staging file until TLS"; else echo "FAIL  compose: the header does not say that it is staging only"; fail=1; fi
  if grep -qE '^secrets/$' "$root/.gitignore" || ! grep -qxF '/secrets/' "$root/.gitignore"; then echo "FAIL  .gitignore: secrets/ is not anchored to the root"; fail=1; else echo "pass  .gitignore: /secrets/ is anchored"; fi
fi
