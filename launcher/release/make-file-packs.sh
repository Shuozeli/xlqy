#!/bin/bash
# The files of a published release that players install from by hand
# (docs/file-packs.md). Reads only; never signs, publishes or deploys anything.
#
#   launcher/release/make-file-packs.sh --site <assembled site> --out <new dir>
#       (--new-assets 2026-12 | --assets <the 素材包 players have>)
#       [--since-build <game build of the release before>]
#       [--channel stable]... [--platform windows-x64]...     (default: stable and beta; both)
#       [--root-pub <root .pub>]...      (default ~/.config/xlqy-release/root-ed25519.key.pub)
#       [--setup-windows <Setup .exe>] [--setup-macos <Setup .dmg>]
#
# Output:
#   仙侣奇缘3-素材包-<word>.xlqy                 art for every platform (only with --new-assets)
#   仙侣奇缘3-程序-<version>-Windows.xlqy, -Mac   the rest of the release
#   仙侣奇缘3-更新-<version>-Windows.xlqy, -Mac   what is new (with --since-build)
#   仙侣奇缘3-安装程序-<version>-Windows.exe, -Mac.dmg   copies of the Setups, if given
#   SHA256SUMS.txt
# XLQY_DIST=<xlqy-dist> uses a built tool.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
SITE=""; OUT=""; SETUP_WIN=""; SETUP_MAC=""; ART=(); SINCE=(); CHANNELS=(); PLATFORMS=(); ROOTS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --site) SITE="$2" ;;
    --out) OUT="$2" ;;
    --new-assets|--assets) ART=("$1" "$2") ;;
    --since-build) SINCE=(--since-build "$2") ;;
    --channel) CHANNELS+=(--channel "$2") ;;
    --platform) PLATFORMS+=(--platform "$2") ;;
    --root-pub) ROOTS+=("$2") ;;
    --setup-windows) SETUP_WIN="$2" ;;
    --setup-macos) SETUP_MAC="$2" ;;
    *) echo "unknown argument $1" >&2; exit 2 ;;
  esac
  shift 2
done
[ -n "$SITE" ] && [ -n "$OUT" ] && [ ${#ART[@]} = 2 ] || { sed -n '2,21p' "$0"; exit 2; }
[ -d "$SITE/v1" ] || { echo "not a site: $SITE (no v1/)" >&2; exit 1; }
[ ! -e "$OUT" ] || { echo "$OUT already exists" >&2; exit 1; }
[ ${#ROOTS[@]} -gt 0 ] || ROOTS=("$HOME/.config/xlqy-release/root-ed25519.key.pub")
[ ${#CHANNELS[@]} -gt 0 ] || CHANNELS=(--channel stable --channel beta)
[ ${#PLATFORMS[@]} -gt 0 ] || PLATFORMS=(--platform windows-x64 --platform macos-arm64)
ROOT_ARGS=()
for root in "${ROOTS[@]}"; do
  case "$root" in *.pub) ;; *) echo "refusing: $root is not a .pub file" >&2; exit 1 ;; esac
  [ -f "$root" ] || { echo "missing root public key $root" >&2; exit 1; }
  ROOT_ARGS+=(--root-pub "$root")
done
for setup in "$SETUP_WIN" "$SETUP_MAC"; do
  [ -z "$setup" ] || [ -f "$setup" ] || { echo "no Setup at $setup" >&2; exit 1; }
done
DIST="${XLQY_DIST:-$REPO/dist/target/release/xlqy-dist}"
if ! "$DIST" file-packs --help > /dev/null 2>&1; then
  [ -z "${XLQY_DIST:-}" ] || { echo "$DIST has no file-packs command" >&2; exit 1; }
  (cd "$REPO/dist" && CARGO_INCREMENTAL=0 cargo build --release -p xlqy-dist)
fi
PRINTED=$("$DIST" file-packs --site "$SITE" "${ROOT_ARGS[@]}" "${CHANNELS[@]}" "${PLATFORMS[@]}" "${ART[@]}" ${SINCE[@]+"${SINCE[@]}"} --out "$OUT")
echo "$PRINTED"
VERSION=$(ls "$OUT" | sed -n 's/^仙侣奇缘3-程序-\(.*\)-[A-Za-z]*\.xlqy$/\1/p' | head -1)
[ -z "$SETUP_WIN" ] || cp "$SETUP_WIN" "$OUT/仙侣奇缘3-安装程序-$VERSION-Windows.exe"
[ -z "$SETUP_MAC" ] || cp "$SETUP_MAC" "$OUT/仙侣奇缘3-安装程序-$VERSION-Mac.dmg"
(cd "$OUT" && shasum -a 256 仙侣奇缘3-* > SHA256SUMS.txt && ls -l && cat SHA256SUMS.txt)
