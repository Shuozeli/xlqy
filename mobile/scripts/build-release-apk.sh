#!/bin/sh
# Build the native Godot 4.7 + Rust GDExtension release APK (`com.xlqy.mobile`, "仙侣奇缘2"):
# zero WebView, zero WASM — bundles 16KB-aligned `libxlqy_godot.so`, `main.pck`,
# and every game asset as offline XLPK v1 shards (the APK is complete; the app
# never downloads resources, docs/mobile-redesign.md §0).
#
# Output: android/app/build/outputs/apk/release/app-release.apk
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

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

ws_url="${XLQY_GAME_WS_URL:-wss://game.example.com/ws}"

# The release key lives outside the repository; see docs/mobile-redesign.md.
if [ -z "${XLQY_ANDROID_KEYSTORE:-}" ] || [ ! -f "$XLQY_ANDROID_KEYSTORE" ]; then
  echo "error: XLQY_ANDROID_KEYSTORE must name the release keystore (never the debug key)" >&2
  exit 1
fi
if [ -z "${XLQY_ANDROID_KEYSTORE_PASSWORD:-}" ]; then
  echo "error: XLQY_ANDROID_KEYSTORE_PASSWORD is not set" >&2
  exit 1
fi
if [ ! -f "$game/app-icon/out/android/res/mipmap-anydpi-v26/ic_launcher.xml" ]; then
  echo "error: no app icon: run tools/app_icon/make.py (see its README.md)" >&2
  exit 1
fi
# Logic updates (docs/mobile-redesign.md §13): the root public key(s) the
# updater trusts, the mirror it fetches from, and the dist build of the logic
# this APK ships (published as game/android-* on the `android` channel).
: "${XLQY_LAUNCHER_ROOT_KEYS:?the release root public key(s), as for the desktop launcher}"
: "${XLQY_DEFAULT_BASE_URL:?the logic update mirror}"
: "${XLQY_LOGIC_SEQ:?the dist build of the logic shipped in this APK}"
case "${XLQY_ANDROID_CERT_SHA256:-}" in
  [0-9a-f]*) ;;
  *)
    echo "error: XLQY_ANDROID_CERT_SHA256 must hold the release certificate's SHA-256 (lowercase hex)" >&2
    exit 1
    ;;
esac

version=$(node -p "require('$game/desktop/electron/package.json').version" 2>/dev/null || echo "0.8.26")
sha=$(git -C "$game" rev-parse --short HEAD 2>/dev/null || echo unknown)
release_tag="xlqy@${version}+${sha}"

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

echo "== stage XLPK v1 game asset shards + release config ($release_tag, 0 WASM)"
node scripts/pack-apk.mjs \
  --godot-native \
  --assets "$PWD/dist-web/assets" \
  --out "$PWD/android/app/src/main/assets" \
  --release "$release_tag" \
  --ws-url "$ws_url" \
  --logic-seq "$XLQY_LOGIC_SEQ"

echo "== build Rust GDExtension (.so) + Godot main.pck"
sh scripts/prepare-godot-android.sh

echo "== gradle assembleRelease (com.xlqy.mobile)"
rm -f android/app/build/outputs/apk/release/app-release.apk
(cd android && ./gradlew --quiet assembleRelease)
ls -lh android/app/build/outputs/apk/release/app-release.apk

echo "== verify the signature"
apksigner=""
for tools in "$ANDROID_HOME"/build-tools/*/; do
  if [ -x "${tools}apksigner" ]; then apksigner="${tools}apksigner"; fi
done
[ -n "$apksigner" ] || { echo "error: no apksigner under $ANDROID_HOME/build-tools" >&2; exit 1; }
signed=$("$apksigner" verify --print-certs android/app/build/outputs/apk/release/app-release.apk |
  sed -n 's/^Signer #1 certificate SHA-256 digest: //p')
if [ "$signed" != "$XLQY_ANDROID_CERT_SHA256" ]; then
  echo "error: the APK is signed by certificate '$signed', not the release certificate" >&2
  exit 1
fi
echo "signed by the release certificate $signed"

