#!/bin/bash
# Runs as root on the game host (shipped to /tmp/xlqy-deploy by
# deploy-online.sh). Turns /opt/xlqy/staging into a release, switches
# /opt/xlqy/current to it, and rolls back if the new server does not answer.
#
#   activate.sh <full-sha> <force 0|1> <setup 0|1> [notice seconds] [drain 0|1]
#
# If anybody plays, they read in the game that the server will be updated, and
# the stop waits for the notice, 300 seconds by default; 0 stops at once
# (docs/admin-tool.md; needs --admin-socket).
set -euo pipefail

sha=$1 force=$2 setup=$3 notice=${4:-300} drain=${5:-0}
short=${sha:0:9}
cfg=/tmp/xlqy-deploy
base=/opt/xlqy
rel=$base/releases/$short

if [ "$drain" = 1 ]; then
  [ "$setup" = 0 ] && [ "$notice" = 0 ] && [ ! -e "$rel" ] || exit 64
  # Keep each receipt separate from other deployments and the config directory.
  guard=$(mktemp -d "$base/.drain.XXXXXXXX")
  install -m 600 "$cfg/drain.py" "$guard/drain.py"
  previous_revision=$(cat "$base/current/REVISION")
fi

if [ "$setup" = 1 ]; then
  echo "== setup: user, unit, env, Caddyfile"
  id xlqy >/dev/null 2>&1 || useradd --system --home-dir /var/lib/xlqy --shell /usr/sbin/nologin xlqy
  install -d -m 755 /etc/xlqy
  install -m 644 "$cfg/server.env" /etc/xlqy/server.env
  install -m 644 "$cfg/xlqy-server.service" /etc/systemd/system/xlqy-server.service
  if ! cmp -s "$cfg/Caddyfile" /etc/caddy/Caddyfile; then
    install -m 644 "$cfg/Caddyfile" /etc/caddy/Caddyfile
    caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
    systemctl reload caddy
  fi
  systemctl daemon-reload
  systemctl enable xlqy-server >/dev/null 2>&1
fi

# shellcheck disable=SC1091
. /etc/xlqy/server.env
# The save this service uses, and no other one in that folder.
db=$(systemctl show xlqy-server -p Environment --value | tr ' ' '\n' |
  sed -n 's#^XLQY_STORAGE_URL=sqlite:/*#/#p')
[ -n "$db" ] || { echo "the service names no sqlite save" >&2; exit 6; }
save=$(basename "$db")
health() { curl -fsS --max-time 3 "http://$XLQY_BIND/" 2>/dev/null | grep -q 'xlqy3 WebSocket Server'; }

# A restart saves everybody and keeps the teams, but whoever plays loses the
# connection for some seconds. Refuse while anyone is connected unless forced.
players=$(ss -Htn state established "( sport = :${XLQY_BIND##*:} )" | wc -l)
echo "== connected sockets on game port: $players"
if [ "$players" -gt 0 ] && [ "$force" != 1 ]; then
  echo "players are connected; re-run with --force to restart anyway" >&2
  exit 3
fi

echo "== release $rel"
rm -rf "$rel"
mkdir -p "$base/releases"
cp -al "$base/staging" "$rel"   # hard links; later rsyncs replace files, never edit them
echo "$sha" > "$rel/REVISION"

prev=$(readlink -f "$base/current" 2>/dev/null || true)
if [ "$players" -gt 0 ] && [ "$notice" -gt 0 ]; then
  socket=$(systemctl show xlqy-server -p ExecStart --value |
    sed -n 's/.*--admin-socket[ =]\([^ ;]*\).*/\1/p')
  # A server from before the command does not know it: it is stopped as it is.
  if [ -n "$socket" ] &&
    "$prev/server" admin --socket "$socket" restart-notice --in "$notice"; then
    sleep "$notice"
  else
    echo "== nobody was told: the running server has no restart-notice"
  fi
fi
if [ "$drain" = 1 ]; then
  python3 "$guard/drain.py" drain "$previous_revision" "${XLQY_BIND##*:}" --at "$(date +%s)"
else
  systemctl stop xlqy-server
fi

if [ -f "$db" ]; then
  mkdir -p /var/lib/xlqy/backups
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  for f in "$db" "$db-wal" "$db-shm"; do
    [ -f "$f" ] && cp -p "$f" "/var/lib/xlqy/backups/$(basename "$f").$stamp"
  done
  # keep the 20 newest backup sets
  ls -1t "/var/lib/xlqy/backups/$save".* 2>/dev/null | tail -n +21 | while read -r old; do
    rm -f "$old" "${old/$save./$save-wal.}" "${old/$save./$save-shm.}"
  done
  chown -R xlqy:xlqy /var/lib/xlqy
fi

switch_to() { ln -sfn "$1" "$base/current.new" && mv -T "$base/current.new" "$base/current"; }
if [ "$drain" = 1 ]; then
  python3 "$guard/drain.py" verify "$previous_revision" "${XLQY_BIND##*:}"
fi
switch_to "$rel"
systemctl start xlqy-server

for _ in $(seq 1 60); do
  if health; then
    echo "== healthy: $(cat "$base/current/REVISION")"
    # migrate away from the old flat layout once a release is live
    rm -rf "$base/server" "$base/data" "$base/DEPLOYED_REVISION"
    # keep current plus the 3 newest other releases
    ls -1t "$base/releases" | while read -r r; do
      [ "$base/releases/$r" = "$rel" ] || echo "$r"
    done | tail -n +4 | while read -r old; do rm -rf "${base:?}/releases/$old"; done
    exit 0
  fi
  sleep 1
done

if [ "$drain" = 1 ]; then
  systemctl stop xlqy-server
  echo "!! new release unhealthy, stopped for manual recovery" >&2
  exit 5
fi
echo "!! new release did not become healthy; last log lines:" >&2
journalctl -u xlqy-server -n 30 --no-pager >&2 || true
if [ -n "$prev" ] && [ -d "$prev" ]; then
  echo "!! rolling back to $prev" >&2
  systemctl stop xlqy-server || true
  switch_to "$prev"
  systemctl start xlqy-server
  for _ in $(seq 1 60); do health && { echo "rolled back to $(cat "$prev/REVISION" 2>/dev/null || echo "$prev")" >&2; exit 4; }; sleep 1; done
fi
exit 5
