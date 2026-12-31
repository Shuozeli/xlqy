#!/bin/sh
# Build the deployable web version of the full game client (Bevy WASM,
# client/) for Cloudflare Pages Free: one directory with the page, the split
# WASM module and the packed, on-demand asset origin (same origin), ready
# for tools/web_assets/deploy_web_client.sh. Nothing is uploaded here.
#
#   tools/web_assets/build_web_client.sh --out <dir> \
#       [--ws-url wss://game.example.com/ws] [--server-http-base https://game.example.com] \
#       [--web <trunk dist built with --public-url />] [--report <pack report file>] \
#       [--server <release server binary> | --no-catalogue] [--no-app-icon]
#
# Steps: trunk release build (--public-url /; skipped with --web) ->
# static login catalogue assets (server --export-catalogue into
# assets/catalogue/, from this checkout's data/; the server that will serve
# these clients must be built from the same data, else they fall back to the
# in-band catalogue; --server reuses a built binary, otherwise it is built) ->
# export_web_assets.py --pack (index v2, Pages limits enforced) ->
# web_deploy_tree.py finish (WASM parts, endpoints, _headers, verify) ->
# the companion no-JSON gate. The app icon comes from app-icon/out/web, which
# is not in the repository (tools/app_icon/make.py); without it the build stops
# unless --no-app-icon asks for a developer build. <dir> must not exist or be a previous output.
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
game=$(cd "$here/../.." && pwd)
out= web= report= server= catalogue=1 godot_pck= build_godot_pck=1 app_icon=$game/app-icon/out/web
signing_key=${XLQY_RELEASE_SIGNING_KEY:-}
if [ -z "$signing_key" ] && [ -f "$HOME/.config/xlqy-release/release-ed25519.key" ]; then
  signing_key="$HOME/.config/xlqy-release/release-ed25519.key"
fi
ws_url=${XLQY_GAME_WS_URL:-wss://game.example.com/ws}
http_base=${XLQY_GAME_HTTP_BASE:-https://game.example.com}

while [ $# -gt 0 ]; do
  case $1 in
    --out) out=$2; shift 2 ;;
    --web) web=$2; shift 2 ;;
    --report) report=$2; shift 2 ;;
    --server) server=$2; shift 2 ;;
    --no-catalogue) catalogue=; shift ;;
    --godot-pck) godot_pck=$2; shift 2 ;;
    --no-godot-pck) build_godot_pck=; shift ;;
    --signing-key) signing_key=$2; shift 2 ;;
    --no-app-icon) app_icon=; shift ;;
    --ws-url) ws_url=$2; shift 2 ;;
    --server-http-base) http_base=$2; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$out" ] || { echo "usage: $0 --out DIR [--web DIR] [--ws-url URL] [--server-http-base URL]" >&2; exit 64; }
[ -z "$app_icon" ] || [ -f "$app_icon/favicon-16.png" ] ||
  { echo "no app icon in $app_icon: make it with tools/app_icon/make.py, or pass --no-app-icon" >&2; exit 1; }
if [ -e "$out" ]; then
  [ -f "$out/index.html" ] && [ -f "$out/assets/content-index.bin" ] ||
    { echo "$out exists and is not a previous build; refusing to replace it" >&2; exit 1; }
  rm -rf "$out"
fi
mkdir -p "$out"
out=$(cd "$out" && pwd)
[ -n "$report" ] || report=$out.pack-report.json

if [ -z "$web" ]; then
  web=$out.trunk
  rm -rf "$web"
  echo "== trunk release build -> $web"
  # No build-machine paths in the module (web_deploy_tree.py verify checks).
  . "$game/tools/release_rustflags.sh"
  xlqy_release_rustflags "$game"
  (cd "$game/client" && env -u NO_COLOR CARGO_INCREMENTAL=0 trunk build --release --public-url / --dist "$web")
fi

echo "== page + client from $web"
cp -R "$web/." "$out/"

if [ -n "$catalogue" ]; then
  if [ -z "$server" ]; then
    echo "== release server build (catalogue exporter)"
    (cd "$game/server" && CARGO_INCREMENTAL=0 cargo build --release -p xlqy3-server --bin server)
    server=$game/server/target/release/server
  fi
  echo "== static login catalogue assets -> $game/assets/catalogue"
  "$server" --data "$game/data" --export-catalogue "$game/assets"
else
  echo "== no catalogue assets: clients use the in-band catalogue"
  rm -rf "$game/assets/catalogue"
fi

echo "== packed asset origin (index v2; single files hard-linked)"
# Without the WebP copies of pictures that are also there as blocks.
art=$out.art
rm -rf "$art"
python3 "$game/tools/release_art.py" --assets "$game/assets" --out "$art"
python3 "$here/export_web_assets.py" --assets "$art" --out "$out" --pack --report "$report"
rm -rf "$art"

if [ -n "$build_godot_pck" ]; then
  mkdir -p "$out/godot"
  if [ -n "$godot_pck" ]; then
    echo "== Godot Android UI hot-update pack from $godot_pck -> $out/godot/main.pck"
    cp "$godot_pck" "$out/godot/main.pck"
  else
    godot_bin=${GODOT_BIN:-$(command -v godot 2>/dev/null || true)}
    [ -x "${godot_bin:-}" ] || godot_bin=/opt/homebrew/bin/godot
    [ -x "$godot_bin" ] || godot_bin=/Applications/Godot.app/Contents/MacOS/Godot
    [ -x "$godot_bin" ] || {
      echo "Godot CLI not found (set GODOT_BIN or pass --no-godot-pck)" >&2
      exit 1
    }
    echo "== Godot Android UI hot-update pack -> $out/godot/main.pck"
    "$godot_bin" --headless --path "$game/mobile/godot" --import >/dev/null 2>&1 || true
    "$godot_bin" --headless --path "$game/mobile/godot" --export-pack "Android" "$out/godot/main.pck" >/dev/null
  fi
fi

# Error reporting (docs/architecture/client-observability.md): XLQY_SENTRY_DSN
# empty = off. The release is the app version + git short sha.
version=$(node -p "require('$game/desktop/electron/package.json').version")
sha=$(git -C "$game" rev-parse --short HEAD 2>/dev/null || echo unknown)
XLQY_SENTRY_RELEASE=${XLQY_SENTRY_RELEASE:-xlqy@$version+$sha}
export XLQY_SENTRY_RELEASE
echo "== finish (wasm parts, endpoints $ws_url, _headers, godot pck $([ -f "$out/godot/main.pck" ] && echo on || echo off), reporting $([ -n "${XLQY_SENTRY_DSN:-}" ] && echo on || echo off)) + verify"
python3 "$here/web_deploy_tree.py" finish --tree "$out" --ws-url "$ws_url" --server-http-base "$http_base" --signing-key "$signing_key" ${app_icon:+--app-icon "$app_icon"}

echo "== no-JSON gate"
node "$game/web-companion/scripts/no-json-gate.mjs" "$out"

echo "DONE $out (test-only pack report: $report)"
