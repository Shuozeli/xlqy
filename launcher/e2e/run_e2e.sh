#!/bin/bash
# Phase 2 launcher acceptance E2E (docs/installer-launcher-design.md §8),
# headless: no desktop control, no screenshots.
#
#   launcher/e2e/run_e2e.sh <work dir> <base URL serving <work dir>/site> <app-only pkg dir>
#
# <pkg dir> is `node desktop/electron/package.js --app-only --out <pkg>` output
# (app/XLQY.app + content/). Needs: dist/target/release/xlqy-dist, and
# launcher/target/release/xlqy-launcher{,-cli} built with
# XLQY_LAUNCHER_ROOT_KEYS=<work>/keys/root.key.pub (throwaway keys from
# `xlqy-dist keygen`). Steps:
#   1 publish v1 -> 2 fresh install killed mid-download -> resume (no blob
#   fetched twice) -> 3 launch the real game from the install (hidden window,
#   map loads from the external content dir; running detection) -> 4 publish
#   v2 incrementally with one tampered blob -> rejected, current unchanged ->
#   5 kill at before-rename / after-rename / after-commit -> recovery is
#   consistent; only new blobs downloaded -> 6 offline launch of v2.
set -u
E="$1"; BASE="$2"; PKG="$3"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$REPO/dist/target/release/xlqy-dist"
CLI="$REPO/launcher/target/release/xlqy-launcher-cli"
GUI="$REPO/launcher/target/release/xlqy-launcher"
ROOT="$E/game"; STORE="$E/store"; SITE="$E/site"; LOG="$E/logs"
KEY="$E/keys/release.key"
mkdir -p "$LOG"
pass=0; fail=0
ok()  { echo "PASS: $*"; pass=$((pass+1)); }
bad() { echo "FAIL: $*"; fail=$((fail+1)); }
kv()  { grep "^$1=" "$2" | head -1 | cut -d= -f2-; }
check() { if [ "$2" = "$3" ]; then ok "$1 ($2)"; else bad "$1: got '$2', want '$3'"; fi; }
cli() { "$CLI" "$@" --root "$ROOT"; }
net() { echo --base-url "$BASE" --channel beta; }
fetched_lines() { grep -c '^[0-9]* fetched ' "$ROOT/logs/launcher.log" 2>/dev/null || echo 0; }

