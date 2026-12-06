#!/bin/sh
# Trunk pre_build hook (client/Trunk.toml): install pinned offline packages
# and bundle dist/xlqy-mobile.js + dist/xlqy-mobile.css.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
pnpm install --frozen-lockfile --prefer-offline --silent
node build.mjs
