#!/bin/sh
# Builds, pushes and checks the container image of the server and the Rune web editor (the Dockerfile at the repository
# root; docs/operations.md, "Running the image"). Plain POSIX sh, nothing GNU only (a stock Mac runs it).
#
#   scripts/image.sh [--dry-run] build  [--latest] [-- EXTRA DOCKER BUILD ARGS]
#   scripts/image.sh [--dry-run] push   [--latest]
#   scripts/image.sh [--dry-run] verify [IMAGE]
#
#   build   `docker build` the image and tag it. The tag is the short commit (`-dirty` after it when the tree has changes),
#           and the tag of a release too when one points at HEAD; MELDFRAME_IMAGE_TAG replaces it. The labels
#           (`org.opencontainers.image.*`) come from the working tree: the commit, its date, the tag, the origin URL
#           (userinfo removed, and only when it is http or https) and MELDFRAME_IMAGE_LICENSES (nothing when unset).
#           Arguments after `--` go to `docker build` (--platform, --network, --build-arg RUST_IMAGE=... for a mirror).
#   push    `docker push` the tags that `build` made. Refuses an unset MELDFRAME_REGISTRY, a registry that looks like it
#           holds credentials, a tree with changes, an image that was not built here, and an image whose
#           `org.opencontainers.image.revision` label is not the commit at HEAD (built from another commit, or from
#           an older checkout, under a tag that is now HEAD's). The login is yours.
#   verify  runs the image (needs a docker daemon and curl): the user, the refusal of a start with no way to sign in,
#           the refusal of a development token list (the image was built without the feature), the health check, the
#           pages and their headers, a read-only root, the web directory not writable by the server's user, no example
#           module or tool in the start log, and a stop on SIGTERM that ends with 0.
#
# MELDFRAME_REGISTRY      host[:port][/namespace] of the registry (a zot, for example); nothing is assumed. Unset, `build`
#                         makes a local image named MELDFRAME_IMAGE_NAME:TAG.
# MELDFRAME_IMAGE_NAME    the image name, `meldframe-server` by default.
# MELDFRAME_IMAGE_TAG     replaces the tag of the commit.
# MELDFRAME_IMAGE_SOURCE  replaces the origin URL in the source label. MELDFRAME_IMAGE_LICENSES fills the licenses label.
# `latest` is a tag only when `--latest` is given, and never on a tree with changes. `--dry-run` prints each docker command and runs none (a refusal is
# still a refusal). Nothing here reads, stores or prints a credential: `docker login <registry>` is the operator's, and a
# registry that carries a name and password in its address is refused without being repeated.
# Exit: 0 done, 1 a check of `verify` failed or docker failed, 2 a refusal or a bad command line.
set -eu
# The Dockerfile has cache mounts and COPY --chmod, which the classic builder refuses.
DOCKER_BUILDKIT=1
export DOCKER_BUILDKIT

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
dry=0
latest=0
cmd=""
verify_image=""

die() { echo "image.sh: $*" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry=1 ;;
    --latest) latest=1 ;;
    -h | --help) sed -n '2,28p' "$0"; exit 0 ;;
    --) shift; break ;; # what is left in "$@" goes to `docker build`, one argument each, as it was given
    build | push | verify) [ -z "$cmd" ] || die "one command at a time (got $cmd and $1)"; cmd=$1 ;;
    -*) die "unknown option $1" ;;
    *)
      if [ "$cmd" = verify ] && [ -z "$verify_image" ]; then verify_image=$1; else die "unexpected argument $1"; fi
      ;;
  esac
  shift
done
[ -n "$cmd" ] || die "say build, push or verify (--help has the rest)"

registry=${MELDFRAME_REGISTRY:-}
name=${MELDFRAME_IMAGE_NAME:-meldframe-server}
case "$registry" in
  *@* | *://* | *[[:space:]]*) die "MELDFRAME_REGISTRY must be host[:port][/namespace]: no scheme, no name and password, no space" ;;
esac
if [ -n "$registry" ]; then
  printf '%s\n' "$registry" | grep -Eq '^[a-z0-9.-]+(:[0-9]+)?(/[a-z0-9._-]+)*$' \
    || die "MELDFRAME_REGISTRY must be host[:port][/namespace] in lower case"
  registry=${registry%/}
fi
printf '%s\n' "$name" | grep -Eq '^[a-z0-9]+([._-][a-z0-9]+)*(/[a-z0-9]+([._-][a-z0-9]+)*)*$' || die "MELDFRAME_IMAGE_NAME is not a valid image name"

