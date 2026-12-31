#!/bin/sh
# Wrapper: build the website, gate it, stream it to the deploy host with tar
# over ssh and run the Pages deploy there. See docs/deployment.md.
# Never pass Cloudflare secrets to this script; the deploy host reads them.
#
#   sh site/deploy/deploy-site.sh [--create-project] [--run-id NAME] [--host user@deploy-host]
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
host=${XLQY_DEPLOY_HOST:-deploy@build-host.example.com}
remote_dir=${XLQY_SITE_REMOTE_DIR:-xlqy-site-deploy}
domain=${XLQY_SITE_DOMAIN:-xlqy.example.com}
zone=${XLQY_DOMAIN_ZONE:-example.com}
dl_domain=${XLQY_DL_DOMAIN:-dl.example.com}
run_id= flags=
while [ $# -gt 0 ]; do
  case $1 in
    --create-project) flags="$flags $1"; shift ;;
    --run-id) run_id=$2; shift 2 ;;
    --host) host=$2; shift 2 ;;
    --domain) domain=$2; shift 2 ;;
    --zone) zone=$2; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$run_id" ] || run_id=$(date -u +%Y%m%dT%H%M%SZ)

[ -f "$repo/app-icon/out/web/logo.png" ] || { echo "no app icon: make it with tools/app_icon/make.py" >&2; exit 1; }

echo "== build"
(cd "$repo" && uv run python site/build.py)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R "$repo/site/dist" "$stage/tree"
cp "$here/site_pages_deploy.py" "$repo/dist/deploy/xlqy_pages_deploy.py" "$stage/"

echo "== local gate"
XLQY_DL_DOMAIN="$dl_domain" python3 "$stage/site_pages_deploy.py" gate --tree "$stage/tree"

echo "== transfer to $host:$remote_dir/runs/$run_id"
COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$stage" -cf - . |
  ssh "$host" "set -e; mkdir -p '$remote_dir/runs/$run_id'; tar -C '$remote_dir/runs/$run_id' -xf -"

echo "== deploy on $host"
[ -n "${XLQY_REMOTE_SECRETS_REGISTRY:-}" ] && flags="$flags --secrets-registry $XLQY_REMOTE_SECRETS_REGISTRY"
# shellcheck disable=SC2086
ssh "$host" "cd '$remote_dir/runs/$run_id' && XLQY_DL_DOMAIN='$dl_domain' python3 site_pages_deploy.py deploy --tree tree --domain '$domain' --zone '$zone' --label '$run_id' $flags"
