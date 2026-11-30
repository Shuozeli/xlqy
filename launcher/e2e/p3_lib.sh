# Shared helpers for the Phase 3 E2E (sourced; bash). Publishes game and
# launcher builds into one store with throwaway keys and "deploys" by
# swapping the served site directory. Needs: E (work dir), REPO, LOG.
DIST="$REPO/dist/target/release/xlqy-dist"
# The site lives under <work>/www (the directory to serve; it survives the
# swap below and holds no keys). Base URL = <served www>/site/.
STORE="$E/store"; SITE="$E/www/site"; KEY="$E/keys/release.key"
mkdir -p "$E/www"
pass=0; fail=0
ok()  { echo "PASS: $*"; pass=$((pass+1)); }
bad() { echo "FAIL: $*"; fail=$((fail+1)); }
kv()  { grep "^$1=" "$2" | head -1 | cut -d= -f2- | tr -d '\r'; }
check() { if [ "$2" = "$3" ]; then ok "$1 ($2)"; else bad "$1: got '$2', want '$3'"; fi; }

ensure_keyset() {
  [ -f "$STORE/keys.xsg" ] || "$DIST" keyset --store "$STORE" --root-key "$E/keys/root.key" \
    --release-pub "$KEY.pub" --version 1 > /dev/null
}

# build_sign <product> <platform> <seq> <launch> <inputs...> [-- extra build args]
build_sign() {
  local product="$1" platform="$2" seq="$3" launch="$4"; shift 4
  local args=() prev
  while [ $# -gt 0 ] && [ "$1" != "--" ]; do args+=(--input "$1"); shift; done
  [ "${1:-}" = "--" ] && shift
  prev=$(cat "$E/prev-$product-$platform" 2>/dev/null || true)
  "$DIST" build --store "$STORE" --product "$product" --platform "$platform" \
    --version "0.3.$seq" --build-seq "$seq" "${args[@]}" --launch "$launch" \
    --created-unix 1763300000 ${prev:+--previous "$prev"} "$@" \
    > "$LOG/build-$product-$platform-$seq.txt" 2>&1 \
    || { bad "build $product $platform $seq"; tail -5 "$LOG/build-$product-$platform-$seq.txt"; exit 1; }
  "$DIST" sign --store "$STORE" --key "$KEY" "$STORE/pending/$product-$platform-$seq.xrm" \
    > "$LOG/sign-$product-$platform-$seq.txt" || { bad "sign $product $seq"; exit 1; }
  echo "$STORE/$(grep -o 'manifests/[0-9a-f]*\.xsg' "$LOG/sign-$product-$platform-$seq.txt" | head -1)" \
    > "$E/prev-$product-$platform"
  ensure_keyset
}

# channel <set>...   e.g. channel game/macos-arm64=1 launcher/macos-arm64=1
channel() {
  local sets=()
  for s in "$@"; do sets+=(--set "$s"); done
  "$DIST" channel --store "$STORE" --channel beta "${sets[@]}" --key "$KEY" > /dev/null \
    || { bad "channel $*"; exit 1; }
}

# deploy <label>: assemble, verify, swap the served directory in one step.
deploy() {
  rm -rf "$SITE.new" && "$DIST" assemble --store "$STORE" --out "$SITE.new" > "$LOG/assemble-$1.txt"
  "$DIST" verify --site "$SITE.new" --root-pub "$E/keys/root.key.pub" > "$LOG/verify-$1.txt" 2>&1 \
    && ok "site $1 verifies" || bad "site $1 verify"
  rm -rf "$SITE.old"; [ -d "$SITE" ] && mv "$SITE" "$SITE.old"; mv "$SITE.new" "$SITE"; rm -rf "$SITE.old"
}
