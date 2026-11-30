#!/bin/bash
# Windows x64 half of the Phase 2 E2E, orchestrated from the Mac: the Mac
# publishes windows-x64 sites (throwaway keys) served by serve-lib over
# Tailscale; the Windows host runs xlqy-launcher-cli via win_steps.ps1.
#
#   launcher/e2e/run_e2e_windows.sh <mac work dir> <base URL serving <work>/site> <ssh host> <win dir>
#
# <win dir> must hold bin\xlqy-launcher-cli.exe (built with the same
# XLQY_LAUNCHER_ROOT_KEYS) and win_steps.ps1. Payload: a stand-in game
# (app/XLQY/game.cmd echoing its arguments) + real content/data and two
# asset folders from this repository.
set -u
E="$1"; BASE="$2"; HOST="$3"; WDIR="$4"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$REPO/dist/target/release/xlqy-dist"
STORE="$E/store"; SITE="$E/site"; LOG="$E/logs"; KEY="$E/keys/release.key"
mkdir -p "$LOG"
pass=0; fail=0
ok()  { echo "PASS: $*"; pass=$((pass+1)); }
bad() { echo "FAIL: $*"; fail=$((fail+1)); }
kv()  { grep "^$1=" "$2" | head -1 | cut -d= -f2- | tr -d '\r'; }
check() { if [ "$2" = "$3" ]; then ok "$1 ($2)"; else bad "$1: got '$2', want '$3'"; fi; }
[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
SSH_USER="${XLQY_WIN_TEST_USER:-$USER}"
win() { # win <step> [base] > log
  if [ -n "${XLQY_WIN_SSH_PASS:-}" ]; then
    SSHPASS="$XLQY_WIN_SSH_PASS" sshpass -e ssh -o ConnectTimeout=15 "$SSH_USER@$HOST" \
      "powershell -NoProfile -ExecutionPolicy Bypass -File $WDIR\\win_steps.ps1 -Step $1 -Base \"${2:-$BASE}\" -Dir $WDIR" 2>&1 | tr -d '\r'
  else
    ssh -o BatchMode=yes -o ConnectTimeout=15 "$SSH_USER@$HOST" \
      "powershell -NoProfile -ExecutionPolicy Bypass -File $WDIR\\win_steps.ps1 -Step $1 -Base \"${2:-$BASE}\" -Dir $WDIR" 2>&1 | tr -d '\r'
  fi
}
publish() { # publish <seq> <pkg>
  local seq="$1" pkg="$2"
  "$DIST" build --store "$STORE" --product game --platform windows-x64 --version "0.2.$seq" \
    --build-seq "$seq" --input "app=$pkg/app" --input "content=$pkg/content" \
    --launch app/XLQY/game.cmd --created-unix 1763200000 \
    $( [ "$seq" -gt 1 ] && echo --previous "$(ls "$STORE"/manifests/*.xsg | head -1)" ) > "$LOG/build$seq.txt" 2>&1 \
    || { bad "build $seq"; cat "$LOG/build$seq.txt"; exit 1; }
  "$DIST" sign --store "$STORE" --key "$KEY" "$STORE"/pending/*-"$seq".xrm > /dev/null
  [ -f "$STORE/keys.xsg" ] || "$DIST" keyset --store "$STORE" --root-key "$E/keys/root.key" \
    --release-pub "$KEY.pub" --version 1 > /dev/null
  "$DIST" channel --store "$STORE" --channel beta --set "game/windows-x64=$seq" --key "$KEY" > /dev/null
  rm -rf "$SITE.new"; "$DIST" assemble --store "$STORE" --out "$SITE.new" > /dev/null
  rm -rf "$SITE.old"; [ -d "$SITE" ] && mv "$SITE" "$SITE.old"; mv "$SITE.new" "$SITE"; rm -rf "$SITE.old"
  "$DIST" verify --site "$SITE" --root-pub "$E/keys/root.key.pub" > /dev/null 2>&1 && ok "win site v$seq verifies" || bad "verify v$seq"
}
mkpkg() { # mkpkg <dir> <variant>
  local d="$1"; rm -rf "$d"; mkdir -p "$d/app/XLQY" "$d/content/assets"
  printf '@echo off\r\necho args=%%*> "%%XLQY_TEST_OUT%%"\r\necho env=%%XLQY_CONTENT_DIR%%>> "%%XLQY_TEST_OUT%%"\r\necho cwd=%%CD%%>> "%%XLQY_TEST_OUT%%"\r\n' > "$d/app/XLQY/game.cmd"
  cp -c -R "$REPO/data" "$d/content/data"
  cp -c -R "$REPO/assets/pets" "$REPO/assets/ui" "$d/content/assets/"
  if [ "$2" = 2 ]; then
    find "$d/content/assets/pets" -name '*.png' | sort | head -25 | while read -r f; do printf 'v2' >> "$f"; done
    printf '\n' >> "$d/content/data/tasks/task_ir.json"
  fi
}

rm -rf "$STORE" "$SITE"
mkpkg "$E/wpkg1" 1; publish 1 "$E/wpkg1"
win fresh > "$LOG/w-fresh.txt"; cat "$LOG/w-fresh.txt"
killed=$(kv killed_with "$LOG/w-fresh.txt")
check "win resume reuses finished blobs" "$(kv blobs_from_cache "$LOG/w-fresh.txt")" "$killed"
check "win fetches before kill == finished" "$(kv fetched_before "$LOG/w-fresh.txt")" "$killed"
check "win no blob fetched twice" "$(kv dup_fetches "$LOG/w-fresh.txt")" 0
check "win full verify" "$(grep '^bad=' "$LOG/w-fresh.txt" | cut -d= -f2)" 0
check "win reuse method (fresh)" "$(kv files_reused "$LOG/w-fresh.txt")" 0
win launch > "$LOG/w-launch.txt"; cat "$LOG/w-launch.txt"
grep -q 'args=--e2e --xlqy-content=.*game\\versions\\1\\content\|args=.*--xlqy-content=.*versions\\1\\content' "$LOG/w-launch.txt" \
  && ok "win launch passes --xlqy-content" || bad "win launch args"
grep -q 'env=.*versions\\1\\content' "$LOG/w-launch.txt" && ok "win XLQY_CONTENT_DIR" || bad "win env"

mkpkg "$E/wpkg2" 2; publish 2 "$E/wpkg2"
grep -E 'blobs .* new' "$LOG/build2.txt"
v1m=$(ls -t "$STORE"/manifests/*.xsg | tail -1)
victim=$(find "$SITE/v1/blobs" -name '*.xblob' -newer "$v1m" | head -1)
cp "$victim" "$E/wvictim.bak"; rm "$victim"; cp "$E/wvictim.bak" "$victim"
printf '\xff' | dd of="$victim" bs=1 seek=100 conv=notrunc 2>/dev/null
win install > "$LOG/w-tamper.txt"; check "win tampered blob rejected" "$(kv rc "$LOG/w-tamper.txt")" 12
win status > "$LOG/w-status-tamper.txt"; check "win current unchanged" "$(kv current "$LOG/w-status-tamper.txt")" 1
cp "$E/wvictim.bak" "$victim.fixed"; mv "$victim.fixed" "$victim"
for point in before-rename after-rename; do
  win fault "$BASE|$point" > "$LOG/w-$point.txt"
  check "win $point exit" "$(kv rc "$LOG/w-$point.txt")" 86
  check "win $point recovery" "$(kv recovered "$LOG/w-$point.txt")" "RolledBack(2)"
  check "win $point consistent" "$(grep '^current=' "$LOG/w-$point.txt" | tail -1 | cut -d= -f2)" 1
done
win fault "$BASE|after-commit" > "$LOG/w-after-commit.txt"
check "win after-commit recovery" "$(kv recovered "$LOG/w-after-commit.txt")" "FinishedCommitted(2)"
win status > "$LOG/w-status2.txt"; cat "$LOG/w-status2.txt"
check "win v2 current" "$(kv current "$LOG/w-status2.txt"),$(kv previous "$LOG/w-status2.txt")" "2,1"
check "win full verify v2" "$(kv bad "$LOG/w-status2.txt")" 0
win offline > "$LOG/w-offline.txt"; cat "$LOG/w-offline.txt"
check "win check offline -> network" "$(kv offline_check_rc "$LOG/w-offline.txt")" 10
grep -q 'env=.*versions\\2\\content' "$LOG/w-offline.txt" && ok "win offline launch v2" || bad "win offline launch"
echo "WIN E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
