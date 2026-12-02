#!/usr/bin/env bash
# Device tier (docs/mobile-redesign.md §6.7, tier 4): the panels and flows reviews on a
# phone over adb, in the E2E APK (scripts/build-e2e-apk.sh), against a
# throwaway local server (own temp SQLite file) that the phone reaches through
# `adb reverse` (web-companion/test/e2e/facade/run.sh). The panels review
# resumes a seeded resume-token account; the flows review registers an
# account it makes up on that throwaway server.
#
#   ADB=<adb> XLQY_ANDROID_SERIAL=<serial from adb devices> \
#   [XLQY_E2E_APK=android/app/build/outputs/apk/debug/app-debug.apk] \
#   [XLQY_REVIEW_OUT=<dir>] [XLQY_REVIEWS="panels flows"] test/review/run-android.sh
#
# XLQY_E2E_APK installs (or updates) the E2E app first. The app keeps its own
# storage, so the test account never touches another XLQY build's login.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
mobile="$(cd "$here/../.." && pwd)"
game="$(cd "$mobile/.." && pwd)"
adb="${ADB:-adb}"
serial="${XLQY_ANDROID_SERIAL:?set XLQY_ANDROID_SERIAL (adb devices)}"

if [[ -n "${XLQY_E2E_APK:-}" ]]; then
  "$adb" -s "$serial" install -r "$XLQY_E2E_APK" >/dev/null
fi

export ADB="$adb" XLQY_ANDROID_SERIAL="$serial"
export XLQY_E2E_BIND=127.0.0.1                       # adb reverse ends on the host's loopback
export XLQY_WEB_ORIGINS=https://appassets.androidplatform.net   # the app origin
export XLQY_PAGE=https://appassets.androidplatform.net
export XLQY_E2E_FACADE="$mobile/src/generated/facade"
# Each review gets its own throwaway server and SQLite file. XLQY_REVIEWS picks them.
out="${XLQY_REVIEW_OUT:-$mobile/test-artifacts/android}"
status=0
for review in ${XLQY_REVIEWS:-panels flows}; do
  echo "== $review-review on $serial"
  XLQY_E2E_SCRIPT="$here/$review-review.mjs" XLQY_REVIEW_OUT="$out/$review" \
    "$game/web-companion/test/e2e/facade/run.sh" || status=1
done
exit $status
