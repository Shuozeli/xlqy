#!/bin/sh
# Publish an assembled dist site to the static dist mirror (a backup download
# node for launcher build 8+: Caddy serves <root>/current under /dist/, see
# server/deploy/online/Caddyfile). Runs on the release machine; the bytes go
# through the deploy host to the mirror host, which pulls everything it does
# not already have from the CDN. Release order (mirror first):
#   1. deploy-pages.sh ... --content-only   (new blobs/manifests/Setup on the CDN,
#                                            old pointers still live)
#   2. this script (and the other backup mirrors) with the NEW pointers
#   3. deploy-pages.sh flip                 (CDN pointers last)
#
#   sync-dist-mirror.sh --site <assembled site> [--previous-site <site>] [--label rel-X.Y.Z]
#       [--host user@deploy-host] [--target mirror-host] [--base https://mirror/dist/]
#       [--cdn https://dl.example.com] [--rate 4M] [--full-verify] [--keep-on-mirror]
#
# * SHA256SUMS = every file of --site except _headers; KEEP.SHA256SUMS = the
#   blobs/manifests only --previous-site has (so updating from it keeps
#   working); files/ = those blobs/manifests plus the new keys.xsg and channel
#   pointers (the CDN still has the old ones at this point).
# * On the mirror host: install dist/deploy/mirror/xlqy-dist-sync.sh as
#   /usr/local/sbin/xlqy-dist-sync and run it niced, with a memory cap (its
#   page cache must not push the game server into swap) and a per-download
#   rate limit. It builds a hard-linked tree, checks every SHA-256, switches
#   <root>/current atomically and keeps the new and the previous release.
# * Then checks over HTTPS: keys.xsg and both pointers byte-for-byte,
#   octet-stream + no-cache, and a Range request on the largest blob (206).
#   --full-verify downloads and hashes every file.
# * --keep-on-mirror (a mirror behind a slow link): the files only
#   --previous-site has are not sent again if the mirror proves it holds them.
#   Before anything is sent it hashes each one against KEEP.SHA256SUMS; one that
#   is missing or wrong is sent as usual, and all of them if the check does not
#   finish. xlqy-dist-sync still hashes the whole set before it switches.
# Settings (~/.config/xlqy-ops/deploy.env): XLQY_DEPLOY_HOST,
# XLQY_DIST_MIRROR_TARGET, XLQY_DIST_MIRROR_BASE, XLQY_DL_DOMAIN.
# Rollback: on the mirror host `ln -sfn <older tree> /srv/xlqy-dist/.c && mv -T
# /srv/xlqy-dist/.c /srv/xlqy-dist/current`; pointers stay anti-rollback
# checked, so a real rollback is a new higher-seq pointer (dist-deploy runbook).
set -eu

[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"

here=$(cd "$(dirname "$0")" && pwd)
host=${XLQY_DEPLOY_HOST:-deploy@build-host.example.com}
target=${XLQY_DIST_MIRROR_TARGET:-}
base=${XLQY_DIST_MIRROR_BASE:-}
cdn=https://${XLQY_DL_DOMAIN:-dl.example.com}
site= previous= label= rate=4M full=0 on_mirror=0
while [ $# -gt 0 ]; do
  case $1 in
    --site) site=$2; shift 2 ;;
    --previous-site) previous=$2; shift 2 ;;
    --label) label=$2; shift 2 ;;
    --host) host=$2; shift 2 ;;
    --target) target=$2; shift 2 ;;
    --base) base=$2; shift 2 ;;
    --cdn) cdn=$2; shift 2 ;;
    --rate) rate=$2; shift 2 ;;
    --full-verify) full=1; shift ;;
    --keep-on-mirror) on_mirror=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$site" ] && [ -n "$target" ] && [ -n "$base" ] ||
  { echo "usage: $0 --site DIR [--previous-site DIR] (needs XLQY_DIST_MIRROR_TARGET / XLQY_DIST_MIRROR_BASE or --target / --base)" >&2; exit 64; }
[ -n "$label" ] || label=$(basename "$site")
label=${label%%-p[0-9]*}   # pointer-only republish (rel-X-pNN) = same release
case $label in rel-*) ;; *) echo "label must look like rel-<version>: $label" >&2; exit 64 ;; esac
case $label in *[!A-Za-z0-9.-]*) echo "bad label $label" >&2; exit 64 ;; esac
[ -f "$site/v1/keys.xsg" ] || { echo "$site: not an assembled site" >&2; exit 1; }

