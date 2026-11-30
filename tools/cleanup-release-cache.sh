#!/bin/sh
# Reclaim local disk space from old release/web staging trees, dist runs, and
# optional debug build caches without touching git worktrees or xlqy-dist-store.
#
# Usage:
#   sh tools/cleanup-release-cache.sh [options]
#
# Options:
#   --dry-run              List what would be removed without deleting anything.
#   --scratch-dir DIR      Directory holding staged web outputs (default: parent
#                          of this repository's worktree).
#   --dist-sites DIR       Assembled dist sites dir (default: $HOME/xlqy-dist-sites).
#   --dist-deploy DIR      Dist deploy runs dir (default: $HOME/xlqy-dist-deploy/runs).
#   --keep-sites N         Keep N newest rel-* site dirs for --previous-site (default: 1).
#   --keep-runs N          Keep N newest rel-* deploy run dirs (default: 1).
#   --keep-tmp PATTERN     Skip /tmp entries matching glob (e.g. "*0823*").
#   --prune-targets        Also prune Rust debug/incremental caches (keeps release/).
#   -h, --help             Show this help.
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO_DIR=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)
WORKTREE_PARENT=$(CDPATH= cd -- "$REPO_DIR/../.." && pwd)

DRY_RUN=0
SCRATCH_DIR=${XLQY_SCRATCH_DIR:-$WORKTREE_PARENT}
DIST_SITES=${XLQY_DIST_SITES:-$HOME/xlqy-dist-sites}
DIST_DEPLOY=${XLQY_DIST_DEPLOY:-$HOME/xlqy-dist-deploy/runs}
KEEP_SITES=1
KEEP_RUNS=1
KEEP_TMP=""
PRUNE_TARGETS=0

usage() {
    sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN=1; shift ;;
        --scratch-dir) SCRATCH_DIR=$2; shift 2 ;;
        --dist-sites) DIST_SITES=$2; shift 2 ;;
        --dist-deploy) DIST_DEPLOY=$2; shift 2 ;;
        --keep-sites) KEEP_SITES=$2; shift 2 ;;
        --keep-runs) KEEP_RUNS=$2; shift 2 ;;
        --keep-tmp) KEEP_TMP=$2; shift 2 ;;
        --prune-targets) PRUNE_TARGETS=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
done

remove_path() {
    target=$1
    [ -e "$target" ] || [ -L "$target" ] || return 0
    if [ "$DRY_RUN" -eq 1 ]; then
        printf '[dry-run] rm -rf %s\n' "$target"
    else
        printf 'removing %s\n' "$target"
        rm -rf -- "$target"
    fi
}

prune_oldest_rels() {
    dir=$1
    keep=$2
    [ -d "$dir" ] || return 0
    count=0
    # Newest mtime first so the latest release stays available for incremental sync.
    for entry in $(ls -1td "$dir"/rel-* 2>/dev/null || true); do
        [ -e "$entry" ] || continue
        count=$((count + 1))
        if [ "$count" -gt "$keep" ]; then
            remove_path "$entry"
        else
            printf 'keeping  %s\n' "$entry"
        fi
    done
}

echo "=== Disk before ==="
df -h /

echo "=== 1. /tmp release staging ==="
for pattern in \
    '/tmp/xlqy-desktop-*' \
    '/tmp/xlqy-pkg-*' \
    '/tmp/xlqy-0*-server' \
    '/tmp/xlqy-smoke-*' \
    '/tmp/xlqy-web-out*' \
    '/tmp/xlqy-walkthrough-*'
do
    for entry in $pattern; do
        [ -e "$entry" ] || continue
        if [ -n "$KEEP_TMP" ]; then
            case "$entry" in
                $KEEP_TMP) printf 'keeping  %s\n' "$entry"; continue ;;
            esac
        fi
        remove_path "$entry"
    done
done

echo "=== 2. Staged web builds in $SCRATCH_DIR ==="
if [ -d "$SCRATCH_DIR" ]; then
    # Generated web trees always produce a sibling *.pack-report.json (and *.trunk*).
    # Anchor on pack-report.json so git worktrees are never touched.
    for report in "$SCRATCH_DIR"/*.pack-report.json; do
        [ -f "$report" ] || continue
        base=${report%.pack-report.json}
        # Extra guard: never touch anything containing .git.
        if [ -e "$base/.git" ]; then
            printf 'skipping git dir %s\n' "$base"
            continue
        fi
        remove_path "$base"
        remove_path "$report"
        for trunk in "$base".trunk*; do
            [ -e "$trunk" ] || continue
            remove_path "$trunk"
        done
    done
fi

echo "=== 3. Dist sites ($DIST_SITES, keep $KEEP_SITES) ==="
prune_oldest_rels "$DIST_SITES" "$KEEP_SITES"

echo "=== 4. Dist deploy runs ($DIST_DEPLOY, keep $KEEP_RUNS) ==="
prune_oldest_rels "$DIST_DEPLOY" "$KEEP_RUNS"

if [ "$PRUNE_TARGETS" -eq 1 ]; then
    echo "=== 5. Rust debug/incremental caches (keeping release/) ==="
    remove_path "$REPO_DIR/client/target/wasm32-unknown-unknown/debug"
    remove_path "$REPO_DIR/client/target/debug/incremental"
    remove_path "$REPO_DIR/server/target/debug/incremental"
fi

echo "=== Disk after ==="
df -h /
