#!/bin/sh
# Runs ON the dist mirror host (root), installed as /usr/local/sbin/xlqy-dist-sync
# by dist/deploy/sync-dist-mirror.sh. Builds a tree /srv/xlqy-dist/<rel>_<UTC> from
#   <incoming>/SHA256SUMS        every file of the new release (sha256  ./path)
#   <incoming>/KEEP.SHA256SUMS   blobs/manifests of the previous release to keep
#   <incoming>/files/...         files that must not come from Cloudflare (new
#                                pointers + keys before the flip, old-only blobs)
# Each file is taken from (1) <incoming>/files, (2) an existing tree (hard
# link, same digest), (3) $CDN (Cloudflare Pages). Every file is SHA-256
# checked, then `current` is swapped atomically. Kept afterwards: the new tree
# and the newest tree of a different release (the previous release); older
# trees and older trees of the same release (pointer-only republish) go.
# Re-running for the release that is already live builds a fresh tree too, so
# the live tree is never modified or removed before the switch.
# Optional: RATE=<curl --limit-rate value> caps each Cloudflare download.
set -eu
REL=$1; IN=$2; CDN=${CDN:?CDN base url}
case $REL in *_*|*/*|"") echo "bad release name" >&2; exit 2;; esac
ROOT=/srv/xlqy-dist; CUR=$ROOT/current
mkdir -p "$ROOT"
exec 9>"$ROOT/.lock"; flock -n 9 || { echo "another sync is running" >&2; exit 1; }
TREE=${REL}_$(date -u +%Y%m%dT%H%M%SZ); NEW=$ROOT/.build-$TREE
rm -rf "$ROOT"/.build-*; mkdir -p "$NEW"
LIMIT=${RATE:+--limit-rate $RATE}
fetch() { # sha path
  dst=$NEW/$2; mkdir -p "$(dirname "$dst")"
  if [ -f "$IN/files/$2" ] && [ "$(sha256sum < "$IN/files/$2" | cut -c1-64)" = "$1" ]; then cp "$IN/files/$2" "$dst"; return; fi
  for t in "$CUR" "$ROOT"/rel-*; do
    [ -f "$t/$2" ] || continue
    if [ "$(sha256sum < "$t/$2" | cut -c1-64)" = "$1" ]; then ln "$(readlink -f "$t/$2")" "$dst"; return; fi
  done
  n=0; while [ $n -lt 5 ]; do
    # shellcheck disable=SC2086
    if curl -fsS --retry 2 -m 900 $LIMIT -o "$dst" "$CDN/$2" && [ "$(sha256sum < "$dst" | cut -c1-64)" = "$1" ]; then return; fi
    n=$((n+1)); sleep 2; done
  echo "FAILED $2" >&2; return 1
}
cat "$IN/SHA256SUMS" "$IN/KEEP.SHA256SUMS" 2>/dev/null | sed 's|  \./|  |' | sort -u -k2 | while read -r sha path; do fetch "$sha" "$path"; done
chmod -R a+rX "$NEW"
# verify again, every file
cat "$IN/SHA256SUMS" "$IN/KEEP.SHA256SUMS" 2>/dev/null | sed 's|  \./|  |' | (cd "$NEW" && sha256sum -c --quiet -) || { echo "VERIFY FAILED" >&2; exit 1; }
PREV=$(readlink "$CUR" 2>/dev/null || true)
mv "$NEW" "$ROOT/$TREE"
ln -sfn "$TREE" "$ROOT/.current.new" && mv -T "$ROOT/.current.new" "$CUR"
# previous release = newest tree whose release differs from $REL
KEEP=$(ls -1d "$ROOT"/rel-*_* 2>/dev/null | xargs -r -n1 basename | grep -v "^${REL}_" | sort -t_ -k2 | tail -n1 || true)
for d in "$ROOT"/rel-*; do [ -e "$d" ] || continue; b=$(basename "$d"); [ "$b" = "$TREE" ] || [ "$b" = "$KEEP" ] || rm -rf "$d"; done
echo "PUBLISHED $TREE (was: ${PREV:-none}; kept previous release: ${KEEP:-none}) $(find "$ROOT/$TREE" -type f | wc -l) files $(du -sh "$ROOT/$TREE" | cut -f1); all trees $(du -sh "$ROOT" | cut -f1)"
