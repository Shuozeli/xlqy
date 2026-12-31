#!/usr/bin/env python3
"""Spread the blobs of an offline payload over several archives (stdlib only).

    python3 -I split_payload.py <payload> <part> <top dir name> <max bytes>

Leaves <payload> with everything but blobs, and as many blobs as fit into
<max bytes>. The others are moved to <part>-2/<top>/xlqy-payload/v1/blobs/...,
<part>-3/... and so on. Prints the number of archives. A payload that fits is
not touched.
"""

from __future__ import annotations

import os
import sys

BLOBS = os.path.join("v1", "blobs")


def files(root: str) -> list[tuple[str, int]]:
    found = []
    for folder, folders, names in os.walk(root):
        folders.sort()
        for name in sorted(names):
            path = os.path.join(folder, name)
            found.append((os.path.relpath(path, root), os.path.getsize(path)))
    return found


def main(argv: list[str]) -> int:
    if len(argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    payload, part, top, limit = argv[0], argv[1], argv[2], int(argv[3])
    everything = files(payload)
    blobs = [(path, size) for path, size in everything if path.startswith(BLOBS + os.sep)]
    used = sum(size for _, size in everything) - sum(size for _, size in blobs)
    number = 1
    for path, size in blobs:
        if size > limit:
            raise SystemExit(f"{path} alone is larger than an archive")
        if used + size > limit:
            number, used = number + 1, 0
        used += size
        if number > 1:
            target = os.path.join(f"{part}-{number}", top, os.path.basename(payload), path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            os.rename(os.path.join(payload, path), target)
    print(number)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
