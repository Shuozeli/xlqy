#!/usr/bin/env bash
set -euo pipefail

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to an authenticated Web client URL}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-learning-pwright/latest}
if [[ $output_dir != /* ]]; then
  output_dir="$PWD/$output_dir"
fi
state_root="${output_dir}-pwright-state-$$"

exec uv run python client/test/assistant-learning-pwright.py \
  --url "$XLQY_PLAYER_URL" \
  --work-dir "$state_root" \
  --out "$output_dir"
