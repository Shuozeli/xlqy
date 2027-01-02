# Verified download mirrors

The release machine signs the channels. The deploy host decides which SSH targets
are allowed and requires the signed backup URLs to match them. Mirror addresses
and credentials belong in private operator configuration.

## Configuration

1. Build the current CLI with `cargo build --locked --release -p xlqy-dist` in
   `dist/`. Set `XLQY_DIST_REQUIRE_MIRRORS=1` in the release environment.
2. On the Linux deploy host put the required channels and every SSH alias with
   its public HTTPS base in `<state-dir>/<project>-mirrors.conf`. The project's
   deploy account must own this file and control writes to the directory.

   ```text
   channels stable beta android
   mirror-a https://a.example.com/dist/
   mirror-b https://b.example.com/dist/
   ```

3. Provision SSH host keys, noninteractive logins, rsync and standard Linux
   tools. Each target needs a writable distribution root with an existing
   `current` symlink to a `rel-*` tree. See the root constant in
   `dist_mirrors.py`. The HTTP server must serve the symlink with Range support.
4. Sign each channel with one `--backup-base-url` per configured destination.
   Subsequent `xlqy-dist channel` commands inherit those URLs when omitted.
   Set `XLQY_DEFAULT_BACKUP_BASE_URL` to the same semicolon-separated list
   when building clients that should know the mirrors before their first check.

## Release

Use `dist/deploy/deploy-pages.sh --site <site> --root-pub <public-key> --run-id <new-run>`.
Add `--previous-run <old-run>` for an incremental rsync transfer to a fresh run
directory. The low-level `stage` command also accepts `--with-mirrors`.
The plans stay beside the staged trees and contain no signing keys.
Only the site trees are published.

The deploy host serializes releases. A missing plan, missing fleet configuration
for a planned deployment, missing channel or different signed backup list stops
the deployment. The content step preserves live channel pointers. A
`--content-only` run stops there. Resume the staged run with the same deploy
command without that flag.

Before changing the primary pointers the deploy host stages all mirror trees
in parallel. Each contains the installers, keys, new channels and the immutable
files needed by both the outgoing and incoming releases. Unchanged files can
share storage with the current tree. Each node checks every file by SHA-256
before any node switches. The deploy host checks the live baseline again,
switches each symlink atomically, then verifies HTTPS pointer bytes and a Range
read from every node. A failure blocks the primary switch. A failure during the
switch can leave a subset of mirrors updated. Repair the failed node and rerun
the same staged deployment. Never lower signed channel sequence numbers.
