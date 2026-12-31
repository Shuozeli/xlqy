#!/bin/bash
# Offline "full package" (完整版) of a published release: Setup + the
# release's own signed files, one zip per platform (docs/offline-bundle.md).
# Builds only; never signs, publishes or deploys anything.
#
#   launcher/release/make-offline-bundle.sh --site <assembled site> --out <dir>
#       [--channel stable] [--platform all|macos-arm64|windows-x64]
#       [--root-pub <root .pub>]...      (default ~/.config/xlqy-release/root-ed25519.key.pub)
#       [--setup-macos <XLQY Launcher.app>] [--setup-windows <XLQY Launcher.exe>]
#       [--keep-stage]
#
# <site> is the release build directory (`xlqy-dist assemble` output, e.g.
# ~/xlqy-dist-sites/rel-0.7.0) or a downloaded copy with the same layout.
# The Setup is, by default, the channel's own launcher build taken out of
# the payload (byte-exact, verified); it must be a launcher that reads
# payloads (build 3+; checked). --setup-* overrides it (tests).
# Output, per platform:
#   <out>/XLQY-<game version>-完整版-Windows.zip   XLQY-<v>-Windows/{XLQY-Setup.exe, xlqy-payload/, README.txt}
#   <out>/XLQY-<game version>-完整版-macOS.zip     XLQY-<v>-macOS/{XLQY 安装程序.app (payload in Contents/Resources), README.txt}
#   <out>/SHA256SUMS.txt
# A bundle of 4 GiB or more becomes several archives (…-Windows-1.zip, -2.zip)
# with the same top folder; only the first has the Setup (split_payload.py).
# Big scratch (hard links into <site> where possible) lives in <out>/.stage-*
# and is removed unless --keep-stage.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
SITE=""; OUT=""; CHANNEL=stable; PLATFORM=all; KEEP=0
SETUP_MAC=""; SETUP_WIN=""; ROOTS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --site) SITE="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    --channel) CHANNEL="$2"; shift 2 ;;
    --platform) PLATFORM="$2"; shift 2 ;;
    --root-pub) ROOTS+=("$2"); shift 2 ;;
    --setup-macos) SETUP_MAC="$2"; shift 2 ;;
    --setup-windows) SETUP_WIN="$2"; shift 2 ;;
    --keep-stage) KEEP=1; shift ;;
    *) echo "unknown argument $1" >&2; exit 2 ;;
  esac
done
[ -n "$SITE" ] && [ -n "$OUT" ] || { sed -n '2,22p' "$0"; exit 2; }
[ -d "$SITE/v1" ] || { echo "not a site: $SITE (no v1/)" >&2; exit 1; }
[ ${#ROOTS[@]} -gt 0 ] || ROOTS=("$HOME/.config/xlqy-release/root-ed25519.key.pub")
ROOT_ARGS=()
for r in "${ROOTS[@]}"; do
  case "$r" in *.pub) ;; *) echo "refusing: $r is not a .pub file" >&2; exit 1 ;; esac
  [ -f "$r" ] || { echo "missing root public key $r" >&2; exit 1; }
  ROOT_ARGS+=(--root-pub "$r")
done
case "$PLATFORM" in
  all) PLATFORMS=(windows-x64 macos-arm64) ;;
  windows-x64|macos-arm64) PLATFORMS=("$PLATFORM") ;;
  *) echo "unknown platform $PLATFORM" >&2; exit 2 ;;
esac
DIST="${XLQY_DIST:-$REPO/dist/target/release/xlqy-dist}"
if [ ! -x "$DIST" ] || ! "$DIST" offline-payload --help > /dev/null 2>&1; then
  (cd "$REPO/dist" && CARGO_INCREMENTAL=0 cargo build --release -p xlqy-dist)
  DIST="$REPO/dist/target/release/xlqy-dist"
