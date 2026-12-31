#!/bin/sh
# Publish a verified web deploy tree to the fallback mirror origin (a Caddy
# file server on another host, see server/deploy/online/Caddyfile). Runs on
# the deploy host, called by deploy_web_client.sh before the Pages upload so
# a new page never names mirror files that do not exist yet.
#
#   sync_web_mirror.sh --tree <dir> --target <ssh host> --root <dir> \
#       --base https://mirror.example.com/web --label <release> [--keep 3] \
#       [--rate 150] [--most-mb 300] [--upload-only] [--record]
#
# The mirror may be the machine of the game server, on the same line. So only
# files that changed are sent, at --rate KB/s at most (0: no limit), and an
# upload of more than --most-mb MB stops before it begins: then something is
# wrong, most of all the times of the files.
#
# 1. Stage a hard-linked copy of the tree with gzip sidecars for the WASM
#    parts and JS (Caddy `precompressed gzip`: no compression work on the
#    mirror host per request). `_headers` is a Pages file and stays out.
# 2. rsync to <root>/releases/<label>/ hard-linking unchanged files against
#    the current release, then switch <root>/current atomically. rsync knows
#    an unchanged file by its time, and a new build gives every file a new
#    one. So the contents of each release are written down on this host
#    (mirror-lists/<target>/<label>.tsv next to the tree), and a file whose
#    contents are the same gets the time it has on the mirror.
# 3. Keep the newest --keep releases (pages loaded before a switch still
#    find their parts).
# 4. Check over HTTPS that the mirror serves this tree's page and a part
#    byte-for-byte, with CORS, and answers a Range request with 206.
# --upload-only stops after the upload: nobody sees the new release yet. The
# same command without it goes on from there and switches. An upload that was
# interrupted goes on too. Both need the same --label.
# --record sends nothing: it writes down the tree as the contents of the
# release that is current on the mirror (once, for a mirror without a list).
# Rollback: point <root>/current back at the previous release
# (`ln -sfn releases/<old> current.new && mv -T current.new current`).
set -eu

tree= target= root= base= label= keep=3 rate=150 most_mb=300 upload_only= record=
while [ $# -gt 0 ]; do
  case $1 in
    --tree) tree=$2; shift 2 ;;
    --target) target=$2; shift 2 ;;
    --root) root=$2; shift 2 ;;
    --base) base=$2; shift 2 ;;
    --label) label=$2; shift 2 ;;
    --keep) keep=$2; shift 2 ;;
    --rate) rate=$2; shift 2 ;;
    --most-mb) most_mb=$2; shift 2 ;;
    --upload-only) upload_only=1; shift ;;
    --record) record=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 64 ;;
  esac
done
[ -n "$tree" ] && [ -n "$target" ] && [ -n "$root" ] && [ -n "$base" ] && [ -n "$label" ] ||
  { echo "usage: $0 --tree DIR --target HOST --root DIR --base URL --label NAME" >&2; exit 64; }
case $label in *[!A-Za-z0-9._-]*) echo "bad label $label" >&2; exit 64 ;; esac
for number in "$rate" "$most_mb"; do
  case $number in ''|*[!0-9]*) echo "--rate and --most-mb want a whole number" >&2; exit 64 ;; esac
done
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
lists=$(cd "$(dirname "$tree")" && pwd)/mirror-lists/$target
mkdir -p "$lists"
if [ -n "$record" ]; then
  [ "$previous" = "releases/$label" ] || { echo "current on $target is '$previous', not releases/$label" >&2; exit 1; }
fi
link_dest= old_list=
if [ -n "$previous" ]; then
  link_dest="--link-dest=$root/$previous"
  old_list=$lists/${previous#releases/}.tsv
  remote "cd '$root/$previous' && find . -type f -printf '%T@\\t%s\\t%P\\n'" > "$lists/there.tsv"
else
  : > "$lists/there.tsv"
fi
python3 - "$stage" "$lists/there.tsv" "$old_list" "$lists/new.tsv" "$record" <<'EOF'
import hashlib, os, sys
stage, there, old, new, record = sys.argv[1:]
mirror = {}
for line in open(there):
    when, size, path = line.rstrip("\n").split("\t", 2)
    seconds, _, rest = when.partition(".")
    mirror[path] = (int(size), int(seconds) * 10**9 + int((rest + "0" * 9)[:9]))
known = {}
if old and os.path.exists(old):
    known = dict(reversed(line.rstrip("\n").split("\t", 1)) for line in open(old))
elif mirror and not record:
    print(f"no list of what is on the mirror ({old}): unchanged files are found by their time only")
same = 0
lines = []
for folder, _, names in os.walk(stage):
    for name in names:
        full = os.path.join(folder, name)
        path = os.path.relpath(full, stage)
        with open(full, "rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        lines.append(f"{digest}\t{path}\n")
        size, when = mirror.get(path, (-1, 0))
        if record and size != os.path.getsize(full):
            sys.exit(f"{path} is not on the mirror with this size: another tree")
        if known.get(path) == digest and size == os.path.getsize(full):
            os.utime(full, ns=(when, when))
            same += 1
if record and len(lines) != len(mirror):
    sys.exit(f"{len(lines)} files here, {len(mirror)} on the mirror: another tree")
with open(new, "w") as file:
    file.writelines(sorted(lines))
print(f"{len(lines)} files, {same} with the contents that the mirror has")
EOF
if [ -n "$record" ]; then
  mv "$lists/new.tsv" "$lists/$label.tsv"
  rm -rf "$stage" "$lists/there.tsv"
  echo "RECORDED $lists/$label.tsv"
  exit 0
fi
copy() {
  rsync -a --delete --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r $link_dest \
    -e 'ssh -o BatchMode=yes' "$@" "$stage/" "$target:$root/releases/$label/"
}
remote "mkdir -p '$root/releases/$label'"
bytes=$(copy --dry-run --stats | sed -n 's/^Total transferred file size: \([0-9,.]*\).*/\1/p' | tr -d ',.')
[ -n "$bytes" ] || { echo "cannot tell how much would be sent" >&2; exit 1; }
echo "== rsync to $target:$root/releases/$label (previous: ${previous:-none}): $bytes bytes to send, at most $rate KB/s"
if [ -n "$previous" ] && [ "$bytes" -gt $((most_mb * 1000000)) ]; then
  echo "that is more than $most_mb MB, so nothing was sent. Look why; --most-mb allows more." >&2
  rm -rf "$stage"
  exit 1
fi
copy --partial --info=stats1 "--bwlimit=$rate"
mv "$lists/new.tsv" "$lists/$label.tsv"
if [ -n "$upload_only" ]; then
  rm -rf "$stage"
  echo "UPLOADED releases/$label; current is still ${previous:-none}"
  exit 0
fi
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
