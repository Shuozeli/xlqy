#!/bin/sh
# Re-create the gallery stills, the hero picture and the video poster in
# site/static/img/. Outputs are small WebP files committed to the repo, so a
# normal site build never needs ffmpeg.
#
#   sh site/tools/extract_media.sh <takes-dir> <site-video.mp4>
#
# <takes-dir> holds the recordings of the desktop client (1920x1440): nfshi1,
# nfdao1, nfru1, nfboss1 (fights), nequip (clothes, mounts, workshop) and
# ntour (every window once).
set -eu
TAKES=${1:?usage: extract_media.sh <takes-dir> <site-video.mp4>}
VIDEO=${2:?usage: extract_media.sh <takes-dir> <site-video.mp4>}
HERE=$(cd "$(dirname "$0")/.." && pwd)
OUT="$HERE/static/img"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT/shots"

still() { # take second file
  ffmpeg -nostdin -v error -y -ss "$2" -i "$TAKES/$1.mp4" -frames:v 1 "$TMP/$3.png"
}

# name take seconds
while read -r name take at; do
  [ -n "$name" ] || continue
  still "$take" "$at" "$name"
  cwebp -quiet -q 72 -m 6 -resize 1280 960 "$TMP/$name.png" -o "$OUT/shots/$name.webp"
  cwebp -quiet -q 66 -m 6 -resize 480 360 "$TMP/$name.png" -o "$OUT/shots/$name-s.webp"
done <<LIST
shi nfshi1 10
dao nfdao1 12
ru nfru1 12
boss nfboss1 38
ride ntour 61
fashion nequip 92
mount nequip 138
workshop nequip 172
map ntour 44
hunting ntour 73
altar ntour 88
activity ntour 104
assistant ntour 136
LIST

# Behind the title: the middle of the picture, without the game's own windows.
still ntour 61 hero
cwebp -quiet -q 60 -m 6 -crop 370 330 1180 740 -resize 1600 0 "$TMP/hero.png" -o "$OUT/hero.webp"

ffmpeg -nostdin -v error -y -ss 26 -i "$VIDEO" -frames:v 1 "$TMP/poster.png"
cwebp -quiet -q 60 -m 6 -resize 1280 720 "$TMP/poster.png" -o "$OUT/video-poster.webp"