stage=$(mktemp -d "${TMPDIR:-/tmp}/xlqy-dist-mirror.XXXXXX")
trap 'rm -rf "$stage"' EXIT
in=$stage/$label
mkdir -p "$in/files/v1/channels"
sums() { (cd "$1" && find . -type f ! -name _headers ! -name .DS_Store | sed 's|^\./||' | LC_ALL=C sort | xargs shasum -a 256); }
sums "$site" > "$in/SHA256SUMS"
: > "$in/KEEP.SHA256SUMS"
if [ -n "$previous" ]; then
  sums "$previous" | grep -E '  v1/(blobs|manifests)/' | LC_ALL=C sort > "$stage/prev"
  LC_ALL=C sort "$in/SHA256SUMS" > "$stage/new"
  LC_ALL=C comm -23 "$stage/prev" "$stage/new" > "$in/KEEP.SHA256SUMS"
  awk '{print $2}' "$in/KEEP.SHA256SUMS" > "$stage/send"
  if [ "$on_mirror" = 1 ] && [ -s "$stage/send" ]; then
    total=$(wc -l < "$stage/send" | tr -d ' ')
    # Prints each path the mirror cannot prove, then how many it looked at.
    ssh -o BatchMode=yes "$host" "ssh -o BatchMode=yes '$target' 'cd /srv/xlqy-dist && n=0 && while read -r sha p; do
        ok=; for t in current rel-*; do
          [ -f \"\$t/\$p\" ] && [ \"\$(sha256sum < \"\$t/\$p\" | cut -c1-64)\" = \"\$sha\" ] && { ok=1; break; }
        done
        [ -n \"\$ok\" ] || echo \"\$p\"; n=\$((n+1)); done && echo \"checked \$n\"'" \
      < "$in/KEEP.SHA256SUMS" > "$stage/proof" || : > "$stage/proof"
    if [ "$(tail -n 1 "$stage/proof")" = "checked $total" ]; then
      sed '$d' "$stage/proof" > "$stage/send"
      echo "== mirror proved $((total - $(wc -l < "$stage/send"))) of $total previous-only files; the rest is sent"
    else
      echo "== the mirror could not prove the previous-only files: sending all $total" >&2
    fi
  fi
  while read -r p; do
    mkdir -p "$in/files/$(dirname "$p")"; ln "$previous/$p" "$in/files/$p" 2>/dev/null || cp "$previous/$p" "$in/files/$p"
  done < "$stage/send"
fi
cp "$site/v1/keys.xsg" "$in/files/v1/keys.xsg"
cp "$site"/v1/channels/*.xsg "$in/files/v1/channels/"
cp "$here/mirror/xlqy-dist-sync.sh" "$stage/xlqy-dist-sync"
echo "== $label: $(wc -l < "$in/SHA256SUMS" | tr -d ' ') files, keep $(wc -l < "$in/KEEP.SHA256SUMS" | tr -d ' ') previous-only, $(du -sh "$in/files" | cut -f1) sent directly"

echo "== publish via $host to $target (pulls the rest from $cdn, rate $rate)"
COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$stage" -cf - xlqy-dist-sync "$label" |
  ssh -o BatchMode=yes "$host" "ssh -o BatchMode=yes '$target' 'set -e
    t=\$(mktemp -d); tar xf - -C \"\$t\"
    install -m 0755 \"\$t/xlqy-dist-sync\" /usr/local/sbin/xlqy-dist-sync
    mkdir -p /srv/xlqy-dist-incoming && rm -rf /srv/xlqy-dist-incoming/$label && mv \"\$t/$label\" /srv/xlqy-dist-incoming/ && rm -rf \"\$t\"
    systemd-run --scope -q -p MemoryHigh=150M -p MemoryMax=300M env CDN=$cdn RATE=$rate \
      nice -n 15 ionice -c3 /usr/local/sbin/xlqy-dist-sync $label /srv/xlqy-dist-incoming/$label
    find /srv/xlqy-dist-incoming/$label -mindepth 1 ! -name SHA256SUMS ! -name KEEP.SHA256SUMS -delete
    df -h / | tail -n 1'"

echo "== check $base"
python3 -I - "$site" "$base" "$in/SHA256SUMS" "$full" <<'EOF'
import hashlib, os, random, sys, urllib.request
site, base, sums, full = sys.argv[1], sys.argv[2].rstrip("/"), sys.argv[3], sys.argv[4] == "1"
def get(path, headers=None, method="GET"):
    q = f"?n={random.getrandbits(48):x}"
    r = urllib.request.Request(f"{base}/{path}{q}", method=method, headers={"User-Agent": "xlqy-mirror-check", **(headers or {})})
    with urllib.request.urlopen(r, timeout=300) as resp:
        return resp.status, resp.headers, resp.read()
rows = [l.split(None, 1) for l in open(sums)]
rows = [(s, p.strip()) for s, p in rows]
small = [p for _, p in rows if p == "v1/keys.xsg" or p.startswith("v1/channels/")]
for p in small:
    st, h, body = get(p, {"Accept-Encoding": "br, gzip"})
    assert st == 200 and body == open(os.path.join(site, p), "rb").read(), f"{p} differs"
    assert h.get("Content-Type") == "application/octet-stream" and h.get("Cache-Control") == "no-cache", (p, dict(h))
    assert not h.get("Content-Encoding"), p
size, big = max((os.path.getsize(os.path.join(site, p)), p) for _, p in rows if p.startswith("v1/blobs/"))
st, h, body = get(big, {"Range": f"bytes={size - 65536}-"})
with open(os.path.join(site, big), "rb") as f:
    f.seek(size - 65536); tail = f.read()
assert st == 206 and body == tail, f"Range on {big}: {st}"
bad = 0
if full:
    for sha, p in rows:
        st, h, body = get(p, {"Accept-Encoding": "br, gzip"})
        if hashlib.sha256(body).hexdigest() != sha or h.get("Content-Encoding"):
            bad += 1; print("BAD", p)
print(f"mirror ok: {len(small)} pointer files byte-for-byte, Range 206 on {big.rsplit('/', 1)[-1][:16]}"
      + (f", {len(rows)} files hashed, {bad} bad" if full else ""))
sys.exit(1 if bad else 0)
EOF
