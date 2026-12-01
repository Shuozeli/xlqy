#!/bin/sh
# The device-tier E2E APK (docs/mobile-redesign.md §6.7, tier 4): the same
# complete APK as the test build, installed as com.xlqy.mobile.v2e2e (its own
# storage, beside every other XLQY build on the phone) and allowed to open a
# socket to a local test server (XLQY_ALLOW_LOCAL_WS), which the phone reaches
# through `adb reverse`. Never hand it to players.
#
#   JAVA_HOME=<jdk 17> sh scripts/build-e2e-apk.sh
#
# Output: android/app/build/outputs/apk/debug/app-debug.apk. The next
# production test build rebuilds dist/ and the packed assets.
set -eu
cd "$(dirname "$0")/.."
export XLQY_ALLOW_LOCAL_WS=1
export VITE_XLQY_WS_URL="${XLQY_E2E_DEVICE_WS:-ws://127.0.0.1:17631/ws}"
export VITE_XLQY_ATLAS_URL=/static/atlas
echo "== art"; pnpm run art >/dev/null
echo "== build"; pnpm run build >/dev/null
grep -q " ws: wss:" dist/index.html || { echo "CSP does not allow the local test socket" >&2; exit 3; }
echo "== pack"; pnpm run pack:apk | tail -3
echo "== gradle"
# Gradle patches an existing APK in place and can leave a hole of dead bytes.
rm -f android/app/build/outputs/apk/debug/app-debug.apk
(cd android && ./gradlew --quiet -PxlqyE2e=true assembleDebug)
ls -la android/app/build/outputs/apk/debug/app-debug.apk
