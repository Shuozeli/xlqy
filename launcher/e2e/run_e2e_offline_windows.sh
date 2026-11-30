#!/bin/bash
# Offline bundle (完整版) E2E on Windows x64, orchestrated from the Mac
# (docs/offline-bundle.md). The Mac publishes a small windows-x64 game +
# launcher (throwaway keys) into <work>/www/site (served by serve-lib over
# Tailscale), builds the Windows bundle zip with make-offline-bundle.sh and
# copies it to the host; win_offline_steps.ps1 runs each step over SSH
# (key auth only, CLI only, no desktop control).
#
#   launcher/e2e/run_e2e_offline_windows.sh <work> <base URL serving <work>/www/site> <ssh host> <launcher dir>
#
# <launcher dir>/XLQY Launcher.exe: built on Windows with
#   XLQY_LAUNCHER_ROOT_KEYS=<work>/keys/root.key.pub XLQY_LAUNCHER_BUILD_SEQ=1.
#   1 publish + bundle -> 2 Setup (MOTW) with the origin unreachable installs
#   launcher + game from the payload -> 3 a bundle with one corrupt blob fetches
#   that blob only -> 4 game 2 with one changed file: one blob -> 5 cleanup
#   (uninstall, HKCU uninstall key restored, work dirs removed).
set -u
E="$1"; BASE="$2"; HOST="$3"; LAUNCHERS="$4"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
LOG="$E/logs"; mkdir -p "$LOG"
. "$(dirname "$0")/p3_lib.sh"
P=windows-x64; LEXE="XLQY Launcher.exe"; WDIR='D:\xlqy-offline\run'
[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
SSH_USER="${XLQY_WIN_TEST_USER:-$USER}"
SSH() { ssh -o BatchMode=yes -o ConnectTimeout=15 "$SSH_USER@$HOST" "$@" 2>&1 | tr -d '\r'; }
SCP() { scp -q -o BatchMode=yes "$@"; }
wstep() { # wstep <step>
  local t0; t0=$(date +%s)
  SSH "powershell -NoProfile -ExecutionPolicy Bypass -File $WDIR\\w.ps1 -Step $1 -Dir $WDIR" > "$LOG/w-$1.txt"
  echo "--- $1 ($(( $(date +%s) - t0 )) s)"; cat "$LOG/w-$1.txt"
}
v() { kv "$1" "$LOG/w-$2.txt"; }

rm -rf "$STORE" "$SITE" "$E/bundles" "$E/tree" "$E"/prev-*
# ---------- host prep ----------
printf '\xef\xbb\xbf' > "$E/w.ps1"; cat "$(dirname "$0")/win_offline_steps.ps1" >> "$E/w.ps1"
printf '%s\r\n' "$BASE" > "$E/base.txt"
SSH "mkdir $WDIR 2>nul & echo ok" > /dev/null
SCP "$E/w.ps1" "$E/base.txt" "$SSH_USER@$HOST:D:/xlqy-offline/run/"
wstep prep

# ---------- 1. publish + bundle ----------
mkdir -p "$E/tree/app/bin" "$E/tree/content/data" "$E/tree/content/assets"
printf '@echo off\r\necho game\r\n' > "$E/tree/app/bin/game.cmd"
for i in $(seq 1 30); do head -c 700000 /dev/urandom > "$E/tree/content/assets/sprite$i.png"; done
head -c 26000000 /dev/urandom > "$E/tree/content/data/big.bin"
echo "v1" > "$E/tree/content/data/version.txt"
printf 'map %.0s' $(seq 1 2000) > "$E/tree/content/data/苗疆竹林.xmap"
build_sign game "$P" 1 app/bin/game.cmd "=$E/tree"
build_sign launcher "$P" 1 "$LEXE" "=$LAUNCHERS"
channel "game/$P=1" "launcher/$P=1"; deploy w1
NBLOBS=$(grep -o 'blobs [0-9]* total' "$LOG/build-game-$P-1.txt" | head -1 | cut -d' ' -f2)
"$REPO/launcher/release/make-offline-bundle.sh" --site "$SITE" --out "$E/bundles" --channel beta \
  --platform "$P" --root-pub "$E/keys/root.key.pub" > "$LOG/bundle-win.txt" 2>&1; rc=$?
grep -E '^bundle' "$LOG/bundle-win.txt"
check "windows bundle built" "$rc" 0
ZIP=$(kv bundle "$LOG/bundle-win.txt")
case "$ZIP" in *"XLQY-0.3.1-完整版-Windows.zip") ok "bundle name";; *) bad "bundle name: $ZIP";; esac
python3 -I -c 'import sys,zipfile; n=zipfile.ZipFile(sys.argv[1]).namelist(); print("\n".join(n[:4]))' "$ZIP"
SCP "$ZIP" "$SSH_USER@$HOST:D:/xlqy-offline/run/bundle.zip"

# ---------- 2. offline Setup ----------
wstep offline
check "win setup exit" "$(grep '^rc=' "$LOG/w-offline.txt" | head -1 | cut -d= -f2)" 0
check "win Setup had MOTW" "$(v setup_motw offline)" True
check "win game from payload" "$(v game_from_payload offline),$(v to offline)" "true,1"
check "win nothing fetched" "$(v blobs_fetched offline),$(v bytes_fetched offline)" "0,0"
check "win all game blobs seeded" "$(v blobs_seeded offline)" "$NBLOBS"
check "win launcher installed, no MOTW" "$(v installed_exists offline),$(v installed_motw offline)" "True,False"
check "win payload unchanged" "$(v payload_unchanged offline)" True
check "win blob cache cleaned" "$(v blob_cache_left offline)" False
check "win verify" "$(v verify_bad offline)" 0

# ---------- 3. corrupt blob ----------
wstep corrupt
check "win corrupt setup exit" "$(grep '^rc=' "$LOG/w-corrupt.txt" | head -1 | cut -d= -f2)" 0
check "win corrupt blob fetched once" "$(v seed_rejected corrupt),$(v blobs_fetched corrupt),$(v blobs_seeded corrupt)" "1,1,$((NBLOBS-1))"
check "win verify after fetch" "$(v verify_bad corrupt)" 0

# ---------- 4. one changed file ----------
echo "v2 changed" > "$E/tree/content/data/version.txt"
build_sign game "$P" 2 app/bin/game.cmd "=$E/tree"
channel "game/$P=2"; deploy w2
wstep update
check "win update exit" "$(grep '^rc=' "$LOG/w-update.txt" | head -1 | cut -d= -f2)" 0
check "win update 1 -> 2" "$(v from update)->$(v to update)" "1->2"
check "win update fetched one blob, wrote one file" "$(v blobs_fetched update),$(v files_written update)" "1,1"
check "win verify build 2" "$(v verify_bad update)" 0

# ---------- 5. cleanup ----------
wstep cleanup
check "win home removed" "$(v home_left cleanup)" False
[ "$(v saved_key prep)" = True ] && check "win uninstall key restored" "$(v key_restored cleanup)" True
echo "OFFLINE BUNDLE WIN E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
