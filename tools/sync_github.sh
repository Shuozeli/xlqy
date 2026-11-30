#!/bin/sh
# Mirror the game code (no assets) to the private GitHub repo Shuozeli/xlqy-game.
#
#   tools/sync_github.sh [--dry-run]
#
# The local repository root also holds xlqy2/, xlqy3/, Usr/ and other
# folders, its history contains every game asset (LFS), and a few non-asset
# files are LFS pointers. So GitHub is not a plain second remote: this script
# copies the *committed* xlqy-game tree (excluding assets/ and docs/media
# videos) from the working tree, where LFS files are real content, into a
# mirror repo outside the project, commits it as one sync commit that names
# the source commit, and pushes. Original game assets are never mirrored.
set -eu

game=$(cd "$(dirname "$0")/.." && pwd)
mirror=${XLQY_GITHUB_MIRROR:-$HOME/.cache/xlqy-github-mirror}
# HTTPS with the `gh` credential helper (the Mac's SSH key is a deploy key
# for another repository, so SSH would authenticate as the wrong identity).
remote=${XLQY_GITHUB_REMOTE:-https://github.com/Shuozeli/xlqy-game.git}
branch=main
dry=0
[ "${1:-}" = "--dry-run" ] && dry=1

cd "$game"
# Only committed content is mirrored: refuse a dirty tracked tree.
if [ -n "$(git status --porcelain --untracked-files=no -- .)" ]; then
  echo "refusing: uncommitted changes under xlqy-game/ (commit first)" >&2
  exit 1
fi
src=$(git rev-parse --short=9 HEAD)
subject=$(git log -1 --format=%s HEAD)

list=$(mktemp)
trap 'rm -f "$list"' EXIT
git ls-files -z -- . ':(exclude)assets' ':(exclude)assets/**' \
  ':(exclude)docs/media/*.mp4' > "$list"
count=$(tr -cd '\0' < "$list" | wc -c | tr -d ' ')
# Any LFS pointer left in the list means a file was not smudged: refuse.
if xargs -0 grep -l --null '^version https://git-lfs.github.com/spec/v1' < "$list" 2>/dev/null | grep -q .; then
  echo "refusing: an LFS pointer would be mirrored (run git lfs pull)" >&2
  exit 1
fi

if [ ! -d "$mirror/.git" ]; then
  mkdir -p "$mirror"
  git -C "$mirror" init -q -b "$branch"
  git -C "$mirror" remote add origin "$remote"
  git -C "$mirror" fetch -q origin "$branch" 2>/dev/null && git -C "$mirror" reset -q "origin/$branch" || true
fi

# Replace the mirror's tree with exactly the listed files.
find "$mirror" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
tar --null -T "$list" -cf - | tar -xf - -C "$mirror"

cd "$mirror"
git add -A
if git diff --cached --quiet; then
  echo "up to date with $src ($count files)"
  exit 0
fi
git commit -q -m "Sync from $src: $subject" -m "Code-only mirror of xlqy-game at $src (assets/ and docs/media videos excluded)."
echo "committed $(git rev-parse --short HEAD) from $src ($count files)"
if [ "$dry" = 1 ]; then
  echo "dry run: not pushed"
  exit 0
fi
git push -q origin "HEAD:$branch"
echo "pushed to $remote ($branch)"
