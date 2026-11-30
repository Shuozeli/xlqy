#!/bin/bash
# Phase 3 acceptance E2E on macOS arm64 (docs/installer-launcher-design.md §8),
# headless: no desktop control, no screenshots. Throwaway keys only.
#
#   launcher/e2e/run_e2e_phase3.sh <work> <base URL serving <work>/www/site> <game pkg> <content> <launchers>
#
# <game pkg>  = `package.js --app-only --no-content` output (app/XLQY.app)
# <content>   = a content dir (data/ + assets/)
# <launchers> = <launchers>/<n>/XLQY Launcher.app for n = 1 2 3, built with
#               XLQY_LAUNCHER_ROOT_KEYS=<work>/keys/root.key.pub XLQY_LAUNCHER_BUILD_SEQ=<n>
# Everything is installed under <work>/home via XLQY_INSTALL_BASE.
#   1 publish game 1 + launcher 1 -> 2 Setup (launcher build 1 run from a
#   "Downloads" copy): installs the launcher, settings, hands off to the
#   installed launcher which installs the game -> 3 the installed launcher
#   starts the real game: it holds versions/1/.inuse (detected with the pid
#   record deleted), second launch and uninstall refused, 退出游戏 saves ->
#   4 launcher 1 -> 2 -> 3 self-update (atomic bundle swap, relaunch,
#   post-update) -> 5 rollback protection: replayed older pointer refused;
#   game needing a newer launcher refused -> 6 uninstall keeps saves only.
set -u
E="$1"; BASE="$2"; PKG="$3"; CONTENT="$4"; LAUNCHERS="$5"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
LOG="$E/logs"; mkdir -p "$LOG"
. "$(dirname "$0")/p3_lib.sh"
P=macos-arm64
LEXE="XLQY Launcher.app/Contents/MacOS/xlqy-launcher"
export XLQY_INSTALL_BASE="$E/home"
INST="$E/home/Applications/$LEXE"
GAME="$E/home/Data/xlqy"
L() { "$INST" cli "$@"; }

rm -rf "$STORE" "$SITE" "$E/home" "$E/save" "$E"/prev-*
# ---------- 1. publish ----------
t0=$(date +%s)
build_sign game "$P" 1 app/XLQY.app/Contents/MacOS/XLQY "app=$PKG/app" "content=$CONTENT"
echo "game 1 build: $(( $(date +%s) - t0 )) s; $(grep -E 'blobs' "$LOG/build-game-$P-1.txt" | tail -1)"
build_sign launcher "$P" 1 "$LEXE" "=$LAUNCHERS/1"
channel "game/$P=1" "launcher/$P=1"
deploy v1

# ---------- 2. Setup ----------
mkdir -p "$E/Downloads"; rm -rf "$E/Downloads/XLQY-Setup.app"
cp -R "$LAUNCHERS/1/XLQY Launcher.app" "$E/Downloads/XLQY-Setup.app"
# No quarantine attribute here: Gatekeeper assesses quarantined binaries
# even when exec'd from a shell and would put a dialog on the desktop.
t0=$(date +%s)
"$E/Downloads/XLQY-Setup.app/Contents/MacOS/xlqy-launcher" cli setup --base-url "$BASE" --channel beta \
  > "$LOG/setup.txt" 2> "$LOG/setup.err"; rc=$?
echo "setup + game install: $(( $(date +%s) - t0 )) s"; cat "$LOG/setup.txt"
check "setup exit" "$rc" 0
[ "$rc" = 0 ] || { cat "$LOG/setup.err"; echo "PHASE 3 MAC E2E: setup failed, stopping ($pass passed, $fail failed)"; exit 1; }
check "setup launcher build" "$(kv launcher_build_seq "$LOG/setup.txt")" 1
check "handoff installed game" "$(kv to "$LOG/setup.txt"),$(kv handoff_exit "$LOG/setup.txt")" "1,0"
[ -x "$INST" ] && ok "launcher at ~/Applications/XLQY Launcher.app" || bad "installed launcher missing"
xattr -p com.apple.quarantine "$E/home/Applications/XLQY Launcher.app" >/dev/null 2>&1 \
  && bad "installed launcher has a quarantine attribute" || ok "installed launcher has no quarantine attribute"
codesign --verify --deep --strict "$E/home/Applications/XLQY Launcher.app" 2>"$LOG/codesign1.txt" \
  && ok "installed bundle signature valid" || bad "codesign: $(cat "$LOG/codesign1.txt")"
L paths > "$LOG/paths.txt"; check "installed knows it is installed" "$(kv running_is_installed "$LOG/paths.txt")" true
L roots > "$LOG/roots1.txt"; check "installed launcher build" "$(kv launcher_build_seq "$LOG/roots1.txt")" 1
grep -q "^install_dir=$GAME$" "$E/home/Data/launcher/settings.txt" && ok "settings point at game root" || bad "settings"
L status --root "$GAME" > "$LOG/status1.txt"; check "game current" "$(kv current "$LOG/status1.txt")" 1