publish() { # publish <seq> <pkg> [previous manifest]
  local seq="$1" pkg="$2" prev="${3:-}"
  "$DIST" build --store "$STORE" --product game --platform macos-arm64 --version "0.2.$seq" \
    --build-seq "$seq" --input "app=$pkg/app" --input "content=$pkg/content" \
    --launch app/XLQY.app/Contents/MacOS/XLQY ${prev:+--previous "$prev"} --created-unix 1763200000 \
    > "$LOG/build$seq.txt" 2>&1 || { bad "build $seq"; tail "$LOG/build$seq.txt"; exit 1; }
  "$DIST" sign --store "$STORE" --key "$KEY" "$STORE"/pending/*-"$seq".xrm > "$LOG/sign$seq.txt" 2>&1 \
    || { bad "sign $seq"; cat "$LOG/sign$seq.txt"; exit 1; }
  [ -f "$STORE/keys.xsg" ] || "$DIST" keyset --store "$STORE" --root-key "$E/keys/root.key" \
    --release-pub "$KEY.pub" --version 1 > /dev/null
  "$DIST" channel --store "$STORE" --channel beta --set "game/macos-arm64=$seq" --key "$KEY" > /dev/null
  rm -rf "$SITE.new" && "$DIST" assemble --store "$STORE" --out "$SITE.new" > "$LOG/assemble$seq.txt"
  # "Deploy": swap the served directory contents in one step.
  rm -rf "$SITE.old"; [ -d "$SITE" ] && mv "$SITE" "$SITE.old"; mv "$SITE.new" "$SITE"; rm -rf "$SITE.old"
  "$DIST" verify --site "$SITE" --root-pub "$E/keys/root.key.pub" > "$LOG/verify$seq.txt" 2>&1 \
    && ok "site v$seq verifies" || bad "site v$seq verify"
}

# ---------- 1. publish v1 ----------
rm -rf "$STORE" "$SITE" "$ROOT"
t0=$(date +%s); publish 1 "$PKG"; echo "publish v1: $(( $(date +%s) - t0 )) s"
curl -fsS -o /dev/null -w 'keys.xsg http %{http_code} %{content_type}\n' "${BASE%/}/v1/keys.xsg?n=1" \
  || bad "site not reachable at $BASE"

# ---------- 2. fresh install, SIGKILL mid-download, resume ----------
"$CLI" install --root "$ROOT" $(net) --limit-rate 150000000 > "$LOG/install1-killed.txt" 2>&1 &
ipid=$!
for _ in $(seq 1 120); do
  n=$(ls "$ROOT/staging/blobs" 2>/dev/null | grep -c '\.xblob$'); [ "$n" -ge 40 ] && break; sleep 0.25
done
kill -9 "$ipid"; wait "$ipid" 2>/dev/null
done_before=$(ls "$ROOT/staging/blobs" | grep -c '\.xblob$')
fetched_before=$(fetched_lines)
echo "killed mid-download: $done_before finished blobs, $(ls "$ROOT/staging/blobs" | grep -c '\.part$') partial"
cli status > "$LOG/status-killed.txt"; check "current after kill" "$(kv current "$LOG/status-killed.txt")" none
t0=$(date +%s)
cli install $(net) > "$LOG/install1.txt" 2> "$LOG/install1.err"; rc=$?
echo "resume install: $(( $(date +%s) - t0 )) s"; cat "$LOG/install1.txt"
check "resume install exit" "$rc" 0
check "resume reuses finished blobs" "$(kv blobs_from_cache "$LOG/install1.txt")" "$done_before"
needed=$(kv blobs_needed "$LOG/install1.txt")
check "resume fetches only the rest" "$(kv blobs_fetched "$LOG/install1.txt")" "$((needed - done_before))"
dups=$(grep '^[0-9]* fetched ' "$ROOT/logs/launcher.log" | awk '{print $3}' | sort | uniq -d | wc -l | tr -d ' ')
check "no blob fetched twice across kill+resume" "$dups" 0
check "fetches before kill == finished blobs" "$fetched_before" "$done_before"
cli status > "$LOG/status1.txt"; check "current after install" "$(kv current "$LOG/status1.txt")" 1
t0=$(date +%s); cli verify > "$LOG/verify-tree1.txt"; check "full verify v1" "$(kv bad "$LOG/verify-tree1.txt")" 0
echo "full verify: $(( $(date +%s) - t0 )) s, $(kv entries "$LOG/verify-tree1.txt") entries"

# ---------- 3. launch the real game (hidden window) + running detection ----------
CONTENT="$ROOT/versions/1/content"
XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_SAVE_DIR="$E/save" XLQY_TEST_ACCOUNT=launchere2e \
  XLQY_TEST_PASSWORD=e2e-pass XLQY_TEST_CHAR="云游侠" \
  "$CLI" launch --root "$ROOT" > "$LOG/game1.log" 2>&1
gpid=$(kv pid "$LOG/game1.log")
check "launch passes external content" "$(kv content_dir "$LOG/game1.log")" "$CONTENT"
for _ in $(seq 1 60); do grep -q '\[map\] .*loaded' "$LOG/game1.log" && break; sleep 2; done
if grep -q '\[map\] .*loaded' "$LOG/game1.log"; then ok "real game entered the map"; else bad "game map not loaded"; tail -20 "$LOG/game1.log"; fi
grep -q "\[shell\] content: $CONTENT " "$LOG/game1.log" && ok "game shell uses installed content" || bad "game shell content line"
cli status > "$LOG/status-running.txt"; check "running detected" "$(kv running "$LOG/status-running.txt")" "[1]"
"$CLI" launch --root "$ROOT" > /dev/null 2>&1; check "second launch refused (game-running)" "$?" 15
kill -TERM "$gpid"; for _ in $(seq 1 30); do kill -0 "$gpid" 2>/dev/null || break; sleep 1; done
cli status > "$LOG/status-after-game.txt"; check "running cleared after exit" "$(kv running "$LOG/status-after-game.txt")" "[]"

# ---------- 4. publish v2 incrementally; tampered blob rejected ----------
PKG2="$E/pkg2"
if [ ! -d "$PKG2" ]; then
  cp -c -R "$PKG" "$PKG2"
  find "$PKG2/content/assets/enemies/sheets" -name '*.png' | sort | head -40 | while read -r f; do
    printf 'xlqy-e2e-v2' >> "$f"; done
  printf '\n' >> "$PKG2/content/data/tasks/task_ir.json"
  echo "v2 marker" > "$PKG2/content/data/e2e-v2.txt"
fi
v1m=$(ls "$STORE"/manifests/*.xsg | head -1)
publish 2 "$PKG2" "$v1m"
grep -E 'blobs|new' "$LOG/build2.txt" | head -5
new_list="$LOG/new-blobs.txt"
# New blobs = site blobs not fetched for v1.
grep '^[0-9]* fetched ' "$ROOT/logs/launcher.log" | awk '{print $3}' | sort -u > "$LOG/blobs-v1.txt"
find "$SITE/v1/blobs" -name '*.xblob' | sed 's#.*/##; s#\.xblob##' | sort > "$LOG/site-blobs.txt"
comm -23 "$LOG/site-blobs.txt" "$LOG/blobs-v1.txt" > "$new_list"
new_count=$(wc -l < "$new_list" | tr -d ' ')
new_bytes=$(while read -r h; do stat -f %z "$SITE/v1/blobs/${h:0:2}/$h.xblob"; done < "$new_list" | awk '{s+=$1} END {print s+0}')
echo "v2 new blobs: $new_count ($new_bytes bytes)"
victim="$SITE/v1/blobs/$(head -1 "$new_list" | cut -c1-2)/$(head -1 "$new_list").xblob"
cp "$victim" "$E/victim.bak"; rm "$victim"; cp "$E/victim.bak" "$victim"
printf '\xff' | dd of="$victim" bs=1 seek=100 conv=notrunc 2>/dev/null
lines0=$(fetched_lines)
cli install $(net) --retries 2 --backoff-ms 50 > "$LOG/install2-tampered.txt" 2> "$LOG/install2-tampered.err"
check "tampered blob install exit (integrity)" "$?" 12
grep -o 'error=[^（]*' "$LOG/install2-tampered.err" | head -1
cli status > "$LOG/status-tampered.txt"
check "current unchanged after tamper" "$(kv current "$LOG/status-tampered.txt")" 1
check "no open transaction after tamper" "$(kv open_transaction "$LOG/status-tampered.txt")" none
check "no v2 dir after tamper" "$(kv version_dirs "$LOG/status-tampered.txt")" 1
cp "$E/victim.bak" "$victim.fixed" && mv "$victim.fixed" "$victim"

# ---------- 5. kill around the commit point ----------
for point in before-rename after-rename; do
  XLQY_LAUNCHER_FAULT=$point cli install $(net) > "$LOG/install2-$point.txt" 2>&1
  check "fault $point exit" "$?" 86
  cli status > "$LOG/status-$point.txt"
  check "$point: current still 1" "$(kv current "$LOG/status-$point.txt")" 1
  check "$point: transaction open" "$(kv open_transaction "$LOG/status-$point.txt")" 2
  cli recover > "$LOG/recover-$point.txt"; check "$point: recovery" "$(kv recovered "$LOG/recover-$point.txt")" "RolledBack(2)"
  cli status > "$LOG/status-$point-rec.txt"
  check "$point: consistent v1 after recovery" "$(kv current "$LOG/status-$point-rec.txt"),$(kv version_dirs "$LOG/status-$point-rec.txt")" "1,1"
done
XLQY_LAUNCHER_FAULT=after-commit cli install $(net) > "$LOG/install2-after-commit.txt" 2>&1
check "fault after-commit exit" "$?" 86
cli status > "$LOG/status-after-commit.txt"
check "after-commit: current is 2" "$(kv current "$LOG/status-after-commit.txt")" 2
cli recover > "$LOG/recover-after-commit.txt"
check "after-commit: recovery" "$(kv recovered "$LOG/recover-after-commit.txt")" "FinishedCommitted(2)"
cli status > "$LOG/status2.txt"
check "v2 current, v1 kept as previous" "$(kv current "$LOG/status2.txt"),$(kv previous "$LOG/status2.txt"),$(kv version_dirs "$LOG/status2.txt")" "2,1,1,2"
cli verify > "$LOG/verify-tree2.txt"; check "full verify v2" "$(kv bad "$LOG/verify-tree2.txt")" 0
grep '^[0-9]* fetched ' "$ROOT/logs/launcher.log" | tail -n +$((lines0 + 1)) | awk '{print $3}' | sort > "$LOG/fetched-v2.txt"
check "v2 phase fetched each blob at most once" "$(uniq -d "$LOG/fetched-v2.txt" | wc -l | tr -d ' ')" 0
check "v2 phase fetched only new blobs" "$(comm -23 "$LOG/fetched-v2.txt" "$new_list" | wc -l | tr -d ' ')" 0
v2_bytes=$(grep '^[0-9]* fetched ' "$ROOT/logs/launcher.log" | tail -n +$((lines0 + 1)) | awk '{s+=$4} END {print s+0}')
echo "v2 downloaded $v2_bytes bytes (new blobs total $new_bytes)"
[ "$v2_bytes" -le "$new_bytes" ] && ok "incremental bytes <= new blob bytes" || bad "incremental bytes $v2_bytes > $new_bytes"
cli install $(net) > "$LOG/install2-again.txt"; check "re-install is up to date" "$(kv up_to_date "$LOG/install2-again.txt")" true

# ---------- 6. offline launch ----------
"$CLI" check --root "$ROOT" --base-url "http://127.0.0.1:9/" --channel beta > /dev/null 2>&1
check "check fails offline (network)" "$?" 10
XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_SAVE_DIR="$E/save" XLQY_TEST_ACCOUNT=launchere2e \
  XLQY_TEST_PASSWORD=e2e-pass XLQY_TEST_CHAR="云游侠" \
  "$CLI" launch --root "$ROOT" > "$LOG/game2.log" 2>&1
gpid=$(kv pid "$LOG/game2.log"); check "offline launch v2" "$(kv build_seq "$LOG/game2.log")" 2
for _ in $(seq 1 60); do grep -q '\[map\] .*loaded' "$LOG/game2.log" && break; sleep 2; done
grep -q '\[map\] .*loaded' "$LOG/game2.log" && ok "offline v2 game entered the map" || { bad "offline v2 map"; tail -20 "$LOG/game2.log"; }
kill -TERM "$gpid"; for _ in $(seq 1 30); do kill -0 "$gpid" 2>/dev/null || break; sleep 1; done

# ---------- UI self-test against this install (hidden window) ----------
printf 'format=xlqy-launcher-settings-1\ninstall_dir=%s\nchannel=beta\nbase_url=%s\nconcurrency=6\n' "$ROOT" "$BASE" > "$E/ui-settings.txt"
"$GUI" --selftest "$E/ui" --settings "$E/ui-settings.txt" > "$LOG/ui-selftest.txt" 2>&1
check "UI selftest" "$?" 0
grep -E '^ui-|RESULT' "$E/ui/report.txt"

du -sh "$ROOT/versions/1" "$ROOT/versions/2" 2>/dev/null
echo "E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
