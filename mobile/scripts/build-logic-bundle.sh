#!/bin/sh
# Build one Android logic bundle tree (docs/mobile-redesign.md §13): the Rust
# library for one ABI, the exported scripts pack and the GDExtension file that
# points at the library. `xlqy-dist build --input =<out>` publishes the tree.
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
godot_bin="${GODOT_BIN:-$(command -v godot || echo /opt/homebrew/bin/godot)}"

mkdir -p "$out"
cp "$lib" "$out/libxlqy_godot.so"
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
