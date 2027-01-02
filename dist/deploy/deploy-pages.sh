#!/bin/sh
# Release-machine wrapper: stage an assembled xlqy-dist site, stream it to the
# deploy host with tar over ssh, and run the two-step Pages deploy there.
# See docs/deployment.md (and ~/.config/xlqy-ops/deploy.env for operator overrides).
# Never pass Cloudflare secrets to this script; the deploy host reads them itself.
#
#   dist/deploy/deploy-pages.sh --site <assembled site> --root-pub <root.pub> \
#       [--run-id <name>] [--first-deploy] [--create-project] [--new-only] [--content-only] \
#       [--host user@deploy-host] [--remote-dir xlqy-dist-deploy] [--domain dl.example.com] [--zone example.com]
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
host=${XLQY_DEPLOY_HOST:-deploy@build-host.example.com}
remote_dir=${XLQY_DIST_REMOTE_DIR:-xlqy-dist-deploy}
domain=${XLQY_DL_DOMAIN:-dl.example.com}
zone=${XLQY_DOMAIN_ZONE:-example.com}
xlqy_dist=${XLQY_DIST:-$repo/dist/target/release/xlqy-dist}
site= run_id= previous_run= stage_flags= deploy_flags= root_pubs=

while [ $# -gt 0 ]; do
  case $1 in
    --site) site=$2; shift 2 ;;
    --root-pub) root_pubs="$root_pubs --root-pub $2"; shift 2 ;;
    --run-id) run_id=$2; shift 2 ;;
    --previous-run) previous_run=$2; shift 2 ;;
    --with-mirrors) stage_flags="$stage_flags --with-mirrors"; shift ;;
    --host) host=$2; shift 2 ;;
    --remote-dir) remote_dir=$2; shift 2 ;;
    --domain) domain=$2; shift 2 ;;
    --zone) zone=$2; shift 2 ;;
    --first-deploy) stage_flags="$stage_flags --first-deploy"; deploy_flags="$deploy_flags --first-deploy"; shift ;;
    --create-project|--new-only|--force-upload|--content-only) deploy_flags="$deploy_flags $1"; shift ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$site" ] && [ -n "$root_pubs" ] || { echo "usage: $0 --site DIR --root-pub PUB [...]" >&2; exit 64; }
[ -n "$run_id" ] || run_id=$(date -u +%Y%m%dT%H%M%SZ)

case "$run_id$previous_run" in *[!a-zA-Z0-9_.-]*) echo "invalid release name" >&2; exit 64;; esac
case "$run_id" in .|..) exit 64;; esac
case "$previous_run" in .|..) exit 64;; esac
stage_root=${XLQY_DEPLOY_STAGE:-$HOME/xlqy-dist-deploy/runs}
staged=$stage_root/$run_id
mkdir -p "$stage_root"

echo "== stage $staged"
# shellcheck disable=SC2086
python3 "$here/xlqy_pages_deploy.py" stage --site "$site" --out "$staged" \
  --live-base-url "https://$domain" --via-ssh "$host" --xlqy-dist "$xlqy_dist" $root_pubs $stage_flags

echo "== transfer to $host:$remote_dir/runs/$run_id (tar over ssh; hard links kept)"
bytes=$(du -sk "$staged" | cut -f1)
start=$(date +%s)
if [ -n "$previous_run" ]; then
  ssh "$host" "test ! -e '$remote_dir/runs/$run_id' && mkdir -p '$remote_dir/runs/$run_id'"
  rsync -aH --checksum --link-dest="../$previous_run" "$staged/" "$host:$remote_dir/runs/$run_id/"
else
  COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$staged" -cf - . |
    ssh "$host" "set -e; mkdir -p '$remote_dir/runs/$run_id'; tar -C '$remote_dir/runs/$run_id' -xf -"
fi
end=$(date +%s)
echo "   ${bytes} KiB on disk in $((end - start)) s"

echo "== deploy on $host"
[ -n "${XLQY_REMOTE_SECRETS_REGISTRY:-}" ] && deploy_flags="$deploy_flags --secrets-registry $XLQY_REMOTE_SECRETS_REGISTRY"
# shellcheck disable=SC2086
ssh "$host" "python3 '$remote_dir/runs/$run_id/xlqy_pages_deploy.py' deploy --dir '$remote_dir/runs/$run_id' --domain '$domain' --zone '$zone' $deploy_flags"
