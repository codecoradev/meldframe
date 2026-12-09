#!/usr/bin/env bash
# Builds the Rune web app (E8.4.1) into a static folder: the wasm, the wasm-bindgen glue, the full Inter faces beside the script,
# the page and a scene file. It runs Rune's own `scripts/web-build.sh` from the pinned revision, so the profile (opt-level s, thin
# LTO, one codegen unit, stripped, the build machine's paths remapped), the glue (`--remove-name-section`) and the font copy are
# Rune's, not ours.
#
# Usage: build.sh [--out DIR] [--scene FILE] [--dev]
#   --out DIR     the folder to write (default apps/web-rune/.web, git-ignored; it is replaced file by file, not emptied)
#   --scene FILE  the scene file served beside the page as scene.json (default tools/snap/scenes/fixture.json)
#   --dev         Rune's fast profile instead of the size one: about twice the size, names kept; never to be measured
# MELDFRAME_STANDARD_EDITOR_URL (environment) is where the refusal pages of E8.4.3 send a person to the standard web editor, a
#   relative or absolute URL (letters, digits and . _ ~ : / % + @ # = ? - only). Unset, the pages have no such link: no deployment
#   path of the Rune build is decided, and a guessed relative link looped back to the Rune page on the development server.
# MELDFRAME_WEB_LIVE_DEFAULT=1 (environment) makes the live file, behind the sign-in gate, what `/` opens, in the copy of boot.js only
#   (scripts/live-default.py turns `live === '1'` into `live !== '0'` and stops the build when that line is not found once); `?live=0`
#   then opens the scene file. Unset, `/` is the scene file and `?live=1` the live one, which is what the smoke and the CSP check ask.
#   The image of the server (Dockerfile) sets it, because there `/` is the editor of a deployment, not a demonstration.
# Needs, besides the toolchain of frontends/rune (rust-toolchain.toml, with the wasm32 target) and python3 (3.11 or newer):
# the wasm-bindgen CLI at the version of frontends/rune/Cargo.lock. It is looked for in ~/.cargo-rune/bin first, where
#   cargo install wasm-bindgen-cli --version <that version> --locked --root ~/.cargo-rune
# puts it, so the one of the main workspace (another version) stays where it is.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rune_ws=$(cd "$here/../.." && pwd)
repo=$(cd "$rune_ws/../.." && pwd)
out="$here/.web"
scene="$repo/frontends/rune/tools/snap/scenes/fixture.json"
mode=()
while (($#)); do
    case "$1" in
        --out) out=${2:?--out needs a directory}; shift 2 ;;
        --scene) scene=${2:?--scene needs a file}; shift 2 ;;
        --dev) mode=(--dev); shift ;;
        -h | --help) sed -n '2,21p' "$0"; exit 0 ;;
        *) echo "build.sh: unknown option $1" >&2; exit 2 ;;
    esac
done
case "$out" in
    "" | "." | "/" | "$HOME" | "$PWD" | "$repo" | "$rune_ws") echo "build.sh: refusing to write into '$out'" >&2; exit 1 ;;
esac
[ -f "$scene" ] || { echo "build.sh: no scene file at $scene" >&2; exit 1; }

cd "$rune_ws"
[ -d "$HOME/.cargo-rune/bin" ] && export PATH="$HOME/.cargo-rune/bin:$PATH"
want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{ print $2 }' || true)
if [ "$have" != "$want" ]; then
    echo "build.sh: wasm-bindgen '${have:-none}' is not the $want of frontends/rune/Cargo.lock." >&2
    echo "  cargo install wasm-bindgen-cli --version $want --locked --root ~/.cargo-rune" >&2
    exit 1
fi

# Rune's script is in the git checkout cargo made of the pinned revision: find it through the manifest of the `rune` package.
rune_manifest=$(cargo metadata --format-version 1 --locked | python3 -c '
import json, sys
m = json.load(sys.stdin)
print(next(p["manifest_path"] for p in m["packages"] if p["name"] == "rune"))')
rune_script="$(dirname "$rune_manifest")/../../scripts/web-build.sh"
[ -f "$rune_script" ] || { echo "build.sh: no web-build.sh beside $rune_manifest" >&2; exit 1; }

mkdir -p "$out"
bash "$rune_script" meldframe-web-rune --out "$out" --no-html ${mode[@]+"${mode[@]}"}
# The page, the support check it imports and the two refusal pages with their script and sheet (E8.4.3): every .html, .js and .css
# of web/. The refusal pages mark their link to the standard web editor (`<!--standard-editor-->` ... `<!--/standard-editor-->`,
# the URL a placeholder): it is filled from MELDFRAME_STANDARD_EDITOR_URL in the copy, and removed when that is unset.
cp "$here"/web/*.html "$here"/web/*.js "$here"/web/*.css "$out/"
editor_url=${MELDFRAME_STANDARD_EDITOR_URL-}
case "$editor_url" in
    *[!A-Za-z0-9._~:/%+@#=?-]*) echo "build.sh: MELDFRAME_STANDARD_EDITOR_URL has a character outside . _ ~ : / % + @ # = ? - and letters and digits" >&2; exit 2 ;;
esac
EDITOR_URL=$editor_url python3 - "$out" <<'PY'
import os, re, sys
url = os.environ["EDITOR_URL"]
for name in ("unsupported-firefox.html", "unsupported-mobile.html"):
    path = os.path.join(sys.argv[1], name)
    text = open(path, encoding="utf-8").read()
    block = re.compile(r"<!--standard-editor-->\n(.*?)<!--/standard-editor-->\n", re.S)
    text = block.sub((lambda m: m.group(1).replace("@STANDARD_EDITOR_URL@", url)) if url else "", text)
    open(path, "w", encoding="utf-8").write(text)
PY
case "${MELDFRAME_WEB_LIVE_DEFAULT-}" in
    "" | 0) ;;
    1) python3 "$here/scripts/live-default.py" "$out/boot.js" || { echo "build.sh: MELDFRAME_WEB_LIVE_DEFAULT=1 could not be applied to boot.js" >&2; exit 1; } ;;
    *) echo "build.sh: MELDFRAME_WEB_LIVE_DEFAULT is 1 or unset" >&2; exit 2 ;;
esac
cp "$scene" "$out/scene.json"
echo "build.sh: $out ($(ls "$out" | tr '\n' ' '))"
