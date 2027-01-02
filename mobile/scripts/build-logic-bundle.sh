#!/bin/sh
# Build one Android logic bundle tree (docs/mobile-redesign.md §13): the Rust
# library for one ABI, the exported scripts pack, the GDExtension file that
# points at the library and the 单机版 server data (§15).
# `xlqy-dist build --input =<out>` publishes the tree.
#
#   sh scripts/prepare-godot-android.sh        # same build env as the APK
#   sh scripts/build-logic-bundle.sh <arm64-v8a|x86_64> <out-dir>
set -eu
cd "$(dirname "$0")/.."

abi="${1:?ABI: arm64-v8a or x86_64}"
out="${2:?output directory}"
case "$abi" in
  arm64-v8a|x86_64) ;;
  *) echo "error: unknown ABI $abi" >&2; exit 1 ;;
esac
lib="android/app/src/main/jniLibs/$abi/libxlqy_godot.so"
[ -f "$lib" ] || { echo "error: $lib is missing; run scripts/prepare-godot-android.sh" >&2; exit 1; }
if [ "${XLQY_ALLOW_DEV_UPDATER:-0}" != "1" ]; then
  if [ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ]; then
    set -a
    . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
    set +a
  fi
  if [ -z "${XLQY_LAUNCHER_ROOT_KEYS:-}" ] || [ -z "${XLQY_DEFAULT_BASE_URL:-}" ]; then
    echo "error: XLQY_LAUNCHER_ROOT_KEYS and XLQY_DEFAULT_BASE_URL must be set for release logic bundles" >&2
    exit 1
  fi
  case "$XLQY_DEFAULT_BASE_URL" in
    *example.com*)
      echo "error: XLQY_DEFAULT_BASE_URL must not contain example.com" >&2
      exit 1
      ;;
  esac
  expected_dl_host=$(printf '%s' "$XLQY_DEFAULT_BASE_URL" | sed -E 's#^[a-zA-Z0-9+.-]+://([^/:]+).*#\1#')
  if strings "$lib" | grep -Fq "dl.example.com"; then
    echo "error: $lib embeds placeholder dl.example.com; refusing to package logic bundle" >&2
    exit 1
  fi
  if ! strings "$lib" | grep -Fq "$expected_dl_host"; then
    echo "error: $lib does not embed expected host $expected_dl_host; refusing to package logic bundle" >&2
    exit 1
  fi
  if [ -f "../assets/maps/45d4b0ff.fbs" ] && ! strings "$lib" | grep -Fq "maps/45d4b0ff.fbs"; then
    echo "error: $lib is missing maps/45d4b0ff.fbs; refusing to package logic bundle" >&2
    exit 1
  fi
fi
godot_bin="${GODOT_BIN:-$(command -v godot || echo /opt/homebrew/bin/godot)}"

mkdir -p "$out"
cp "$lib" "$out/libxlqy_godot.so"
# 单机版 (docs/mobile-redesign.md §15): the bundle carries the server data its
# library was built against, so an updated offline server never runs on the
# APK's older data. Same archive as the APK's (prepare-godot-android.sh).
offline_assets="android/app/src/main/assets"
[ -f "$offline_assets/xlqy-offline-data.tgz" ] || { echo "error: $offline_assets/xlqy-offline-data.tgz is missing; run scripts/prepare-godot-android.sh" >&2; exit 1; }
cp "$offline_assets/xlqy-offline-data.tgz" "$out/offline-data.tgz"
cp "$offline_assets/xlqy-offline-data.hash" "$out/offline-data.hash"
# Post-APK procedural map assets (e.g. 灵材秘境 45d4b0ff) so existing APK installs
# receive new tiles & minimaps via logic hot-update without reinstalling the APK.
game_assets="../assets"
if [ -f "$game_assets/maps/45d4b0ff.fbs" ] && [ -d "$game_assets/tiles/灵材秘境" ]; then
  mkdir -p "$out/extra-assets/maps" "$out/extra-assets/tiles/灵材秘境"
  cp "$game_assets/maps/45d4b0ff.fbs" "$out/extra-assets/maps/"
  [ -f "$game_assets/maps/45d4b0ff.jpg" ] && cp "$game_assets/maps/45d4b0ff.jpg" "$out/extra-assets/maps/"
  if [ -f "$game_assets/hd/maps/45d4b0ff.webp" ]; then
    mkdir -p "$out/extra-assets/hd/maps"
    cp "$game_assets/hd/maps/45d4b0ff.webp" "$out/extra-assets/hd/maps/"
  fi
  cp "$game_assets/tiles/灵材秘境/"*.png "$out/extra-assets/tiles/灵材秘境/"
fi
# Note: Godot's Android export plugin stops the adb server when it exits
# (editor setting export/android/shutdown_adb_on_exit), which drops the port
# reverses of a connected device.
"$godot_bin" --headless --path godot --export-pack "Android" "$out/logic.zip" >/dev/null
cat > "$out/xlqy.gdextension" <<'CFG'
[configuration]
entry_symbol = "gdext_rust_init"
compatibility_minimum = "4.2"
reloadable = false

[libraries]
android.debug.arm64 = "libxlqy_godot.so"
android.release.arm64 = "libxlqy_godot.so"
android.debug.x86_64 = "libxlqy_godot.so"
android.release.x86_64 = "libxlqy_godot.so"
CFG
ls -l "$out"
