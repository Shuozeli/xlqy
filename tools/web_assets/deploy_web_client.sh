#!/bin/sh
# Deploy the web version of the full game client to Cloudflare Pages Free
# (custom domain configurable via --domain / XLQY_PLAY_DOMAIN). See
# docs/deployment.md and docs/web-on-demand-assets.md §5.
#
#   tools/web_assets/deploy_web_client.sh [--tree <built dir> | --build <out dir>] \
#       [--new-only] [--dry-run] [--host user@deploy-host] [--remote-dir xlqy-play-deploy] \
#       [--project xlqy-pages-deploy] [--domain play.example.com] [--zone example.com] [--no-mirror]
#
# 1. --build runs tools/web_assets/build_web_client.sh (trunk release build,
#    packed export, WASM parts, _headers, no-JSON gate); --tree takes an
#    existing build. Either way the tree is verified locally again
#    (web_deploy_tree.py verify: < 20,000 files, each <= 25 MiB, no JSON,
#    packed index, production WebSocket URL).
# 2. rsync the tree (only changed files travel) and the deploy helpers to
#    <host>:<remote-dir>/, verify the tree there again.
# 3. Fallback mirrors (XLQY_WEB_MIRRORS, "<ssh host>=<url>" separated by
#    spaces, see sync_web_mirror.sh): the same tree goes from the host to each
#    mirror origin (a Caddy file server) before the Pages upload, so the new
#    page never names mirror files that are not there. A mirror that fails its
#    check stops the deploy. One mirror can also be given as
#    XLQY_WEB_MIRROR_TARGET and XLQY_WEB_MIRROR_BASE.
#    The page lists the mirrors (XLQY_WEB_MIRROR_BASES) and the backup entry
#    page (XLQY_WEB_FALLBACK_ENTRY), written by web_deploy_tree.py finish.
# 4. On the host: deploy_web_pages.py uploads with Wrangler (it skips every
#    file whose content hash the project already has, so an asset release
#    uploads only new packs), checks the domain, then live-checks over HTTPS
#    (all files, or with --new-only the changed ones + page + index) and
#    records the deployed file list for the next --new-only.
# --dry-run stops before steps 3 and 4 (no mirror or Cloudflare change).
# Cloudflare credentials never pass through this script: the host reads
# them in-process from its secrets configuration.
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
game=$(cd "$here/../.." && pwd)
host=${XLQY_DEPLOY_HOST:-deploy@build-host.example.com}
remote_dir=${XLQY_PLAY_REMOTE_DIR:-xlqy-play-deploy}
project=${XLQY_PLAY_PROJECT:-xlqy-pages-deploy}
domain=${XLQY_PLAY_DOMAIN:-play.example.com}
zone=${XLQY_DOMAIN_ZONE:-example.com}
ws_url=${XLQY_GAME_WS_URL:-wss://game.example.com/ws}
mirrors=${XLQY_WEB_MIRRORS:-}
mirror_root=${XLQY_WEB_MIRROR_ROOT:-/srv/xlqy-web}
if [ -z "$mirrors" ] && [ -n "${XLQY_WEB_MIRROR_TARGET:-}" ]; then
  mirrors=$XLQY_WEB_MIRROR_TARGET=${XLQY_WEB_MIRROR_BASE:-}
fi
tree= build= live=all dry= extra_deploy=

while [ $# -gt 0 ]; do
  case $1 in
    --tree) tree=$2; shift 2 ;;
    --build) build=$2; shift 2 ;;
    --host) host=$2; shift 2 ;;
    --remote-dir) remote_dir=$2; shift 2 ;;
    --project) project=$2; shift 2 ;;
    --domain) domain=$2; shift 2 ;;
    --zone) zone=$2; shift 2 ;;
    --new-only) live=new; shift ;;
    --dry-run) dry=--dry-run; shift ;;
    --no-mirror) mirrors=; shift ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
if [ -n "$build" ]; then
  sh "$here/build_web_client.sh" --out "$build" --ws-url "$ws_url"
  tree=$build
fi
[ -n "$tree" ] || { echo "usage: $0 --tree DIR | --build DIR [--new-only] [--dry-run]" >&2; exit 64; }
tree=$(cd "$tree" && pwd)
for mirror in $mirrors; do
  case $mirror in
    ?*=https://?*) ;;
    *) echo "bad mirror '$mirror': want <ssh host>=https://<url>" >&2; exit 64 ;;
  esac
done

echo "== [1/4] verify $tree"
python3 "$here/web_deploy_tree.py" verify --tree "$tree" --ws-url "$ws_url"

echo "== [2/4] rsync to $host:$remote_dir/tree"
ssh "$host" "mkdir -p '$remote_dir/tree'"
rsync -a --delete --checksum --info=stats1 "$tree/" "$host:$remote_dir/tree/"
rsync -a "$game/dist/deploy/xlqy_pages_deploy.py" "$game/web-companion/scripts/deploy_web_pages.py" \
  "$here/web_deploy_tree.py" "$here/sync_web_mirror.sh" "$host:$remote_dir/"
ssh "$host" "python3 '$remote_dir/web_deploy_tree.py' verify --tree '$remote_dir/tree' --ws-url '$ws_url'"

label="$(date -u +%Y%m%dT%H%M%SZ)-$(git -C "$game" rev-parse --short HEAD)"
if [ -n "$mirrors" ] && [ -z "$dry" ]; then
  for mirror in $mirrors; do
    echo "== [3/4] fallback mirror ${mirror#*=} (${mirror%%=*}:$mirror_root, release $label)"
    ssh "$host" "sh '$remote_dir/sync_web_mirror.sh' --tree '$remote_dir/tree' --target '${mirror%%=*}' \
      --root '$mirror_root' --base '${mirror#*=}' --label '$label'"
  done
else
  echo "== [3/4] fallback mirror: skipped"
fi

echo "== [4/4] Pages deploy on $host: project $project, https://$domain/ (live check: $live) $dry"
[ -n "${XLQY_REMOTE_SECRETS_REGISTRY:-}" ] && extra_deploy="--secrets-registry $XLQY_REMOTE_SECRETS_REGISTRY"
ssh "$host" "python3 '$remote_dir/deploy_web_pages.py' --tree '$remote_dir/tree' --project '$project' \
  --domain '$domain' --zone '$zone' --live-check '$live' --label 'xlqy web client $(git -C "$game" rev-parse --short HEAD)' $extra_deploy $dry"
