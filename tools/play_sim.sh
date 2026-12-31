#!/bin/bash
# Play one declared scene without a client and print what it brought:
#   tools/play_sim.sh new-east        (server/crates/server/tests/fixtures/play/new-east.play.json)
# Without a name it lists the scenes. docs/design/play-simulator.md
set -euo pipefail
cd "$(dirname "$0")/../server"
scenes=crates/server/tests/fixtures/play
if [ $# -eq 0 ]; then
  for file in "$scenes"/*.play.json; do
    printf '%-20s %s\n' "$(basename "$file" .play.json)" "$(sed -n 's/^ *"question": "\(.*\)",$/\1/p' "$file")"
  done
  exit
fi
XLQY_PLAY="$1" cargo test --quiet --release -p xlqy3-server --lib -- \
  session::play_sim::run_a_play --exact --ignored --nocapture | grep -E '^(###|\||$)'
