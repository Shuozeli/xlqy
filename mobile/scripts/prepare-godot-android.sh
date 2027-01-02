#!/bin/sh
# Cross-compile `xlqy-godot` Rust GDExtension for macOS host + Android ABIs
# (`arm64-v8a` & `x86_64`), extract Godot 4.7.2 Android template AARs, and
# export `main.pck` into `mobile/android/app/src/main/assets/main.pck`.
set -eu

cd "$(dirname "$0")/.."
mobile_dir="$PWD"
game_dir="$(cd .. && pwd)"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

# Release updater hard gate: never silently build Android `.so` with empty ROOT_KEYS
# or the placeholder `dl.example.com` base URL (set XLQY_ALLOW_DEV_UPDATER=1 only for E2E/dev).
if [ "${XLQY_ALLOW_DEV_UPDATER:-0}" != "1" ]; then
  if [ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ]; then
    set -a
    . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
    set +a
  fi
  if [ -z "${XLQY_LAUNCHER_ROOT_KEYS:-}" ]; then
    echo "[prepare-godot] error: XLQY_LAUNCHER_ROOT_KEYS is empty (refusing to build updater with empty ROOT_KEYS; pass XLQY_ALLOW_DEV_UPDATER=1 for dev/E2E)" >&2
    exit 1
  fi
  if [ -z "${XLQY_DEFAULT_BASE_URL:-}" ]; then
    echo "[prepare-godot] error: XLQY_DEFAULT_BASE_URL is empty (refusing to build updater with placeholder example.com)" >&2
    exit 1
  fi
  case "$XLQY_DEFAULT_BASE_URL" in
    *example.com*)
      echo "[prepare-godot] error: XLQY_DEFAULT_BASE_URL must not contain example.com ($XLQY_DEFAULT_BASE_URL)" >&2
      exit 1
      ;;
  esac
  expected_dl_host=$(printf '%s' "$XLQY_DEFAULT_BASE_URL" | sed -E 's#^[a-zA-Z0-9+.-]+://([^/:]+).*#\1#')
fi

verify_android_so() {
  so_path="$1"
  if [ "${XLQY_ALLOW_DEV_UPDATER:-0}" = "1" ]; then
    return 0
  fi
  if strings "$so_path" | grep -Fq "dl.example.com"; then
    echo "[prepare-godot] error: $so_path embeds placeholder dl.example.com!" >&2
    exit 1
  fi
  if ! strings "$so_path" | grep -Fq "$expected_dl_host"; then
    echo "[prepare-godot] error: $so_path does not embed expected update host $expected_dl_host!" >&2
    exit 1
  fi
  if [ -f "$game_dir/assets/maps/45d4b0ff.fbs" ] && ! strings "$so_path" | grep -Fq "maps/45d4b0ff.fbs"; then
    echo "[prepare-godot] error: $so_path is missing compiled map index entry maps/45d4b0ff.fbs!" >&2
    exit 1
  fi
  echo "[prepare-godot] verified $so_path (host=$expected_dl_host, no dl.example.com, 45d4b0ff OK)"
}

godot_bin="${GODOT_BIN:-$(command -v godot || echo /opt/homebrew/bin/godot)}"
if [ ! -x "$godot_bin" ]; then
  echo "[prepare-godot] error: godot binary not found at $godot_bin" >&2
  exit 1
fi

android_sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
ndk_dir="${ANDROID_NDK_HOME:-$(ls -d "$android_sdk/ndk/"* 2>/dev/null | sort -V | tail -n 1)}"
if [ -z "$ndk_dir" ] || [ ! -d "$ndk_dir" ]; then
  echo "[prepare-godot] error: Android NDK not found under $android_sdk/ndk" >&2
  exit 1
fi

case "$(uname -s)" in
  Darwin) host_tag="darwin-x86_64" ;;
  Linux)  host_tag="linux-x86_64" ;;
  *)      echo "[prepare-godot] unsupported host OS: $(uname -s)" >&2; exit 1 ;;
esac
ndk_bin="$ndk_dir/toolchains/llvm/prebuilt/$host_tag/bin"