cd "$root"
command -v git >/dev/null 2>&1 || die "git is needed (the tag and the labels come from the tree)"
sha=$(git rev-parse HEAD 2>/dev/null) || die "not a git repository: the tag and the labels come from the commit"
short=$(git rev-parse --short=12 HEAD)
if [ -n "$(git status --porcelain)" ]; then dirty=1; else dirty=0; fi
release=$(git describe --tags --exact-match HEAD 2>/dev/null || true)

tag=${MELDFRAME_IMAGE_TAG:-$short}
[ -n "${MELDFRAME_IMAGE_TAG:-}" ] || [ "$dirty" = 0 ] || tag="$tag-dirty"
valid_tag() { printf '%s\n' "$1" | grep -Eq '^[A-Za-z0-9_][A-Za-z0-9._-]{0,127}$'; }
valid_tag "$tag" || die "not a valid tag: $tag"
# A git tag may hold what an image tag may not (a slash, for one): that tag is left out, said once, and the build goes on.
if [ -n "$release" ] && ! valid_tag "$release"; then
  echo "image.sh: note: the tag $release on HEAD is not a valid image tag; the image is tagged $tag only" >&2
  release=""
fi
tags="$tag"
if [ -n "$release" ] && [ "$dirty" = 0 ] && [ -z "${MELDFRAME_IMAGE_TAG:-}" ]; then
  tags="$tags $release"
fi
if [ "$latest" = 1 ]; then
  [ "$dirty" = 0 ] || die "--latest on a tree with changes: latest would name an image that no commit holds; commit them first"
  tags="$tags latest"
fi
base=$name
[ -z "$registry" ] || base=$registry/$name

# run COMMAND ARG...: runs it, or prints it with --dry-run.
run() {
  if [ "$dry" = 1 ]; then printf '+'; printf ' %s' "$@"; printf '\n'; else "$@"; fi
}
have_docker() {
  [ "$dry" = 1 ] || command -v docker >/dev/null 2>&1 || die "docker is not installed or not on the PATH"
}

source_url=${MELDFRAME_IMAGE_SOURCE:-}
if [ -z "$source_url" ]; then
  origin=$(git remote get-url origin 2>/dev/null || true)
  case "$origin" in
    http://* | https://*) source_url=$(printf '%s\n' "$origin" | sed 's|^\([a-z]*://\)[^/@]*@|\1|') ;;
  esac
fi

