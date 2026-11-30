#!/bin/bash
# Offline bundle (完整版) E2E on macOS arm64 (docs/offline-bundle.md), headless:
# no desktop control, no screenshots, throwaway keys only.
#
#   launcher/e2e/run_e2e_offline.sh <work> <base URL serving <work>/www/site> <launcher dir>
#
# <work>/keys/{root,release}.key(.pub) from `xlqy-dist keygen`;
# <launcher dir>/XLQY Launcher.app built with
#   XLQY_LAUNCHER_ROOT_KEYS=<work>/keys/root.key.pub XLQY_LAUNCHER_BUILD_SEQ=1.
# The game is a small synthetic tree (several blobs, one FastCDC-chunked
# file); the bundle is made by launcher/release/make-offline-bundle.sh from
# the assembled site, exactly as for a real release.
#   1 publish game 1 + launcher 1, make the bundle (zip), unzip it
#   2 Setup from the bundle with the origin unreachable: launcher + game come
#     from the payload, nothing is fetched; the bundle is left unmodified
#   3 a bundle with one corrupt blob: that blob alone is fetched from the origin
#   4 a plain Setup (no payload): everything from the origin, as before
#   5 game 2 with one changed file: the installed launcher fetches one blob
set -u
E="$1"; BASE="$2"; LAUNCHERS="$3"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
LOG="$E/logs"; mkdir -p "$LOG"
. "$(dirname "$0")/p3_lib.sh"
P=macos-arm64
LEXE="XLQY Launcher.app/Contents/MacOS/xlqy-launcher"
DEAD="http://127.0.0.1:9/"   # nothing listens: connection refused
unset XLQY_OFFLINE_PAYLOAD
home() { export XLQY_INSTALL_BASE="$E/$1"; INST="$E/$1/Applications/$LEXE"; GAME="$E/$1/Data/xlqy"; }
L() { "$INST" cli "$@"; }

rm -rf "$STORE" "$SITE" "$E"/home-* "$E"/dl-* "$E/bundles" "$E/tree" "$E"/prev-*
# ---------- 1. publish + bundle ----------
mkdir -p "$E/tree/app/bin" "$E/tree/content/data" "$E/tree/content/assets"
printf '#!/bin/sh\necho game\n' > "$E/tree/app/bin/game.sh"; chmod 755 "$E/tree/app/bin/game.sh"
for i in $(seq 1 30); do head -c 700000 /dev/urandom > "$E/tree/content/assets/sprite$i.png"; done
head -c 26000000 /dev/urandom > "$E/tree/content/data/big.bin"
echo "v1" > "$E/tree/content/data/version.txt"
printf 'map %.0s' $(seq 1 2000) > "$E/tree/content/data/苗疆竹林.xmap"
build_sign game "$P" 1 app/bin/game.sh "=$E/tree"
build_sign launcher "$P" 1 "$LEXE" "=$LAUNCHERS"
channel "game/$P=1" "launcher/$P=1"; deploy v1
NBLOBS=$(grep -o 'blobs [0-9]* total' "$LOG/build-game-$P-1.txt" | head -1 | cut -d' ' -f2)
"$REPO/launcher/release/make-offline-bundle.sh" --site "$SITE" --out "$E/bundles" --channel beta \
  --platform "$P" --root-pub "$E/keys/root.key.pub" > "$LOG/bundle.txt" 2>&1; rc=$?
cat "$LOG/bundle.txt" | grep -E '^(bundle|game_version)'
check "bundle built" "$rc" 0
ZIP=$(kv bundle "$LOG/bundle.txt")
case "$ZIP" in *"XLQY-0.3.1-完整版-macOS.zip") ok "bundle name";; *) bad "bundle name: $ZIP";; esac
grep -q "$(kv bundle_sha256 "$LOG/bundle.txt")  XLQY-0.3.1-完整版-macOS.zip" "$E/bundles/SHA256SUMS.txt" \
  && ok "SHA256SUMS lists the bundle" || bad "SHA256SUMS"
mkdir -p "$E/dl-offline" && ditto -x -k "$ZIP" "$E/dl-offline"
APP="$E/dl-offline/XLQY-0.3.1-macOS/XLQY 安装程序.app"
[ -f "$APP/Contents/Resources/xlqy-payload/XLQY-PAYLOAD.txt" ] && ok "payload inside the Setup bundle" || bad "no payload in bundle"
codesign --verify --deep --strict "$APP" 2>"$LOG/cs-bundle.txt" && ok "bundle Setup signature valid" || bad "codesign: $(cat "$LOG/cs-bundle.txt")"
[ -x "$APP/Contents/MacOS/xlqy-launcher" ] && ok "Setup executable bit kept by the zip" || bad "Setup not executable"
( cd "$APP/Contents/Resources/xlqy-payload" && find . -type f -exec shasum -a 256 {} + | sort ) > "$E/payload-before.txt"

