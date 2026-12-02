#!/bin/bash
# Wipe ALL accounts, characters and guilds on the dedicated online server
# (user decision 2026-11-18), after a full backup. Run as root ON the game
# host; this script never runs from deploy-online.sh.
#
#   sudo bash reset-online-data.sh --dry-run   # show what would happen
#   sudo bash reset-online-data.sh --yes       # do it
#
# Options:
#   --dry-run   inspect only: print counts, the backup paths and every step;
#               nothing is stopped, copied or removed
#   --yes       required for a real run (no interactive prompt)
#   --force     also reset while players are connected
#
# State of the online server (server/deploy/online/xlqy-server.service):
# everything durable lives in ONE SQLite file, XLQY_STORAGE_URL=
# sqlite:/var/lib/xlqy/save.sqlite3, plus its WAL/SHM side files. Its tables
# are accounts, characters, active_names, restore_commands, guild_registry
# (the 帮派 registry), reward_ledger and resume_tokens. There is no other
# store on this host;
# the script refuses to continue if the unit's storage URL is anything else
# (a unit installed before the rename names it with the deprecated alias
# XLQY_REDIS_URL, which is read too). On start the server recreates an
# empty schema (`db::init_schema`, user_version 2) when the file is absent.
#
# Steps: 1 preflight, 2 stop xlqy-server, 3 back up save.sqlite3(+wal,+shm)
# to /var/lib/xlqy/backups/<name>.reset-<UTC stamp> and verify the copies,
# 4 remove the live files, 5 start xlqy-server, 6 verify health and an empty
# schema. Restore: stop the service, copy the three backup files back to
# their original names, chown xlqy:xlqy, start the service.
set -euo pipefail

dry_run=0 yes=0 force=0
for arg in "$@"; do
  case $arg in
    --dry-run) dry_run=1 ;;
    --yes) yes=1 ;;
    --force) force=1 ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    *) echo "unknown argument: $arg" >&2; exit 64 ;;
  esac
done

service=xlqy-server
state=/var/lib/xlqy
db=$state/save.sqlite3
backups=$state/backups
stamp=$(date -u +%Y%m%dT%H%M%SZ)
expected_url="sqlite:$db"

say() { echo "== $*"; }
run() {
  if [ "$dry_run" = 1 ]; then echo "   [dry-run] $*"; else "$@"; fi
}
have_sql() { command -v sqlite3 >/dev/null 2>&1 || command -v python3 >/dev/null 2>&1; }
sql() {
  # sql <file> <statement>: run one statement (sqlite3 CLI, else python3)
  if command -v sqlite3 >/dev/null 2>&1; then
    sqlite3 "$1" "$2"
  else
    python3 -c 'import sqlite3,sys
c = sqlite3.connect(sys.argv[1])
for row in c.execute(sys.argv[2]): print("|".join(str(v) for v in row))' "$1" "$2"
  fi
}
query() {
  # query <sql> against the live save, read-only; prints "?" when unavailable
  if have_sql && [ -f "$db" ]; then
    sql "file:$db?mode=ro" "$1" 2>/dev/null || echo "?"
  else
    echo "?"
  fi
}
count() { query "SELECT COUNT(*) FROM $1;"; }
# The running server may mirror an empty registry row, so count guilds.
guilds() {
  query "SELECT COALESCE(SUM((SELECT COUNT(*) FROM json_each(data, '\$.registry.guilds'))), 0) FROM guild_registry;"
}

if [ "$dry_run" = 0 ] && [ "$yes" = 0 ]; then
  echo "refusing a real reset without --yes (try --dry-run first)" >&2
  exit 64
fi
if [ "$(id -u)" != 0 ]; then
  echo "run as root on the game host" >&2
  exit 77
fi

say "1/6 preflight"
unit_env=$(systemctl show -p Environment --value "$service" | tr ' ' '\n')
storage_url=$(sed -n 's/^XLQY_STORAGE_URL=//p' <<<"$unit_env")
# A unit installed before the rename still uses the deprecated alias.
[ -n "$storage_url" ] || storage_url=$(sed -n 's/^XLQY_REDIS_URL=//p' <<<"$unit_env")
echo "   storage: ${storage_url:-<unset>}"
if [ "$storage_url" != "$expected_url" ]; then
  echo "unexpected storage URL; this script only resets $expected_url" >&2
  exit 65