case "$cmd" in
  build)
    have_docker
    tagargs=""
    for t in $tags; do tagargs="$tagargs --tag $base:$t"; done
    # $tagargs holds only words that were checked above (a registry, a name and tags have no space or glob character); the
    # arguments after `--` are "$@" and are not split. They come last so that they can override.
    # shellcheck disable=SC2086
    run docker build --file Dockerfile \
      --build-arg "IMAGE_SOURCE=$source_url" \
      --build-arg "IMAGE_REVISION=$sha" \
      --build-arg "IMAGE_VERSION=${release:-$tag}" \
      --build-arg "IMAGE_CREATED=$(git log -1 --format=%cI HEAD)" \
      --build-arg "IMAGE_LICENSES=${MELDFRAME_IMAGE_LICENSES:-}" \
      $tagargs "$@" .
    [ "$dry" = 1 ] || for t in $tags; do echo "image.sh: built $base:$t"; done
    ;;

  push)
    [ -n "$registry" ] || die "set MELDFRAME_REGISTRY (host[:port][/namespace]) to push: this script pushes nowhere by default"
    [ "$dirty" = 0 ] || die "the working tree has changes: commit them, and build again, before a push (an image of a dirty tree names no commit)"
    case "$tag" in *-dirty) die "refusing to push a -dirty tag" ;; esac
    have_docker
    for t in $tags; do
      if [ "$dry" = 0 ] && ! docker image inspect "$base:$t" >/dev/null 2>&1; then
        die "$base:$t is not in the local image store: run scripts/image.sh build first (with the same options)"
      fi
      # The tag is the commit's name, so the image under it must have been built from that commit: a tag that was moved on
      # by a later build, a pull of a different image, or a build from an older checkout all show here.
      if [ "$dry" = 0 ]; then
        built=$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$base:$t" 2>/dev/null || true)
        [ "$built" = "$sha" ] || die "$base:$t was built from '${built:-no revision label}', not from HEAD ($sha): build again from this commit before a push"
      fi
    done
    for t in $tags; do run docker push "$base:$t"; done
    [ "$dry" = 1 ] || echo "image.sh: pushed to $registry (the login, and the registry's own refusals, are not this script's)"
    ;;

  verify)
    have_docker
    image=${verify_image:-$base:$tag}
    command -v curl >/dev/null 2>&1 || die "curl is needed to ask the running container"
    if [ "$dry" = 1 ]; then
      echo "+ would run $image: no way to sign in (must stop), then with a throwaway sign-in configuration, --read-only, and ask /v1/health, / and the wasm"
      exit 0
    fi
    fail() { echo "FAIL  image: $1" >&2; exit 1; }
    pass() { echo "pass  image: $1"; }
    c="meldframe-verify-$$"
    vol="meldframe-verify-assets-$$"
    work=$(mktemp -d)
    cleanup() {
      docker rm -f "$c" >/dev/null 2>&1 || true
      docker volume rm -f "$vol" >/dev/null 2>&1 || true
      rm -rf "$work"
    }
    # An interrupt ends the script with a failure after the cleanup (the EXIT trap): a signal handler that only cleaned up
    # would let the script carry on, or end with 0.
    trap cleanup EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM

    docker image inspect "$image" >/dev/null 2>&1 || fail "$image is not in the local image store"
    user=$(docker image inspect --format '{{.Config.User}}' "$image")
    [ "$user" = 10001:10001 ] || fail "the image runs as '$user', not 10001:10001"
    [ "$(docker image inspect --format '{{len .Config.Healthcheck.Test}}' "$image")" != 0 ] || fail "the image has no HEALTHCHECK"
    docker image inspect --format '{{json .Config.ExposedPorts}}' "$image" | grep -q '8080/tcp' || fail "the image does not expose 8080"
    pass "it runs as 10001:10001, exposes 8080 and has a health check"
    # The server trusts the system's CA store for the sign-in provider's https certificate; with no store it cannot start.
    docker run --rm --entrypoint /bin/sh "$image" -c 'test -s /etc/ssl/certs/ca-certificates.crt' \
      || fail "the image has no CA store (/etc/ssl/certs/ca-certificates.crt): the server could not verify an https sign-in provider"
    pass "it holds the system's CA certificates"

    # A release server does not start without a way to sign in: the refusal comes before anything is opened.
    if docker run --rm --name "$c" --read-only "$image" >"$work/refused" 2>&1; then fail "a start with no way to sign in exited with 0"; fi
    grep -q 'no way to sign in' "$work/refused" || { sed 's/^/      /' "$work/refused" >&2; fail "the refusal of a start with no way to sign in says something else"; }
    pass "a start with no way to sign in is refused, and says so"

    # A throwaway secret for this run. It is passed to docker by the name of the variable, so it is in no command line, and
    # the containers are removed at the end.
    secret=$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')
    MELDFRAME_OIDC_CLIENT_SECRET=$secret
    export MELDFRAME_OIDC_CLIENT_SECRET

    # The image was built with `--no-default-features --features release`: no development tokens. A list of them in the
    # environment must stop it, with the words of a build that does not have the feature (apps/server/src/dev.rs), even with
    # a complete sign-in configuration beside it, so the refusal that is seen is this one and not the missing sign-in.
    if docker run --rm --read-only --env MELDFRAME_PUBLIC_ORIGIN=http://127.0.0.1:8080 --env MELDFRAME_OIDC_ISSUER=http://127.0.0.1:9 \
      --env MELDFRAME_OIDC_CLIENT_ID=meldframe-web --env MELDFRAME_OIDC_CLIENT_SECRET \
      --env MELDFRAME_DEV_TOKENS=0123456789abcdef0123:ws_dev:agent:dev "$image" >"$work/devrefused" 2>&1; then
      fail "a start with a development token list exited with 0: the image has the dev-tokens feature"
    fi
    grep -q 'MELDFRAME_DEV_TOKENS is set, but this build has no development tokens' "$work/devrefused" \
      || { sed 's/^/      /' "$work/devrefused" >&2; fail "the refusal of a development token list says something else: the image may not be a build without the dev-tokens feature"; }
    pass "a development token list stops it, with the words of a build without the dev-tokens feature"

    docker volume create "$vol" >/dev/null
    docker run --detach --name "$c" --read-only --cap-drop ALL --security-opt no-new-privileges \
      --volume "$vol:/var/lib/meldframe/assets" --publish 127.0.0.1::8080 \
      --env MELDFRAME_PUBLIC_ORIGIN=http://127.0.0.1:8080 --env MELDFRAME_OIDC_ISSUER=http://127.0.0.1:9 \
      --env MELDFRAME_OIDC_CLIENT_ID=meldframe-web --env MELDFRAME_OIDC_CLIENT_SECRET \
      "$image" >/dev/null
    addr=$(docker port "$c" 8080/tcp | sed -n '1p')
    port=${addr##*:}
    [ -n "$port" ] || fail "no published port for 8080"
    base_url="http://127.0.0.1:$port"
    up=0
    for _ in $(seq 1 100); do
      [ "$(docker inspect --format '{{.State.Running}}' "$c")" = true ] || { docker logs "$c" >&2; fail "the server stopped"; }
      if [ "$(curl -s -o /dev/null -w '%{http_code}' "$base_url/v1/health" || true)" = 200 ]; then up=1; break; fi
      sleep 0.3
    done
    [ "$up" = 1 ] || { docker logs "$c" >&2; fail "/v1/health did not answer 200 in 30 seconds"; }
    docker exec "$c" /usr/local/bin/meldframe-healthcheck || fail "the image's health check script failed against a healthy server"
    pass "it starts with the sign-in configuration in memory, /v1/health answers 200 and the health check script agrees"

    curl -s -D "$work/page" -o "$work/page.body" "$base_url/" || fail "GET / failed"
    head -n 1 "$work/page" | grep -q ' 200' || fail "GET / did not answer 200"
    for h in "content-security-policy: default-src 'self'" 'x-content-type-options: nosniff' 'referrer-policy: no-referrer'; do
      tr -d '\r' <"$work/page" | grep -qi "^$h" || fail "GET / lacks the header $h"
    done
    tr -d '\r' <"$work/page" | grep -qi '^strict-transport-security' && fail "an http origin sent HSTS"
    grep -q 'boot.js' "$work/page.body" || fail "the page is not the Rune page (no boot.js)"
    curl -s -D "$work/wasm" -o /dev/null "$base_url/app_bg.wasm" || fail "GET /app_bg.wasm failed"
    tr -d '\r' <"$work/wasm" | grep -qi '^content-type: application/wasm' || fail "app_bg.wasm is not served as application/wasm"
    [ "$(curl -s -o /dev/null -w '%{http_code}' "$base_url/v1/session")" = 401 ] || fail "/v1/session with no cookie did not answer 401"
    pass "/ is the Rune page with the headers, the wasm is application/wasm, /v1/session says 401 to a stranger"

    [ "$(docker exec "$c" id -u)" = 10001 ] || fail "the server does not run as uid 10001"
    # The server's user cannot write to / whatever the mount says, so that proves nothing about --read-only. Root owns / and
    # can write there (no capability is needed for the owner's own write bit), unless the root file system is mounted read-only.
    [ "$(docker inspect --format '{{.HostConfig.ReadonlyRootfs}}' "$c")" = true ] || fail "the container was not started with a read-only root file system"
    if docker exec --user 0 "$c" touch /probe 2>/dev/null; then fail "the root file system is writable, root included"; fi
    docker exec "$c" touch /var/lib/meldframe/assets/probe || fail "the assets volume is not writable by the server"
    docker exec "$c" rm -f /var/lib/meldframe/assets/probe
    docker exec "$c" ls -ld /opt/meldframe/web | grep -Eq '^d[r-][w-][x-]r-xr-x[^ ]* +[0-9]+ root root ' || fail "the web directory is not owned by root and closed to writing"
    if docker exec "$c" sh -c 'find /opt/meldframe/web -perm /022 | grep -q .'; then fail "a file of the web directory is writable by group or others"; fi
    pass "uid 10001, read-only root, a writable assets volume, a web directory that root owns and nobody else writes"

    # The start log lists the modules and the tools that the build has (apps/server/src/main.rs). The placeholder tool of the
    # `example` feature must not be among them, and the list must not be empty, or this would pass on a log that says nothing.
    docker logs "$c" >"$work/startlog" 2>&1
    grep -q '^module ' "$work/startlog" || { sed 's/^/      /' "$work/startlog" >&2; fail "the start log lists no module: it cannot show that the example module is absent"; }
    if grep -Eq '^(module example|tool example_)' "$work/startlog"; then fail "the start log lists the example module or tool: the image was built with the example feature"; fi
    pass "the start log has no example module and no example tool"

    docker stop --time 20 "$c" >/dev/null
    [ "$(docker inspect --format '{{.State.ExitCode}}' "$c")" = 0 ] || { docker logs "$c" >&2; fail "SIGTERM did not end the server with exit code 0"; }
    docker logs "$c" 2>&1 | grep -q 'stopped: every connection ended' || fail "the server did not report a clean stop"
    if docker logs "$c" 2>&1 | grep -q "$secret"; then fail "the client secret is in the log"; fi
    pass "SIGTERM ends it with exit code 0 and a clean stop, and the log holds no secret"
    ;;
esac
