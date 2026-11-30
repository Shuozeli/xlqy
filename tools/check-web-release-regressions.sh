#!/usr/bin/env bash
# Native release gate for one explicit asset package. Browser E2E is separate:
# this does not prove HTTP delivery, rendered actors, or UI interactions.
set -euo pipefail

typed_map=''
asset_root=${1-}
if [[ $# == 1 && "$asset_root" == /* && -d "$asset_root/maps" ]]; then
  typed_map=$(find "$asset_root/maps" -maxdepth 1 -type f -name '*.fbs' -print -quit)
fi
if [[ $# != 1 || "$asset_root" != /* || ! -d "$asset_root/maps" || -z "$typed_map" \
      || ! -f "$asset_root/enemies/manifest.json" \
      || ! -f "$asset_root/asset-registry.json" ]]; then
  printf 'Usage: bash tools/check-web-release-regressions.sh /absolute/package/assets\n' >&2
  printf 'The complete server asset root must contain maps/*.fbs, enemies/manifest.json, and asset-registry.json.\n' >&2
  exit 2
fi

task_repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
export XLQY_TEST_ASSETS
XLQY_TEST_ASSETS=$(cd -- "$asset_root" && pwd -P)
export CARGO_INCREMENTAL=0
cd -- "$task_repo/server"

printf 'Checking Web release against assets: %s\n' "$XLQY_TEST_ASSETS"
# The default server suite includes every FBS map and referenced PNG; do not
# replace it with only handpicked login-map fixtures or an --ignored lane.
cargo test --release --offline -j2 -p xlqy3-server --lib
# `xlqy-map-compiler` keeps its assertions in the library target. Running the
# whole package also launches an empty `src/main.rs` test binary; on macOS that
# redundant executable can spend minutes blocked in security assessment while
# adding zero coverage.
cargo test --release --offline -j2 -p xlqy-map-compiler --lib
cargo test --release --offline -j2 -p xlqy3-server --test runtime_json_ratchet
