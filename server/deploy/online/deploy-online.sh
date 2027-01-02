#!/bin/sh
# Deploy the dedicated online server from a release workstation.
# See docs/deployment.md (and ~/.config/xlqy-ops/deploy.env for operator overrides).
#
#   server/deploy/online/deploy-online.sh [--rev <git-rev>] [--force] [--drain] [--notice SECONDS | --no-notice] [--setup]
#       [--build-host user@build-host] [--target game-host] [--domain game.example.com]
#
# 1. git archive of <rev> (committed code only) -> build host ~/xlqy-nrt/src
# 2. release build on the build host (same Linux/glibc as the target)
# 3. rsync server binary + data/ from the build host to target /opt/xlqy/staging
# 4. activate.sh on the target: refuse if players are online (unless --force),
#    tell them SECONDS (300) before the stop, again one minute and ten seconds
#    before; --no-notice stops at once, for an emergency,
#    back up the SQLite save, switch /opt/xlqy/current, health check, roll back
# 5. public check of https://<domain> and the /ws upgrade
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
game=$(cd "$here/../../.." && pwd)
rev=HEAD force=0 setup=0 notice=300 drain=0
build_host=${XLQY_BUILD_HOST:-deploy@build-host.example.com}
target=${XLQY_ONLINE_TARGET:-game-host.example.com}
remote_dir=${XLQY_ONLINE_REMOTE_DIR:-xlqy-nrt}
domain=${XLQY_GAME_DOMAIN:-game.example.com}
play_origin=${XLQY_PLAY_URL:-https://play.example.com}
server_env_src=${XLQY_ONLINE_SERVER_ENV:-$here/server.env}
caddyfile_src=${XLQY_ONLINE_CADDYFILE:-$here/Caddyfile}

while [ $# -gt 0 ]; do
  case $1 in
    --rev) rev=$2; shift 2 ;;
    --drain) drain=1; shift ;;
    --force) force=1; shift ;;
    --notice) notice=$2; shift 2 ;;
    --no-notice) notice=0; shift ;;
    --setup) setup=1; shift ;;
    --build-host) build_host=$2; shift 2 ;;
    --target) target=$2; shift 2 ;;
    --domain) domain=$2; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done

if [ "$drain" = 1 ] && { [ "$setup" = 1 ] || [ "$notice" != 0 ]; }; then
  echo "--drain requires an existing service and --no-notice. Announce the maintenance window separately." >&2
  exit 64
fi
sha=$(git -C "$game" rev-parse --verify "$rev^{commit}")
short=$(echo "$sha" | cut -c1-9)
echo "== deploying $short ($(git -C "$game" log -1 --format=%s "$sha"))"
if [ -n "$(git -C "$game" status --porcelain -- server data schema build_support)" ]; then
  echo "   note: uncommitted changes under server/ data/ ... are NOT deployed"
fi

remote() { ssh -o BatchMode=yes "$build_host" "$@"; }
on_target() { remote "ssh -o BatchMode=yes $target '$1'"; }

echo "== 1/5 source -> $build_host:~/$remote_dir/src"
git -C "$game" archive --format=tar "$sha" server build_support schema data |
  remote "rm -rf ~/$remote_dir/src && mkdir -p ~/$remote_dir/src && tar -x -C ~/$remote_dir/src"

echo "== 2/5 release build on $build_host"
remote "set -e; . ~/.cargo/env; cd ~/$remote_dir/src
  export CARGO_TARGET_DIR=~/$remote_dir/target CARGO_INCREMENTAL=0
  # No build-host paths in panic and log locations (tools/release_rustflags.sh).
  export RUSTFLAGS=\"--remap-path-prefix=\$HOME=/home --remap-path-prefix=\${CARGO_HOME:-\$HOME/.cargo}=/cargo --remap-path-prefix=\${RUSTUP_HOME:-\$HOME/.rustup}=/rustup --remap-path-prefix=\$PWD=/src\"
  (cd server && cargo build --release -q -p xlqy3-server --bin server)
  ls -l ~/$remote_dir/target/release/server"

echo "== 3/5 ship to $target:/opt/xlqy/staging"
cfg_stage=$(mktemp -d)
trap 'rm -rf "$cfg_stage"' EXIT
cp "$here/drain.py" "$here/activate.sh" "$here/xlqy-server.service" "$cfg_stage/"
cp "$server_env_src" "$cfg_stage/server.env"
cp "$caddyfile_src" "$cfg_stage/Caddyfile"
COPYFILE_DISABLE=1 tar --no-xattrs -C "$cfg_stage" -c activate.sh drain.py xlqy-server.service server.env Caddyfile |
  remote "ssh -o BatchMode=yes $target 'rm -rf /tmp/xlqy-deploy && mkdir -p /tmp/xlqy-deploy /opt/xlqy/staging && tar -x -C /tmp/xlqy-deploy'"
remote "rsync -a --delete -e 'ssh -o BatchMode=yes' ~/$remote_dir/target/release/server ~/$remote_dir/src/data $target:/opt/xlqy/staging/"

echo "== 4/5 activate"
on_target "bash /tmp/xlqy-deploy/activate.sh $sha $force $setup $notice $drain"

echo "== 5/5 public check"
curl -4 -fsS --max-time 10 "https://$domain/" | grep -q 'xlqy3 WebSocket Server'
code=$(curl -4 -s -o /dev/null -w '%{http_code}' --http1.1 --max-time 5 \
  -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' \
  -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' -H "Origin: $play_origin" \
  "https://$domain/ws" || true)
[ "$code" = 101 ] || { echo "!! wss://$domain/ws upgrade returned $code" >&2; exit 1; }
echo "== done: https://$domain serves $short, wss upgrade 101"
