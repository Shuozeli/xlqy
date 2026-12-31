#!/bin/sh
# Checks the rules and plays their test. Needs promtool ($PROMTOOL).
set -eu
cd "$(dirname "$0")"
promtool=${PROMTOOL:-promtool}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() { echo "FAILED: $1" >&2; exit 1; }
alerts=$(grep -c '^ *- alert: ' prometheus-rules.yaml)
[ "$(grep -c '^ *- alert: 仙侣奇缘' prometheus-rules.yaml)" = "$alerts" ] || fail "a name without 仙侣奇缘"
[ "$(grep -A1 '^ *summary: ' prometheus-rules.yaml | grep -c '仙侣奇缘：')" = "$alerts" ] || fail "a summary without 仙侣奇缘"
! grep -E '仙侣奇缘' prometheus-rules.yaml | grep -v '^ *#' | grep '[<>&]' || fail "a text with a character of HTML"

# promtool reads a plain rule file: what stands under `spec` of the resource.
sed -n '/^  groups:/,$p' prometheus-rules.yaml | sed 's/^  //' > "$work/rules.yaml"
cp prometheus-rules.test.yaml "$work/test.yaml"
"$promtool" check rules "$work/rules.yaml"
"$promtool" test rules "$work/test.yaml"
