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
    sh "$game/tools/web_assets/build_web_client.sh" \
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
  --update-origins ""

echo "== build Rust GDExtension (.so) + Godot main.pck"
sh scripts/prepare-godot-android.sh

echo "== gradle assembleDebug (-PxlqyE2e=true)"
rm -f android/app/build/outputs/apk/debug/app-debug.apk
(cd android && ./gradlew --quiet -PxlqyE2e=true assembleDebug)
ls -lh android/app/build/outputs/apk/debug/app-debug.apk
