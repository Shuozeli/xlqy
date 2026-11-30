#!/bin/sh
# Release server build for the desktop package, in a separate target directory
# so ordinary dev builds are untouched. `--remap-path-prefix`
# (tools/release_rustflags.sh) rewrites this checkout, the home directory,
# Cargo home and rustup home to neutral prefixes so shipped binaries do not
# embed the developer's home directory in panic messages.
#
#   sh desktop/electron/build_release_server.sh <target-dir>
# Output: <target-dir>/server/release/server
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd -P)"
out="$1"
mkdir -p "$out"
out="$(cd "$out" && pwd -P)"
. "$root/tools/release_rustflags.sh"
xlqy_release_rustflags "$root"
export CARGO_INCREMENTAL=0
(cd "$root/server" && CARGO_TARGET_DIR="$out/server" cargo build --release -p xlqy3-server --bin server)
echo "built: $out/server/release/server"
# The static login catalogue the desktop content ships beside the client
# (assets/catalogue/<locale>.fbs, copied by package.js with assets/). The
# bundled server encodes the same frames from the same data/, so desktop
# logins skip the ~1.9 MB in-band catalogue.
"$out/server/release/server" --data "$root/data" --export-catalogue "$root/assets"