# ---------- 3. real game from the installed launcher ----------
export XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_TEST_QUIT=1 XLQY_SAVE_DIR="$E/save"
export XLQY_TEST_ACCOUNT="p3$$" XLQY_TEST_PASSWORD=e2e-pass XLQY_TEST_CHAR="云游侠"
L launch --root "$GAME" > "$LOG/game.txt" 2>&1
gpid=$(kv pid "$LOG/game.txt")
for _ in $(seq 1 120); do grep -q 'holding in-use lock' "$LOG/game.txt" && break; sleep 0.5; done
grep -q "holding in-use lock $GAME/versions/1/.inuse" "$LOG/game.txt" && ok "game holds versions/1/.inuse" || bad "no in-use lock line"
rm -f "$GAME/state/running"
L status --root "$GAME" > "$LOG/status-run.txt"; check "running without pid record" "$(kv running "$LOG/status-run.txt")" "[1]"
L launch --root "$GAME" > /dev/null 2>&1; check "second launch refused (game-running)" "$?" 15
L uninstall --yes > /dev/null 2>&1; check "uninstall refused while playing" "$?" 15
for _ in $(seq 1 180); do kill -0 "$gpid" 2>/dev/null || break; sleep 1; done
kill -0 "$gpid" 2>/dev/null && { bad "game did not quit"; kill "$gpid"; }
grep -q '\[map\] .*loaded' "$LOG/game.txt" && ok "entered the map" || bad "never entered the map"
grep -q "\[shell\] content: $GAME/versions/1/content " "$LOG/game.txt" && ok "content from install" || bad "content dir"
grep -q 'test: choosing 退出游戏' "$LOG/game.txt" && grep -q 'saved' "$LOG/game.txt" && ok "退出游戏 saved" || bad "no save"
L status --root "$GAME" > "$LOG/status-after.txt"; check "not running after quit" "$(kv running "$LOG/status-after.txt")" "[]"
unset XLQY_TEST_QUIT XLQY_HIDE_WINDOW XLQY_LOG_CONSOLE XLQY_TEST_ACCOUNT XLQY_TEST_PASSWORD XLQY_TEST_CHAR

# ---------- 4. self-update 1 -> 2 -> 3 ----------
for n in 2 3; do
  build_sign launcher "$P" "$n" "$LEXE" "=$LAUNCHERS/$n"
  channel "launcher/$P=$n"; deploy "launcher$n"
  cp "$SITE/v1/channels/beta.xsg" "$E/pointer-$n.xsg"
  L self-update --restart > "$LOG/selfupdate$n.txt" 2>&1; cat "$LOG/selfupdate$n.txt"
  check "self-update to $n" "$(kv applied "$LOG/selfupdate$n.txt")" "$((n-1))->$n"
  for _ in $(seq 1 40); do grep -q "post-update: running build $n" "$E/home/Data/launcher/logs/launcher.log" && break; sleep 0.25; done
  grep -q "post-update: running build $n" "$E/home/Data/launcher/logs/launcher.log" \
    && ok "relaunched build $n ran post-update" || bad "no post-update by build $n"
  L roots > "$LOG/roots$n.txt"; check "installed launcher now $n" "$(kv launcher_build_seq "$LOG/roots$n.txt")" "$n"
  [ ! -e "$E/home/Applications/.XLQY Launcher.app.new" ] && ok "no swap leftovers" || bad "leftover .new bundle"
  codesign --verify --deep --strict "$E/home/Applications/XLQY Launcher.app" 2>/dev/null \
    && ok "bundle $n signature valid" || bad "bundle $n codesign"
done
L self-update > "$LOG/selfupdate-again.txt" 2>&1
check "self-update when current" "$(kv applied "$LOG/selfupdate-again.txt")" "up-to-date 3"

# ---------- 5. rollback protection ----------
cp "$SITE/v1/channels/beta.xsg" "$E/pointer-live.xsg"
cp "$E/pointer-2.xsg" "$SITE/v1/channels/beta.xsg.tmp" && mv "$SITE/v1/channels/beta.xsg.tmp" "$SITE/v1/channels/beta.xsg"
L self-update > "$LOG/replay.txt" 2>&1; check "replayed older pointer refused (signature)" "$?" 11
L roots > "$LOG/roots-replay.txt"; check "launcher still 3" "$(kv launcher_build_seq "$LOG/roots-replay.txt")" 3
cp "$E/pointer-live.xsg" "$SITE/v1/channels/beta.xsg.tmp" && mv "$SITE/v1/channels/beta.xsg.tmp" "$SITE/v1/channels/beta.xsg"
build_sign game "$P" 2 app/XLQY.app/Contents/MacOS/XLQY "app=$PKG/app" "content=$CONTENT" -- --min-launcher-build-seq 4
channel "game/$P=2"; deploy game2
L continue-install > "$LOG/toonew.txt" 2>&1; check "game needing launcher 4 refused (launcher-too-old)" "$?" 18
L status --root "$GAME" > "$LOG/status-toonew.txt"; check "game still 1" "$(kv current "$LOG/status-toonew.txt")" 1

# ---------- 6. uninstall ----------
L uninstall --yes > "$LOG/uninstall.txt" 2>&1; rc=$?; cat "$LOG/uninstall.txt"
check "uninstall exit" "$rc" 0
[ ! -e "$E/home/Applications/XLQY Launcher.app" ] && ok "launcher removed" || bad "launcher left"
[ ! -e "$E/home/Data" ] && ok "game + launcher data removed" || bad "data left: $(ls "$E/home/Data")"
[ ! -e "$E/home/Logs" ] && ok "user log removed" || bad "user log left"
[ -n "$(ls "$E/save" 2>/dev/null)" ] && ok "saves kept ($(ls "$E/save" | tr '\n' ' '))" || bad "saves gone"
echo "PHASE 3 MAC E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
