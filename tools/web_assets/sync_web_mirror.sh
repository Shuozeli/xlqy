#!/bin/sh
# Publish a verified web deploy tree to the fallback mirror origin (a Caddy
# file server on another host, see server/deploy/online/Caddyfile). Runs on
# the deploy host, called by deploy_web_client.sh before the Pages upload so
# a new page never names mirror files that do not exist yet.
#
#   sync_web_mirror.sh --tree <dir> --target <ssh host> --root <dir> \
#       --base https://mirror.example.com/web --label <release> [--keep 3]
#
# 1. Stage a hard-linked copy of the tree with gzip sidecars for the WASM
#    parts and JS (Caddy `precompressed gzip`: no compression work on the
#    mirror host per request). `_headers` is a Pages file and stays out.
# 2. rsync to <root>/releases/<label>/ hard-linking unchanged files against
#    the current release, then switch <root>/current atomically.
# 3. Keep the newest --keep releases (pages loaded before a switch still
#    find their parts).
# 4. Check over HTTPS that the mirror serves this tree's page and a part
#    byte-for-byte, with CORS, and answers a Range request with 206.
# Rollback: point <root>/current back at the previous release
# (`ln -sfn releases/<old> current.new && mv -T current.new current`).
set -eu

tree= target= root= base= label= keep=3
while [ $# -gt 0 ]; do
  case $1 in
    --tree) tree=$2; shift 2 ;;
    --target) target=$2; shift 2 ;;
    --root) root=$2; shift 2 ;;
    --base) base=$2; shift 2 ;;
    --label) label=$2; shift 2 ;;
    --keep) keep=$2; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$tree" ] && [ -n "$target" ] && [ -n "$root" ] && [ -n "$base" ] && [ -n "$label" ] ||
  { echo "usage: $0 --tree DIR --target HOST --root DIR --base URL --label NAME" >&2; exit 64; }
case $label in *[!A-Za-z0-9._-]*) echo "bad label $label" >&2; exit 64 ;; esac
[ -f "$tree/index.html" ] || { echo "$tree: no index.html" >&2; exit 1; }

stage=$(dirname "$tree")/mirror-stage
echo "== mirror stage $stage (gzip sidecars)"
rm -rf "$stage"
cp -al "$tree" "$stage"
rm -f "$stage/_headers"
find "$stage" -maxdepth 3 -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.pck' \) ! -path '*/assets/*' |
  while read -r file; do gzip -9 -n -c "$file" > "$file.gz"; done

remote() { ssh -o BatchMode=yes "$target" "$@"; }
remote "mkdir -p '$root/releases'"
previous=$(remote "readlink '$root/current' 2>/dev/null || true")
link_dest=
[ -n "$previous" ] && link_dest="--link-dest=$root/$previous"
echo "== rsync to $target:$root/releases/$label (previous: ${previous:-none})"
rsync -a --delete --info=stats1 --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r $link_dest \
  -e 'ssh -o BatchMode=yes' "$stage/" "$target:$root/releases/$label/"
remote "cd '$root' && ln -sfn 'releases/$label' current.new && mv -T current.new current &&
  ls -1t releases | grep -v -x '$label' | tail -n +$keep | xargs -r -I{} rm -rf 'releases/{}' && ls -1t releases"
rm -rf "$stage"

echo "== check $base"
python3 - "$tree" "$base" <<'EOF'
import hashlib, re, sys, urllib.request
tree, base = sys.argv[1], sys.argv[2].rstrip("/")
def get(path, headers=None):
    request = urllib.request.Request(base + path, headers={"User-Agent": "xlqy-mirror-check", **(headers or {})})
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.status, dict(response.headers), response.read()
page = open(f"{tree}/index.html", "rb").read()
status, headers, body = get("/index.html")
assert status == 200 and body == page, "mirror page differs from the tree"
assert "json" not in headers.get("Content-Type", "").lower()
parts = re.search(rb'<meta name="xlqy-wasm-parts" content="([^"]*)">', page).group(1).decode().split(", ")
path, size = parts[-1].split(" ")
status, headers, body = get(path)
assert status == 200 and body == open(tree + path, "rb").read(), f"{path} differs"
assert headers.get("Content-Type") == "application/wasm", headers.get("Content-Type")
assert headers.get("Access-Control-Allow-Origin") == "*", "no CORS header"
status, headers, body = get(path, {"Range": "bytes=10-"})
assert status == 206 and len(body) == int(size) - 10, f"Range answered {status} with {len(body)} bytes"
pck_meta = re.search(rb'<meta name="xlqy-godot-pck" content="([^"]*)">', page)
if pck_meta:
    pck_fields = pck_meta.group(1).decode().split()
    pck_rel, pck_size, pck_sha = pck_fields[0], int(pck_fields[1]), pck_fields[2]
    status, headers, body = get("/" + pck_rel)
    assert status == 200 and len(body) == pck_size and hashlib.sha256(body).hexdigest() == pck_sha, f"{pck_rel} differs"
    assert headers.get("Access-Control-Allow-Origin") == "*", "no CORS header on godot pck"
print(f"mirror ok: page + {path} ({size} B) + Range 206")
EOF
