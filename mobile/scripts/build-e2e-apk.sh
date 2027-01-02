#!/bin/sh
# Build the native Godot 4.7 + Rust GDExtension E2E APK (`com.xlqy.mobile.v2e2e`):
# zero WebView, zero WASM — bundles `libxlqy_godot.so`, `main.pck`, and XLPK v1 game assets.
#
#   JAVA_HOME=<jdk 17> sh scripts/build-e2e-apk.sh
#
# Output: android/app/build/outputs/apk/debug/app-debug.apk
set -eu
cd "$(dirname "$0")/.."
game=$(cd .. && pwd)

if [ -z "${JAVA_HOME:-}" ] && [ -d "/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home" ]; then
  export JAVA_HOME="/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home"
fi
if [ -z "${ANDROID_HOME:-}" ] && [ -d "$HOME/Library/Android/sdk" ]; then
  export ANDROID_HOME="$HOME/Library/Android/sdk"
fi
export PATH="${JAVA_HOME:+$JAVA_HOME/bin:}${ANDROID_HOME:+$ANDROID_HOME/platform-tools:}$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

ws_url="${XLQY_E2E_DEVICE_WS:-ws://127.0.0.1:17631/ws}"

# Logic updates (docs/mobile-redesign.md §13): the E2E build trusts a test
# root key (kept outside the repository) and updates from the harness's local
# mirror; it ships logic build 1 so a test can publish build 2 and up.
dist_bin="$game/dist/target/release/xlqy-dist"
if [ ! -x "$dist_bin" ]; then
  (cd "$game/dist" && CARGO_INCREMENTAL=0 cargo build --release -p xlqy-dist --quiet)
fi
logic_keys="${XLQY_E2E_LOGIC_KEYS:-$HOME/.cache/xlqy/e2e-logic-keys}"
if [ ! -f "$logic_keys/root.key.pub" ]; then
  mkdir -p "$logic_keys"
  chmod 700 "$logic_keys"
  "$dist_bin" keygen --out "$logic_keys/root.key" >/dev/null
  "$dist_bin" keygen --out "$logic_keys/release.key" >/dev/null
fi
export XLQY_ALLOW_DEV_UPDATER=1
export XLQY_LAUNCHER_ROOT_KEYS="$logic_keys/root.key.pub"
export XLQY_DEFAULT_BASE_URL="${XLQY_E2E_LOGIC_MIRROR:-http://127.0.0.1:17640/}"
# No built-in backup mirror: the E2E build never fetches from a real host.
export XLQY_DEFAULT_BACKUP_BASE_URL=""
# Error reports go to the receiver of suite 35; without it to nobody.
export XLQY_SENTRY_DSN="${XLQY_E2E_REPORTS_DSN:-http://e2e@127.0.0.1:17641/1}"
export XLQY_SENTRY_ENVIRONMENT="dev"
version=$(node -p "require('$game/desktop/electron/package.json').version" 2>/dev/null || echo "0.8.26")
sha=$(git -C "$game" rev-parse --short HEAD 2>/dev/null || echo unknown)
release_tag="xlqy@${version}+${sha}"

# Generate packed content-addressed game assets only if neither APK shards nor dist-web/assets exist yet.
if [ ! -f "android/app/src/main/assets/xlqy-assets.idx" ] && [ ! -f "dist-web/assets/content-index.bin" ]; then
  echo "== generate content-addressed game asset packs"
  XLQY_OPS_ENV=/dev/null \
  XLQY_SENTRY_DSN="" \
  XLQY_WEB_MIRROR_BASES="" \
  XLQY_WEB_FALLBACK_ENTRY="" \
    sh "$game/tools/web_assets/build_web_client.sh" --no-app-icon \
      --out "$PWD/dist-web" \
      --ws-url "$ws_url" \
      --server-http-base "https://appassets.androidplatform.net"
fi

echo "== stage XLPK v1 game asset shards + xlqy-update.cfg (0 WASM)"
node scripts/pack-apk.mjs \
  --godot-native \
  --assets "$PWD/dist-web/assets" \
  --out "$PWD/android/app/src/main/assets" \
  --release "$release_tag" \
  --ws-url "$ws_url" \
  --logic-seq 1

echo "== build Rust GDExtension (.so) + Godot main.pck"
sh scripts/prepare-godot-android.sh

echo "== gradle assembleDebug (-PxlqyE2e=true)"
rm -f android/app/build/outputs/apk/debug/app-debug.apk
(cd android && ./gradlew --quiet -PxlqyE2e=true assembleDebug)
ls -lh android/app/build/outputs/apk/debug/app-debug.apk
