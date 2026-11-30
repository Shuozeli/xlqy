#!/usr/bin/env python3
"""Zip one bundle directory for make-offline-bundle.sh (stdlib only).

    python3 -I zip_bundle.py [--unix] <parent dir> <top dir name> <out.zip>

* STORED entries: payload blobs are already zstd, deflate would only cost time.
* Deterministic: sorted names, fixed timestamps.
* UTF-8 names (zipfile sets the language-encoding flag for non-ASCII names).
* --unix (macOS bundle): unix modes and symlinks are recorded, so Archive
  Utility restores the executable bit of the Setup app.
* Zip64 is used automatically above 2 GiB; the caller keeps bundles < 4 GiB.
* After writing, every entry's CRC is re-checked (zipfile.testzip).
"""

from __future__ import annotations

import os
import stat
import sys
import zipfile

STAMP = (2026, 1, 1, 0, 0, 0)
CHUNK = 1 << 20


def entries(parent: str, top: str):
    root = os.path.join(parent, top)
    yield top, root
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames.sort()
        rel_dir = os.path.relpath(dirpath, parent)
        names = sorted(dirnames + filenames)
        for name in names:
            path = os.path.join(dirpath, name)
            yield os.path.join(rel_dir, name).replace(os.sep, "/"), path


def main(argv: list[str]) -> int:
    unix = False
    if argv and argv[0] == "--unix":
        unix, argv = True, argv[1:]
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    parent, top, out = argv
    tmp = out + ".partial"
    count = 0
    with zipfile.ZipFile(tmp, "w", zipfile.ZIP_STORED, allowZip64=True) as zf:
        for name, path in entries(parent, top):
            st = os.lstat(path)
            if stat.S_ISDIR(st.st_mode):
                zi = zipfile.ZipInfo(name + "/", STAMP)
                if unix:
                    zi.create_system = 3
                    zi.external_attr = ((stat.S_IFDIR | 0o755) << 16) | 0x10
                else:
                    zi.external_attr = 0x10
                zf.writestr(zi, b"")
            elif stat.S_ISLNK(st.st_mode):
                if not unix:
                    raise SystemExit(f"symlink in a non-unix bundle: {name}")
                zi = zipfile.ZipInfo(name, STAMP)
                zi.create_system = 3
                zi.external_attr = (stat.S_IFLNK | 0o755) << 16
                zf.writestr(zi, os.readlink(path))
            elif stat.S_ISREG(st.st_mode):
                zi = zipfile.ZipInfo(name, STAMP)
                zi.compress_type = zipfile.ZIP_STORED
                zi.file_size = st.st_size
                if unix:
                    zi.create_system = 3
                    mode = 0o755 if st.st_mode & 0o111 else 0o644
                    zi.external_attr = (stat.S_IFREG | mode) << 16
                with open(path, "rb") as src, zf.open(zi, "w", force_zip64=st.st_size > 0x7FFFFFFF) as dst:
                    while True:
                        chunk = src.read(CHUNK)
                        if not chunk:
                            break
                        dst.write(chunk)
            else:
                raise SystemExit(f"unsupported file type: {name}")
            count += 1
    with zipfile.ZipFile(tmp) as zf:
        bad = zf.testzip()
        if bad is not None:
            raise SystemExit(f"CRC check failed for {bad}")
        if len(zf.infolist()) != count:
            raise SystemExit("entry count mismatch")
    os.replace(tmp, out)
    print(f"zip_entries={count}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
