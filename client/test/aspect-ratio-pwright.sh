#!/bin/zsh
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

if (( $# < 2 )); then
  print -u2 "usage: $0 <game-url> <output-directory>"
  exit 2
fi

game_url=$1
output_dir=${2:A}
mkdir -p "$output_dir/pwright-state"
cd "$output_dir/pwright-state"

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status
pw=(pwright --cdp "$xlqy_cdp_url")

# Arrange: load the production WASM inside the dedicated Chrome profile.
"${pw[@]}" open "$game_url"
"${pw[@]}" wait-until 'window.xlqy_ready === true' --timeout 120000

# Act: sample the browser viewport, fixed game frame, and Bevy canvas rectangles.
layout=$("${pw[@]}" eval 'JSON.stringify((() => {
  const frame = document.querySelector("#game-frame").getBoundingClientRect();
  const canvas = document.querySelector("#game").getBoundingClientRect();
  return {
    viewport: [innerWidth, innerHeight],
    frame: [frame.x, frame.y, frame.width, frame.height],
    canvas: [canvas.x, canvas.y, canvas.width, canvas.height],
    bodyBackground: getComputedStyle(document.body).backgroundColor
  };
})())' | jq -r .)
print -r -- "$layout" > "$output_dir/layout.json"

# Assert: rendering remains 4:3, centered, canvas-clipped, and surrounded by black.
print -r -- "$layout" | jq -e '
  def near($a; $b; $epsilon): (($a - $b) | fabs) <= $epsilon;
  (.viewport[0] / .viewport[1]) as $viewport_ratio |
  (.frame[2] / .frame[3]) as $frame_ratio |
  (near($frame_ratio; (4 / 3); 0.001)) and
  (near(.frame[0] * 2 + .frame[2]; .viewport[0]; 1.0)) and
  (near(.frame[1] * 2 + .frame[3]; .viewport[1]; 1.0)) and
  (near(.canvas[0]; .frame[0]; 0.5)) and
  (near(.canvas[1]; .frame[1]; 0.5)) and
  (near(.canvas[2]; .frame[2]; 0.5)) and
  (near(.canvas[3]; .frame[3]; 0.5)) and
  (.bodyBackground == "rgb(0, 0, 0)") and
  (if $viewport_ratio > (4 / 3)
   then near(.frame[3]; .viewport[1]; 1.0) and (.frame[0] > 0)
   elif $viewport_ratio < (4 / 3)
   then near(.frame[2]; .viewport[0]; 1.0) and (.frame[1] > 0)
   else true
   end)
' >/dev/null

"${pw[@]}" screenshot --filename "$output_dir/aspect-ratio.png"
"${pw[@]}" close
print "Pwright aspect-ratio E2E passed: $output_dir"
