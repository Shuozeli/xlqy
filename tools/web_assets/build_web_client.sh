#!/bin/sh
# Build the deployable web version of the full game client (Bevy WASM,
# client/) for Cloudflare Pages Free: one directory with the page, the split
# WASM module and the packed, on-demand asset origin (same origin), ready
# for tools/web_assets/deploy_web_client.sh. Nothing is uploaded here.
#
#   tools/web_assets/build_web_client.sh --out <dir> \
#       [--ws-url wss://game.example.com/ws] [--server-http-base https://game.example.com] \
#       [--web <trunk dist built with --public-url />] [--report <pack report file>] \
#       [--server <release server binary> | --no-catalogue]
#
# Steps: trunk release build (--public-url /; skipped with --web) ->
# static login catalogue assets (server --export-catalogue into
# assets/catalogue/, from this checkout's data/; the server that will serve
# these clients must be built from the same data, else they fall back to the
# in-band catalogue; --server reuses a built binary, otherwise it is built) ->
# export_web_assets.py --pack (index v2, Pages limits enforced) ->
# web_deploy_tree.py finish (WASM parts, endpoints, _headers, verify) ->
# the companion no-JSON gate. <dir> must not exist or be a previous output.
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
game=$(cd "$here/../.." && pwd)
out= web= report= server= catalogue=1
ws_url=${XLQY_GAME_WS_URL:-wss://game.example.com/ws}
http_base=${XLQY_GAME_HTTP_BASE:-https://game.example.com}

while [ $# -gt 0 ]; do
  case $1 in
    --out) out=$2; shift 2 ;;
    --web) web=$2; shift 2 ;;
    --report) report=$2; shift 2 ;;
    --server) server=$2; shift 2 ;;
    --no-catalogue) catalogue=; shift ;;
    --ws-url) ws_url=$2; shift 2 ;;
    --server-http-base) http_base=$2; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$out" ] || { echo "usage: $0 --out DIR [--web DIR] [--ws-url URL] [--server-http-base URL]" >&2; exit 64; }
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
python3 "$here/export_web_assets.py" --assets "$game/assets" --out "$out" --pack --report "$report"

# Error reporting (docs/architecture/client-observability.md): XLQY_SENTRY_DSN
# empty = off. The release is the app version + git short sha.
version=$(node -p "require('$game/desktop/electron/package.json').version")
sha=$(git -C "$game" rev-parse --short HEAD 2>/dev/null || echo unknown)
XLQY_SENTRY_RELEASE=${XLQY_SENTRY_RELEASE:-xlqy@$version+$sha}
export XLQY_SENTRY_RELEASE
echo "== finish (wasm parts, endpoints $ws_url, _headers, reporting $([ -n "${XLQY_SENTRY_DSN:-}" ] && echo on || echo off)) + verify"
python3 "$here/web_deploy_tree.py" finish --tree "$out" --ws-url "$ws_url" --server-http-base "$http_base"

echo "== no-JSON gate"
node "$game/web-companion/scripts/no-json-gate.mjs" "$out"

echo "DONE $out (test-only pack report: $report)"