fi
SUPPORT_TAG="xlqy-offline-payload-support-1"   # launcher-core offline::SUPPORT_TAG
MAX_BYTES=$((4 * 1024 * 1024 * 1024 - 1))
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
kv() { grep "^$1=" "$2" | head -1 | cut -d= -f2-; }
cleanup() { [ "$KEEP" = 1 ] || rm -rf "$OUT"/.stage-*; rm -f "$OUT/SHA256SUMS.txt.new" "$OUT"/*.zip.partial; }
trap cleanup EXIT

readme() { # readme <platform> <version> <file> <archives>   (UTF-8 with BOM: Windows Notepad)
  printf '\xef\xbb\xbf' > "$3"
  if [ "$1" = windows-x64 ] && [ "$4" != 1 ]; then
    cat >> "$3" <<EOF
仙侣奇缘2 完整版安装包（游戏 $2，Windows，共 $4 个压缩包）

1. 把 $4 个压缩包都下载到同一个文件夹，每一个都解压（右键 → “全部解压缩”），
   解压出的文件夹不要改名、不要分开放。不要在压缩包里直接双击运行。
2. 打开第 1 个压缩包解压出的文件夹，双击 XLQY-Setup.exe。
   如果出现“Windows 已保护你的电脑”，点“更多信息” → “仍要运行”。
3. 游戏直接从解压出的文件安装，不需要下载（所有文件都会按官方签名校验）。
   少了一个压缩包时，缺的部分会从网上下载。
   安装时会在你的电脑上转换图片，要等一会儿，请不要关掉窗口。
   安装时请留出约 25 GB；安装完成后，可以删除解压出的文件夹和压缩包。
4. 以后的更新由启动器自动完成，只下载有变化的文件。
EOF
  elif [ "$1" = windows-x64 ]; then
    cat >> "$3" <<EOF
仙侣奇缘2 完整版安装包（游戏 $2，Windows）

1. 先把整个压缩包解压（右键 → “全部解压缩”）。不要在压缩包里直接双击运行，
   否则安装程序看不到旁边的 xlqy-payload 文件夹，会改为从网上下载。
2. 打开解压出的文件夹，双击 XLQY-Setup.exe。
   如果出现“Windows 已保护你的电脑”，点“更多信息” → “仍要运行”。
3. 游戏直接从 xlqy-payload 安装，不需要下载（所有文件都会按官方签名校验）。
   安装完成后，可以删除解压出的文件夹和压缩包。
4. 以后的更新由启动器自动完成，只下载有变化的文件。
EOF
  else
    cat >> "$3" <<EOF
仙侣奇缘2 完整版安装包（游戏 $2，macOS Apple 芯片）

1. 双击压缩包解压，得到“XLQY 安装程序.app”。
2. 双击打开。若提示“无法验证开发者”：点“完成”，然后打开 系统设置 → 隐私与安全性，
   在底部点“仍要打开”，输入登录密码，再点“打开”。只需一次。
3. 游戏直接从安装程序内附带的文件安装，不需要下载（所有文件都会按官方签名校验）。
   安装完成后，可以删除安装程序和压缩包。
4. 以后的更新由启动器自动完成，只下载有变化的文件。
EOF
  fi
  [ "$1" = windows-x64 ] && perl -i -pe 's/\n/\r\n/' "$3"
  return 0
}

: > "$OUT/SHA256SUMS.txt.new"
for P in "${PLATFORMS[@]}"; do
  STAGE="$OUT/.stage-$P"
  rm -rf "$STAGE"; mkdir -p "$STAGE"
  echo "== $P: payload"
  "$DIST" offline-payload --site "$SITE" "${ROOT_ARGS[@]}" --channel "$CHANNEL" --platform "$P" \
    --out "$STAGE/payload" --extract-launcher "$STAGE/launcher" | tee "$STAGE/payload.txt"
  VER="$(kv game_version "$STAGE/payload.txt")"
  case "$VER" in ""|*/*|*..*) echo "bad game version '$VER'" >&2; exit 1 ;; esac
  if [ "$P" = windows-x64 ]; then
    SETUP="${SETUP_WIN:-$STAGE/launcher/XLQY Launcher.exe}"; BIN="$SETUP"
    NAME="XLQY-$VER-Windows"; ZIP="$OUT/XLQY-$VER-完整版-Windows.zip"
  else
    SETUP="${SETUP_MAC:-$STAGE/launcher/XLQY Launcher.app}"; BIN="$SETUP/Contents/MacOS/xlqy-launcher"
    NAME="XLQY-$VER-macOS"; ZIP="$OUT/XLQY-$VER-完整版-macOS.zip"
  fi
  [ -f "$BIN" ] || { echo "no Setup program at $SETUP" >&2; exit 1; }
  if ! LC_ALL=C grep -qa "$SUPPORT_TAG" "$BIN"; then
    echo "FAIL: $SETUP cannot read offline payloads (channel launcher build $(kv launcher_build_seq "$STAGE/payload.txt"));" >&2
    echo "      publish a launcher build 3+ to '$CHANNEL' first, or pass --setup-$( [ "$P" = windows-x64 ] && echo windows || echo macos )" >&2
    exit 1
  fi
  ROOT="$STAGE/root/$NAME"; mkdir -p "$ROOT"
  if [ "$P" = windows-x64 ]; then
    cp "$SETUP" "$ROOT/XLQY-Setup.exe"
    mv "$STAGE/payload" "$ROOT/xlqy-payload"
  else
    APP="$ROOT/XLQY 安装程序.app"
    cp -R "$SETUP" "$APP"
    mv "$STAGE/payload" "$APP/Contents/Resources/xlqy-payload"
    # Ad-hoc re-sign: the payload is now a sealed resource of the bundle
    # (a quarantined app is translocated with its contents).
    codesign --force --sign - "$APP"
    codesign --verify --deep --strict "$APP"
  fi
  if [ "$P" = windows-x64 ]; then PAYLOAD="$ROOT/xlqy-payload"; else PAYLOAD="$APP/Contents/Resources/xlqy-payload"; fi
  PARTS=$(python3 -I "$HERE/split_payload.py" "$PAYLOAD" "$STAGE/part" "$NAME" "${XLQY_BUNDLE_PART_BYTES:-$((MAX_BYTES - 64 * 1024 * 1024))}")
  [ "$PARTS" = 1 ] || [ "$P" = windows-x64 ] || { echo "FAIL: only the Windows bundle can be split" >&2; exit 1; }
  readme "$P" "$VER" "$ROOT/README.txt" "$PARTS"
  echo "== $P: zip"
  for N in $(seq "$PARTS"); do
    if [ "$PARTS" = 1 ]; then FILE="$ZIP"; else FILE="${ZIP%.zip}-$N.zip"; fi
    FROM="$STAGE/root"; [ "$N" = 1 ] || FROM="$STAGE/part-$N"
    rm -f "$FILE"
    python3 -I "$HERE/zip_bundle.py" $( [ "$P" = macos-arm64 ] && echo --unix ) "$FROM" "$NAME" "$FILE"
    SIZE=$(stat -f %z "$FILE" 2>/dev/null || stat -c %s "$FILE")
    [ "$SIZE" -le "$MAX_BYTES" ] || { echo "FAIL: $FILE is $SIZE bytes (>= 4 GiB)" >&2; exit 1; }
    SHA=$(shasum -a 256 "$FILE" | cut -d' ' -f1)
    echo "$SHA  $(basename "$FILE")" >> "$OUT/SHA256SUMS.txt.new"
    echo "bundle=$FILE"
    GIB=$(printf "%.2f" "$(echo "scale=4; $SIZE / 1073741824" | bc)")
    echo "bundle_size=$SIZE"
    echo "bundle_gib=$GIB"
    echo "bundle_sha256=$SHA"
  done
  echo "game_version=$VER game_build_seq=$(kv game_build_seq "$STAGE/payload.txt") launcher_build_seq=$(kv launcher_build_seq "$STAGE/payload.txt") blobs=$(kv blobs "$STAGE/payload.txt")"
  [ "$KEEP" = 1 ] || rm -rf "$STAGE"
done
# Keep sums of bundles from earlier runs for other platforms.
if [ -f "$OUT/SHA256SUMS.txt" ]; then
  while read -r line; do
    f="${line#*  }"
    grep -qF "  $f" "$OUT/SHA256SUMS.txt.new" || { [ -f "$OUT/$f" ] && echo "$line" >> "$OUT/SHA256SUMS.txt.new"; }
  done < "$OUT/SHA256SUMS.txt"
fi
mv "$OUT/SHA256SUMS.txt.new" "$OUT/SHA256SUMS.txt"
cat "$OUT/SHA256SUMS.txt"