fi
# shellcheck disable=SC1091
. /etc/xlqy/server.env
health() { curl -fsS --max-time 3 "http://$XLQY_BIND/" 2>/dev/null | grep -q 'xlqy3 WebSocket Server'; }
players=$(ss -Htn state established "( sport = :${XLQY_BIND##*:} )" | wc -l)
echo "   connected sockets on game port: $players"
if [ "$players" -gt 0 ] && [ "$force" != 1 ]; then
  echo "players are connected; re-run with --force to reset anyway" >&2
  exit 3
fi
for table in accounts characters active_names; do
  echo "   $table rows: $(count "$table")"
done
echo "   guilds: $(guilds)"
files=()
for f in "$db" "$db-wal" "$db-shm"; do
  if [ -f "$f" ]; then files+=("$f"); fi
done
if [ "${#files[@]}" = 0 ]; then
  echo "   no save file at $db (already empty)"
fi
for f in "${files[@]}"; do
  echo "   $f -> $backups/$(basename "$f").reset-$stamp ($(stat -c %s "$f") bytes)"
done
avail=$(df -P --block-size=1 "$state" | awk 'NR == 2 { print $4 }')
need=0
for f in "${files[@]}"; do need=$((need + $(stat -c %s "$f"))); done
echo "   backup needs $need bytes, $avail free"
if [ "$need" -ge "$avail" ]; then
  echo "not enough space for the backup" >&2
  exit 75
fi

say "2/6 stop $service"
run systemctl stop "$service"

say "3/6 back up"
run install -d -o xlqy -g xlqy -m 750 "$backups"
for f in "${files[@]}"; do
  target="$backups/$(basename "$f").reset-$stamp"
  run cp -p "$f" "$target"
  if [ "$dry_run" = 0 ]; then
    cmp -s "$f" "$target" || { echo "backup of $f does not match; nothing removed" >&2; systemctl start "$service"; exit 74; }
    sha256sum "$target"
  fi
done
if [ "$dry_run" = 0 ] && have_sql && [ -f "$backups/save.sqlite3.reset-$stamp" ]; then
  # Open a scratch copy so the check never rewrites the backup itself.
  check=$(mktemp -d)
  cp -p "$backups"/save.sqlite3*.reset-"$stamp" "$check"/
  for f in "$check"/*.reset-"$stamp"; do mv "$f" "${f%.reset-$stamp}"; done
  echo "   backup integrity: $(sql "$check/save.sqlite3" 'PRAGMA integrity_check;')"
  echo "   backup characters: $(sql "$check/save.sqlite3" 'SELECT COUNT(*) FROM characters;')"
  rm -rf "$check"
fi

say "4/6 remove live save files"
for f in "${files[@]}"; do run rm -f "$f"; done
run chown xlqy:xlqy "$state"

say "5/6 start $service (recreates the empty schema)"
run systemctl start "$service"

say "6/6 verify"
if [ "$dry_run" = 1 ]; then
  echo "   [dry-run] wait for http://$XLQY_BIND/ and check an empty schema"
  echo "== dry run complete; nothing changed"
  exit 0
fi
for _ in $(seq 1 60); do
  if health; then break; fi
  sleep 1
done
health || { echo "!! server did not become healthy; journalctl -u $service" >&2; exit 5; }
echo "   healthy"
if have_sql; then
  for _ in $(seq 1 10); do [ -f "$db" ] && break; sleep 1; done
  echo "   user_version: $(query 'PRAGMA user_version;')"
  for table in accounts characters active_names; do
    rows=$(count "$table")
    echo "   $table rows: $rows"
    [ "$rows" = 0 ] || { echo "!! $table is not empty" >&2; exit 6; }
  done
  rows=$(guilds)
  echo "   guilds: $rows"
  [ "$rows" = 0 ] || { echo "!! the guild registry is not empty" >&2; exit 6; }
else
  echo "   neither sqlite3 nor python3 installed; schema check skipped (server health passed)"
fi
echo "== reset complete; backups: $backups/*.reset-$stamp"
