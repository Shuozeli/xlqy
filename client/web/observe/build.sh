#!/bin/sh
# Trunk pre_build hook (client/Trunk.toml): install the pinned packages
# (offline from the pnpm store when possible) and bundle dist/xlqy-observe.js.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
pnpm install --frozen-lockfile --prefer-offline --silent
node build.mjs