export CC_aarch64_linux_android="$ndk_bin/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$ndk_bin/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$ndk_bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk_bin/aarch64-linux-android26-clang"

export CC_x86_64_linux_android="$ndk_bin/x86_64-linux-android26-clang"
export CXX_x86_64_linux_android="$ndk_bin/x86_64-linux-android26-clang++"
export AR_x86_64_linux_android="$ndk_bin/llvm-ar"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$ndk_bin/x86_64-linux-android26-clang"

# Path-remapped release RUSTFLAGS so 0 local home paths enter stripped `.so` binaries
remap_flags="--remap-path-prefix=$game_dir=/workspace/xlqy --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup --remap-path-prefix=$HOME=/home/builder"

# 单机版 (docs/mobile-redesign.md §15): the server's `data/` ships in the APK
# as one stored gzip tar; the Android library is built against its content
# hash and refuses other data at run time.
echo "== [0/4] package the 单机版 server data"
offline_assets="$mobile_dir/android/app/src/main/assets"
mkdir -p "$offline_assets"
data_hash=$(sh "$mobile_dir/scripts/offline-data-hash.sh" "$game_dir/data")
if [ "$(cat "$offline_assets/xlqy-offline-data.hash" 2>/dev/null)" != "$data_hash" ] || \
   [ ! -f "$offline_assets/xlqy-offline-data.tgz" ]; then
  tmp_tgz="$offline_assets/xlqy-offline-data.tgz.tmp"
  (cd "$game_dir/data" && COPYFILE_DISABLE=1 tar --exclude .DS_Store -cf - .) | gzip -9 > "$tmp_tgz"
  mv "$tmp_tgz" "$offline_assets/xlqy-offline-data.tgz"
  printf '%s\n' "$data_hash" > "$offline_assets/xlqy-offline-data.hash"
fi
export XLQY_OFFLINE_DATA_HASH="$data_hash"
ls -l "$offline_assets/xlqy-offline-data.tgz"
echo "   data hash $data_hash"

echo "== [1/4] build host GDExtension + Android arm64-v8a & x86_64 (.so, 16KB aligned)"
export CARGO_INCREMENTAL=0
RUSTFLAGS="$remap_flags" cargo build --manifest-path "$game_dir/client/Cargo.toml" -p xlqy-godot --release --quiet

mkdir -p "$mobile_dir/godot/bin/arm64-v8a" "$mobile_dir/godot/bin/x86_64"
case "$(uname -s)" in
  Darwin) cp "$game_dir/client/target/release/libxlqy_godot.dylib" "$mobile_dir/godot/bin/libxlqy_godot.dylib" ;;
  Linux)  cp "$game_dir/client/target/release/libxlqy_godot.so" "$mobile_dir/godot/bin/libxlqy_godot.so" ;;
esac

abifilter="${XLQY_ANDROID_ABIS:-arm64-v8a,x86_64}"

case ",$abifilter," in
  *,arm64-v8a,*)
    RUSTFLAGS="$remap_flags -Clink-arg=-Wl,-z,max-page-size=16384" \
      cargo build --manifest-path "$game_dir/client/Cargo.toml" -p xlqy-godot --release --features offline_server --target aarch64-linux-android --quiet
    mkdir -p "$mobile_dir/android/app/src/main/jniLibs/arm64-v8a"
    cp "$game_dir/client/target/aarch64-linux-android/release/libxlqy_godot.so" \
      "$mobile_dir/android/app/src/main/jniLibs/arm64-v8a/libxlqy_godot.so"
    "$ndk_bin/llvm-strip" "$mobile_dir/android/app/src/main/jniLibs/arm64-v8a/libxlqy_godot.so"
    verify_android_so "$mobile_dir/android/app/src/main/jniLibs/arm64-v8a/libxlqy_godot.so"
    cp "$mobile_dir/android/app/src/main/jniLibs/arm64-v8a/libxlqy_godot.so" \
      "$mobile_dir/godot/bin/arm64-v8a/libxlqy_godot.so"
    ;;
esac

