#!/bin/bash
# Runs as root on the game host (shipped to /tmp/xlqy-deploy by
# deploy-online.sh). Turns /opt/xlqy/staging into a release, switches
# /opt/xlqy/current to it, and rolls back if the new server does not answer.
#
#   activate.sh <full-sha> <force 0|1> <setup 0|1>
set -euo pipefail

sha=$1 force=$2 setup=$3
short=${sha:0:9}
cfg=/tmp/xlqy-deploy
base=/opt/xlqy
rel=$base/releases/$short
db=/var/lib/xlqy/save.sqlite3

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
health() { curl -fsS --max-time 3 "http://$XLQY_BIND/" 2>/dev/null | grep -q 'xlqy3 WebSocket Server'; }

# The dedicated server has no graceful shutdown: a restart drops live
# sessions. Refuse while anyone is connected unless forced.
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
systemctl stop xlqy-server || true

if [ -f "$db" ]; then
  mkdir -p /var/lib/xlqy/backups
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  for f in "$db" "$db-wal" "$db-shm"; do
    [ -f "$f" ] && cp -p "$f" "/var/lib/xlqy/backups/$(basename "$f").$stamp"
  done
  # keep the 20 newest backup sets
  ls -1t /var/lib/xlqy/backups/save.sqlite3.* 2>/dev/null | tail -n +21 | while read -r old; do
    rm -f "$old" "${old/save.sqlite3./save.sqlite3-wal.}" "${old/save.sqlite3./save.sqlite3-shm.}"
  done
  chown -R xlqy:xlqy /var/lib/xlqy
fi

switch_to() { ln -sfn "$1" "$base/current.new" && mv -T "$base/current.new" "$base/current"; }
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
