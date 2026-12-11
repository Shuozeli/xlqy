#!/bin/sh
# Content hash of the server's `data/` directory (16 hex digits): the 单机版
# data version (docs/mobile-redesign.md §15). It depends only on the file
# paths and bytes, so an unchanged `data/` keeps its hash (and the phone keeps
# its unpacked copy) across builds.
#
#   sh scripts/offline-data-hash.sh <data-dir>
set -eu
data="${1:?data directory}"
if command -v sha256sum >/dev/null 2>&1; then
  sum() { sha256sum "$@"; }
else
  sum() { shasum -a 256 "$@"; }
fi
cd "$data"
find . -type f ! -name .DS_Store -print0 | LC_ALL=C sort -z | xargs -0 sh -c 'if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi' sh | sum | cut -c1-16