case ",$abifilter," in
  *,x86_64,*)
    RUSTFLAGS="$remap_flags -Clink-arg=-Wl,-z,max-page-size=16384" \
      cargo build --manifest-path "$game_dir/client/Cargo.toml" -p xlqy-godot --release --features offline_server --target x86_64-linux-android --quiet
    mkdir -p "$mobile_dir/android/app/src/main/jniLibs/x86_64"
    cp "$game_dir/client/target/x86_64-linux-android/release/libxlqy_godot.so" \
      "$mobile_dir/android/app/src/main/jniLibs/x86_64/libxlqy_godot.so"
    "$ndk_bin/llvm-strip" "$mobile_dir/android/app/src/main/jniLibs/x86_64/libxlqy_godot.so"
    verify_android_so "$mobile_dir/android/app/src/main/jniLibs/x86_64/libxlqy_godot.so"
    cp "$mobile_dir/android/app/src/main/jniLibs/x86_64/libxlqy_godot.so" \
      "$mobile_dir/godot/bin/x86_64/libxlqy_godot.so"
    ;;
esac

echo "== [2/4] stage Godot 4.7.2 Android template AARs"
case "$(uname -s)" in
  Darwin) default_tpl="$HOME/Library/Application Support/Godot/export_templates/4.7.2.stable/android_source.zip" ;;
  *)      default_tpl="$HOME/.local/share/godot/export_templates/4.7.2.stable/android_source.zip" ;;
esac
tpl_zip="${GODOT_ANDROID_SOURCE_ZIP:-$default_tpl}"
if [ ! -f "$tpl_zip" ]; then
  echo "[prepare-godot] error: Godot Android export template missing at $tpl_zip" >&2
  exit 1
fi

mkdir -p "$mobile_dir/android/app/libs/debug" "$mobile_dir/android/app/libs/release"
if [ ! -f "$mobile_dir/android/app/libs/debug/godot-lib.template_debug.aar" ] || \
   [ ! -f "$mobile_dir/android/app/libs/release/godot-lib.template_release.aar" ]; then
  unzip -qo "$tpl_zip" \
    "libs/debug/godot-lib.template_debug.aar" \
    "libs/release/godot-lib.template_release.aar" \
    -d "$mobile_dir/android/app"
fi

echo "== [3/4] clean legacy WebView/WASM & previous Godot assets"
rm -rf \
  "$mobile_dir/android/app/src/main/assets/web" \
  "$mobile_dir/android/app/src/main/assets/main.pck" \
  "$mobile_dir/android/app/src/main/assets/.godot" \
  "$mobile_dir/android/app/src/main/assets/scenes" \
  "$mobile_dir/android/app/src/main/assets/scripts" \
  "$mobile_dir/android/app/src/main/assets/shaders" \
  "$mobile_dir/android/app/src/main/assets/bin" \
  "$mobile_dir/android/app/src/main/assets/project.binary" \
  "$mobile_dir/android/app/src/main/assets/xlqy.gdextension"
mkdir -p "$mobile_dir/android/app/src/main/assets"

echo "== [4/4] export Godot Android project -> android/app/src/main/assets/"
tmp_zip="$(mktemp -t xlqy-godot-assets).zip"
rm -f "$tmp_zip"
"$godot_bin" --headless --path "$mobile_dir/godot" --import >/dev/null 2>&1 || true
"$godot_bin" --headless --path "$mobile_dir/godot" --export-pack "Android" "$tmp_zip" >/dev/null
# -DD: stamp the files with the current time. The export zip stores a fixed
# 1980 time, so a changed file of the same size (e.g. a renamed scene path in
# project.binary) looked unchanged to Gradle's incremental asset merge.
unzip -qo -DD "$tmp_zip" -d "$mobile_dir/android/app/src/main/assets"
# SPIKE: scenes/Boot.tscn loads the GDExtension after any logic pack, so the
# engine must not load it at startup.
: > "$mobile_dir/android/app/src/main/assets/.godot/extension_list.cfg"
rm -rf "$tmp_zip" "$mobile_dir/android/app/src/main/assets/bin"
ls -la "$mobile_dir/android/app/src/main/assets/project.binary" "$mobile_dir/android/app/src/main/assets/xlqy.gdextension"
