#!/bin/bash
# Release build of the launcher for macOS arm64 with the REAL root public
# key embedded (docs/installer-launcher-design.md §3.5, §4.2). Builds only;
# never signs a manifest, never deploys.
#
#   launcher/release/build-release.sh <build_seq> <out dir>
#
# Env: XLQY_RELEASE_ROOT_PUB (default ~/.config/xlqy-release/root-ed25519.key.pub;
#      only the .pub is read), XLQY_EXPECT_ROOT_ID (optional key id check).
#      Also auto-sources ${XLQY_OPS_ENV:-~/.config/xlqy-ops/deploy.env} when
#      present so XLQY_DEFAULT_BASE_URL / XLQY_DEFAULT_BACKUP_BASE_URL are
#      compiled into the release launcher.
# Output:
#   <out>/setup/XLQY-Setup-macos-arm64.dmg      the download-page Setup
#                                               (volume "XLQY Setup", app "XLQY 安装程序.app")
#   <out>/payload/macos-arm64/XLQY Launcher.app the `launcher` channel payload:
#     xlqy-dist build --product launcher --platform macos-arm64 --build-seq <n> \
#       --input "=<out>/payload/macos-arm64" --launch "XLQY Launcher.app/Contents/MacOS/xlqy-launcher"
# The Setup and the payload are the same signed bundle (Setup mode = the
# launcher run from outside ~/Applications). <build_seq> must exceed every
# launcher build already published.
set -euo pipefail
[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
SEQ="${1:?build_seq}"; OUT="${2:?out dir}"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
ROOT_PUB="${XLQY_RELEASE_ROOT_PUB:-$HOME/.config/xlqy-release/root-ed25519.key.pub}"
EXPECT="${XLQY_EXPECT_ROOT_ID:-}"
[ -f "$ROOT_PUB" ] || { echo "missing root public key $ROOT_PUB"; exit 1; }
case "$ROOT_PUB" in *.pub) ;; *) echo "refusing: $ROOT_PUB is not a .pub file"; exit 1 ;; esac

# The app icon is not in the repository (tools/app_icon/README.md).
for f in macos/icon.icns launcher/32x32.png launcher/128x128.png launcher/128x128@2x.png windows/icon.ico; do
  [ -f "$REPO/app-icon/out/$f" ] || { echo "no app icon: app-icon/out/$f (make it with tools/app_icon/make.py)"; exit 1; }
done

# No build-machine paths in the shipped launcher.
. "$REPO/tools/release_rustflags.sh"
xlqy_release_rustflags "$REPO"
cd "$REPO/launcher/crates/xlqy-launcher"
XLQY_LAUNCHER_ROOT_KEYS="$ROOT_PUB" XLQY_LAUNCHER_BUILD_SEQ="$SEQ" CARGO_INCREMENTAL=0 \
  cargo tauri build --bundles app --config tauri.app-icon.json
APP="$REPO/launcher/target/release/bundle/macos/xlqy-launcher.app"
roots=$("$APP/Contents/MacOS/xlqy-launcher" cli roots)
echo "$roots"
if [ -n "$EXPECT" ]; then
  grep -qx "root_key_ids=$EXPECT" <<<"$roots" || { echo "FAIL: embedded root is not $EXPECT"; exit 1; }
fi
grep -qx "launcher_build_seq=$SEQ" <<<"$roots" || { echo "FAIL: build seq is not $SEQ"; exit 1; }
codesign --verify --deep --strict "$APP"
cmp "$APP/Contents/Resources/icon.icns" "$REPO/app-icon/out/macos/icon.icns" || { echo "FAIL: not the app icon"; exit 1; }

rm -rf "$OUT/payload/macos-arm64" "$OUT/.dmg-stage"
mkdir -p "$OUT/payload/macos-arm64" "$OUT/setup" "$OUT/.dmg-stage"
cp -R "$APP" "$OUT/payload/macos-arm64/XLQY Launcher.app"
cp -R "$APP" "$OUT/.dmg-stage/XLQY 安装程序.app"
rm -f "$OUT/setup/XLQY-Setup-macos-arm64.dmg"
hdiutil create -quiet -volname "XLQY Setup" -srcfolder "$OUT/.dmg-stage" -fs HFS+ -format UDZO \
  "$OUT/setup/XLQY-Setup-macos-arm64.dmg"
rm -rf "$OUT/.dmg-stage"
ls -l "$OUT/setup/XLQY-Setup-macos-arm64.dmg"
shasum -a 256 "$OUT/setup/XLQY-Setup-macos-arm64.dmg"
du -sk "$OUT/payload/macos-arm64/XLQY Launcher.app"
