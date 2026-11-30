#!/bin/sh
# Re-create the gallery stills and the video poster in site/static/img/.
# Inputs: the raw gameplay clips the progress ad was cut from (CLIPS dir) and
# the 720p ad itself. Outputs are small WebP files committed to the repo, so a
# normal site build never needs ffmpeg.
#
#   sh site/tools/extract_media.sh <clips-dir>
#
# <clips-dir> holds capture.mp4 gather.mp4 hangzhou-ride.mp4 mine.mp4
# qixing.mp4 trial-ride.mp4 (1440x1080 captures of the desktop client).
set -eu
CLIPS=${1:?usage: extract_media.sh <clips-dir>}
HERE=$(cd "$(dirname "$0")/.." && pwd)
REPO=$(cd "$HERE/.." && pwd)
OUT="$HERE/static/img"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT/shots"

# name clip seconds
while read -r name clip at; do
  [ -n "$name" ] || continue
  ffmpeg -nostdin -v error -y -ss "$at" -i "$CLIPS/$clip.mp4" -frames:v 1 "$TMP/$name.png"
  cwebp -quiet -q 60 -m 6 -resize 960 720 "$TMP/$name.png" -o "$OUT/shots/$name.webp"
  cwebp -quiet -q 62 -m 6 -resize 480 360 "$TMP/$name.png" -o "$OUT/shots/$name-s.webp"
done <<LIST
hangzhou hangzhou-ride 5
capture capture 4.5
gather gather 6
mine mine 6.5
qixing-a qixing 8
qixing-b qixing 24
trial-a trial-ride 3
trial-b trial-ride 12
LIST

# Hero background: one wide, dim frame.
ffmpeg -nostdin -v error -y -ss 12 -i "$CLIPS/trial-ride.mp4" -frames:v 1 "$TMP/hero.png"
cwebp -quiet -q 55 -m 6 -resize 1200 900 "$TMP/hero.png" -o "$OUT/hero.webp"

# Video poster from the 720p ad (title card).
ffmpeg -nostdin -v error -y -ss 3 -i "$REPO/docs/media/xlqy-progress-ad-720p.mp4" -frames:v 1 "$TMP/poster.png"
cwebp -quiet -q 65 -m 6 -resize 1280 720 "$TMP/poster.png" -o "$OUT/video-poster.webp"
ls -l "$OUT" "$OUT/shots"
