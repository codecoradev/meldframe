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
imgpaths "a Rust file of a core crate" false "crates/core/meldframe-render/src/lib.rs"
imgpaths "a file of the server" false "apps/server/src/main.rs"
imgpaths "a Rune view crate" false "frontends/rune/crates/ui/meldframe-ui-rune/src/lib.rs"
imgpaths "a note" false "docs/operations.md"
imgpaths "the compose file (it is not built)" false "docker-compose.deploy.yml"
imgpaths "a name that only looks like the Dockerfile" false "Dockerfile.bak"
imgpaths "the web client's manifest" false "apps/web/package.json"
imgpaths "an unreadable diff builds" true ""
imgpaths "a release builds, whatever the files" true "crates/core/meldframe-render/src/lib.rs" main

# The script, in a repository of its own with a fake docker.
img=$(mktemp -d)
imglog=$(mktemp)
mkdir -p "$img/scripts" "$img/bin"
cp "$here/../image.sh" "$img/scripts/image.sh"
cat > "$img/bin/docker" <<'FAKE'
#!/bin/sh
echo "docker $*" >> "$FAKE_DOCKER_LOG"
if [ "$1 $2" = "image inspect" ]; then exit "${FAKE_DOCKER_INSPECT:-0}"; fi
exit 0
FAKE
chmod +x "$img/bin/docker"
: > "$img/Dockerfile"
imggit() { git -C "$img" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -c tag.gpgsign=false "$@"; }
imggit init -q 2>/dev/null
imggit add Dockerfile scripts/image.sh bin/docker 2>/dev/null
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
imgenv="MELDFRAME_IMAGE_TAG=bad..tag/x"
imgsh "an invalid tag" 2 "not a valid tag" - build
imgenv="MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: pushes the tag of the commit and nothing else" 0 "docker push zot.example.internal:5000/team/meldframe-server:$short" ":latest" push
imgsh "push --latest: pushes latest too" 0 "docker push zot.example.internal:5000/team/meldframe-server:latest" - push --latest
imgsh "push: no docker login, ever" 0 - "docker login" push
imgenv="FAKE_DOCKER_INSPECT=1 MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "push: an image that was not built here" 2 "run scripts/image.sh build first" "docker push" push
imgenv=""
imgsh "push: no registry" 2 "set MELDFRAME_REGISTRY" "docker push" push
imgsh "push: no registry is refused in a dry run too" 2 "set MELDFRAME_REGISTRY" - push --dry-run
imgenv="MELDFRAME_REGISTRY=user:hunter2secret@zot.example.internal"
imgsh "push: a registry with a password is refused, and not repeated" 2 "no name and password" "hunter2secret" push
imgenv="MELDFRAME_REGISTRY=https://zot.example.internal"
imgsh "push: a registry with a scheme" 2 "no scheme" "docker push" push
imgenv="MELDFRAME_REGISTRY=Zot.Example"
imgsh "push: a registry in upper case" 2 "in lower case" - push
imgenv="MELDFRAME_REGISTRY=zot.example.internal:5000 DOCKER_PASSWORD=never-printed-value"
imgsh "push: no credential of the environment is printed" 0 - "never-printed-value" push
# A tree with changes: untracked files count (the build context would carry them).
: > "$img/extra.txt"
imgenv="MELDFRAME_REGISTRY=zot.example.internal:5000/team"
imgsh "a dirty tree gets a -dirty tag" 0 "--tag zot.example.internal:5000/team/meldframe-server:$short-dirty" - build
imgsh "push: a dirty tree is refused" 2 "the working tree has changes" "docker push" push
imgsh "push: a dirty tree is refused in a dry run too" 2 "the working tree has changes" - push --dry-run
rm -f "$img/extra.txt"
imggit tag v0.1.0 2>/dev/null
imgsh "build: a tag on HEAD is a tag of the image and its version" 0 "IMAGE_VERSION=v0.1.0" - build
imgsh "build: the tag of a release as a second tag" 0 "--tag zot.example.internal:5000/team/meldframe-server:v0.1.0" - build
imgsh "verify: a dry run says what it would do" 0 "would run" "docker run" verify --dry-run
imgenv=""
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
  hasnt "sets no sign-in variable, token or secret" 'MELDFRAME_(OIDC|PUBLIC_ORIGIN|DEV|REVIEWERS)|DATABASE_URL|PASSWORD|SECRET'
  # Every directory the Dockerfile copies from the context is let through by .dockerignore (else the build copies nothing).
  di="$root/.dockerignore"
  for src in $(grep -E '^COPY ' "$df" | grep -v -- '--from' | sed 's/^COPY[[:space:]]*\(--[a-z]*=[^ ]*[[:space:]]*\)*//' | awk '{ for (i = 1; i < NF; i++) print $i }' | sed 's|/.*||'); do
    if grep -qxF "!$src" "$di" || grep -qE "^!$src/" "$di"; then echo "pass  .dockerignore lets through $src"; else echo "FAIL  .dockerignore does not let through $src, which the Dockerfile copies"; fail=1; fi
  done
  if grep -qxF '*' "$di"; then echo "pass  .dockerignore starts from everything excluded"; else echo "FAIL  .dockerignore is not an allow-list (no '*' line)"; fail=1; fi
  if grep -qE '^!(apps/web|\.env|docker/deploy\.env|secrets|\.dev-token)' "$di"; then echo "FAIL  .dockerignore lets through the frozen client or a secret"; fail=1; else echo "pass  .dockerignore keeps out the frozen client and the secrets"; fi
fi
cf="$root/docker-compose.deploy.yml"
if [ -f "$cf" ]; then
  if grep -E '^[[:space:]]+image:[[:space:]]+postgres' "$cf" | grep -qE '@sha256:[0-9a-f]{64}'; then echo "pass  compose: Postgres is pinned by digest"; else echo "FAIL  compose: Postgres is not pinned by digest"; fail=1; fi
  if grep -qE '^[[:space:]]+ports:' "$cf" && awk '/^  postgres:/{p=1;next} /^  [a-z]/{p=0} p&&/ports:/{f=1} END{exit !f}' "$cf"; then echo "FAIL  compose: Postgres publishes a port"; fail=1; else echo "pass  compose: Postgres publishes no port"; fi
  if grep -qE 'POSTGRES_PASSWORD(:[[:space:]]+|=)[^$[:space:]]' "$cf"; then echo "FAIL  compose: a literal Postgres password"; fail=1; else echo "pass  compose: no literal Postgres password"; fi
  if grep -qE '\$\{(POSTGRES_PASSWORD|MELDFRAME_IMAGE|MELDFRAME_OIDC_CLIENT_ID):-' "$cf"; then echo "FAIL  compose: a required value has a default"; fail=1; else echo "pass  compose: required values have no default"; fi
  if grep -q 'MELDFRAME_OIDC_CLIENT_SECRET:' "$cf"; then echo "FAIL  compose: the client secret is an environment variable"; fail=1; else echo "pass  compose: the client secret is a file"; fi
  if grep -q 'MELDFRAME_DEV_TOKENS' "$cf"; then echo "FAIL  compose: development tokens"; fail=1; else echo "pass  compose: no development token"; fi
fi