# ---------- 2. offline Setup ----------
home home-off
t0=$(date +%s)
"$APP/Contents/MacOS/xlqy-launcher" cli setup --base-url "$DEAD" --fetch-attempts 1 > "$LOG/setup-off.txt" 2> "$LOG/setup-off.err"; rc=$?
echo "offline setup: $(( $(date +%s) - t0 )) s"; cat "$LOG/setup-off.txt"
check "offline setup exit" "$rc" 0
check "setup found the bundled payload" "$(kv payload "$LOG/setup-off.txt")" "$APP/Contents/Resources/xlqy-payload"
check "game installed from the payload" "$(kv game_from_payload "$LOG/setup-off.txt"),$(kv to "$LOG/setup-off.txt")" "true,1"
check "nothing fetched" "$(kv blobs_fetched "$LOG/setup-off.txt"),$(kv bytes_fetched "$LOG/setup-off.txt")" "0,0"
check "all game blobs seeded" "$(kv blobs_seeded "$LOG/setup-off.txt")" "$NBLOBS"
grep -q '^handoff_exit=' "$LOG/setup-off.txt" && bad "handed off although the game was installed" || ok "no hand-off needed"
[ -x "$INST" ] && ok "launcher installed" || bad "launcher missing"
codesign --verify --deep --strict "$E/home-off/Applications/XLQY Launcher.app" 2>/dev/null \
  && ok "installed launcher signature valid" || bad "installed launcher codesign"
L roots > "$LOG/roots-off.txt"; check "installed launcher build" "$(kv launcher_build_seq "$LOG/roots-off.txt")" 1
grep -q "^channel=beta$" "$E/home-off/Data/launcher/settings.txt" && ok "settings channel from the payload" || bad "settings channel"
L verify --root "$GAME" > "$LOG/verify-off.txt" 2>&1; check "verify installed game" "$(kv bad "$LOG/verify-off.txt")" 0
( cd "$APP/Contents/Resources/xlqy-payload" && find . -type f -exec shasum -a 256 {} + | sort ) > "$E/payload-after.txt"
cmp -s "$E/payload-before.txt" "$E/payload-after.txt" && ok "payload unchanged by the install" || bad "payload modified"
codesign --verify --deep --strict "$APP" 2>/dev/null && ok "bundle still valid after install" || bad "bundle signature broken"
[ ! -e "$GAME/staging/blobs" ] && ok "blob cache cleaned" || bad "blob cache left"

# ---------- 3. corrupt blob in the bundle ----------
cp -R "$E/dl-offline" "$E/dl-corrupt"
CAPP="$E/dl-corrupt/XLQY-0.3.1-macOS/XLQY 安装程序.app"
BLOB=$(find "$CAPP/Contents/Resources/xlqy-payload/v1/blobs" -type f -size +4000k | head -1)
printf 'XXXX' | dd of="$BLOB" bs=1 seek=1000 conv=notrunc 2>/dev/null
home home-corrupt
"$CAPP/Contents/MacOS/xlqy-launcher" cli setup --base-url "$BASE" > "$LOG/setup-corrupt.txt" 2>&1; rc=$?
check "corrupt-bundle setup exit" "$rc" 0
check "corrupt blob rejected, fetched once" \
  "$(kv seed_rejected "$LOG/setup-corrupt.txt"),$(kv blobs_fetched "$LOG/setup-corrupt.txt"),$(kv blobs_seeded "$LOG/setup-corrupt.txt")" \
  "1,1,$((NBLOBS-1))"
L verify --root "$GAME" > "$LOG/verify-corrupt.txt" 2>&1; check "verify after repairing fetch" "$(kv bad "$LOG/verify-corrupt.txt")" 0

# ---------- 4. no payload: as before ----------
mkdir -p "$E/dl-plain" && cp -R "$LAUNCHERS/XLQY Launcher.app" "$E/dl-plain/XLQY-Setup.app"
home home-net
"$E/dl-plain/XLQY-Setup.app/Contents/MacOS/xlqy-launcher" cli setup --base-url "$BASE" --channel beta > "$LOG/setup-net.txt" 2>&1; rc=$?
check "plain setup exit" "$rc" 0
grep -q '^payload=' "$LOG/setup-net.txt" && bad "plain Setup found a payload" || ok "plain Setup has no payload"
check "plain setup: hand-off fetched everything" \
  "$(kv handoff_exit "$LOG/setup-net.txt"),$(kv blobs_seeded "$LOG/setup-net.txt"),$(kv blobs_fetched "$LOG/setup-net.txt")" "0,0,$NBLOBS"

# ---------- 5. one changed file ----------
echo "v2 changed" > "$E/tree/content/data/version.txt"
build_sign game "$P" 2 app/bin/game.sh "=$E/tree"
channel "game/$P=2"; deploy v2
home home-off
L install --root "$GAME" --base-url "$BASE" --channel beta > "$LOG/update.txt" 2>&1; rc=$?
cat "$LOG/update.txt"
check "update exit" "$rc" 0
check "update 1 -> 2" "$(kv from "$LOG/update.txt")->$(kv to "$LOG/update.txt")" "1->2"
check "update fetched one blob, wrote one file" "$(kv blobs_fetched "$LOG/update.txt"),$(kv files_written "$LOG/update.txt")" "1,1"
echo "update bytes_fetched=$(kv bytes_fetched "$LOG/update.txt")"
L verify --root "$GAME" > "$LOG/verify-2.txt" 2>&1; check "verify build 2" "$(kv bad "$LOG/verify-2.txt")" 0

for h in home-off home-corrupt home-net; do home "$h"; L uninstall --yes > /dev/null 2>&1 || bad "uninstall $h"; done
echo "OFFLINE BUNDLE MAC E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
