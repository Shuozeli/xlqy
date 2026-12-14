#!/usr/bin/env python3
"""Build the web client's resource pack (资源包): one file with every static
asset of a deploy tree, which a player imports in the browser so the game
reads its files locally (client/web/asset_pack.js documents the format;
docs/web-on-demand-assets.md 3.8).

    resource_pack.py build --tree <deploy tree> --out <file> --label <text>
    resource_pack.py check --tree <deploy tree> --pack <file>

``--tree`` is the output of build_web_client.sh (a packed, index v2 origin).
The pack holds original art: never commit it or attach it to the public
repository's releases.

Files are put into blocks of whole files in path order. A block starts anew
where the path's digest says so, not at a fixed size, so one changed file
leaves the other blocks (and what a browser already stored) as they were.
"""

from __future__ import annotations

import argparse
import hashlib
import struct
import sys
from pathlib import Path

MAGIC = b"XLQYWRP1"
VERSION = 1
HEADER = struct.Struct("<8sII32s")
INDEX = "content-index.bin"
BLOCK_TARGET = 4 * 1024 * 1024
BLOCK_LIMIT = 32 * 1024 * 1024
# Average bytes between two possible block starts, once a block is half full.
CUT_ONE_IN = 8


class PackFormatError(Exception):
    pass


def packed_files(tree: Path) -> list[tuple[str, int]]:
    """``(path under assets/, bytes)``, sorted. The content index is left
    out: the page always reads the current one from the origin."""
    assets = tree / "assets"
    index = assets / INDEX
    if not index.is_file() or index.read_bytes()[:12] != b"XLQYWIX1" + struct.pack("<I", 2):
        raise SystemExit(f"{tree} is not a packed web deploy tree (assets/{INDEX} version 2)")
    files = []
    for path in assets.rglob("*"):
        relative = path.relative_to(assets).as_posix()
        if path.is_symlink():
            raise SystemExit(f"symlink in the tree: {relative}")
        if path.is_file() and "/" in relative:
            files.append((relative, path.stat().st_size))
    return sorted(files, key=lambda item: item[0].encode())


def blocks(files: list[tuple[str, int]]) -> list[list[tuple[str, int]]]:
    """Cut the sorted files into blocks (see the module text)."""
    result: list[list[tuple[str, int]]] = []
    size = 0
    for path, length in files:
        cut = hashlib.blake2b(path.encode(), digest_size=4).digest()[0] % CUT_ONE_IN == 0
        full = size + length > BLOCK_LIMIT
        if not result or (size > 0 and full) or (size >= BLOCK_TARGET // 2 and cut):
            result.append([])
            size = 0
        result[-1].append((path, length))
        size += length
    # A block of empty files only would have no bytes: join it to the next.
    return [block for block in result if block]


def build(tree: Path, out: Path, label: str) -> dict:
    plan = blocks([item for item in packed_files(tree) if item[1] > 0])
    if not plan:
        raise SystemExit("no files to pack")
    table, entries, count = bytearray(), bytearray(), 0
    partial = out.with_name(out.name + ".partial")
    body = out.with_name(out.name + ".body")
    out.parent.mkdir(parents=True, exist_ok=True)
    total = 0
    try:
        with body.open("wb") as data:
            for number, members in enumerate(plan):
                hasher = hashlib.sha256()
                offset = 0
                for path, length in members:
                    content = (tree / "assets" / path).read_bytes()
                    if len(content) != length:
                        raise SystemExit(f"{path} changed while packing")
                    hasher.update(content)
                    data.write(content)
                    name = path.encode()
                    entries += struct.pack("<IIIH", number, offset, length, len(name)) + name
                    offset += length
                    count += 1
                table += struct.pack("<I", offset) + hasher.digest()
                total += offset
        name = label.encode()
        directory = struct.pack("<H", len(name)) + name + struct.pack("<II", len(plan), count)
        directory += bytes(table) + bytes(entries)
        with partial.open("wb") as target, body.open("rb") as data:
            target.write(HEADER.pack(MAGIC, VERSION, len(directory), hashlib.sha256(directory).digest()))
            target.write(directory)
            while chunk := data.read(1 << 22):
                target.write(chunk)
        partial.replace(out)
    finally:
        body.unlink(missing_ok=True)
        partial.unlink(missing_ok=True)
    return {"files": count, "blocks": len(plan), "bytes": total, "file_bytes": out.stat().st_size}


def read_directory(pack: Path) -> tuple[str, list[tuple[int, int, bytes]], list[tuple[str, int, int]]]:
    """``(label, blocks (start, bytes, sha256), files (path, start, bytes))``
    with starts counted from the beginning of the file."""
    with pack.open("rb") as source:
        magic, version, length, digest = HEADER.unpack(source.read(HEADER.size))
        directory = source.read(length)
    if magic != MAGIC or version != VERSION:
        raise PackFormatError("not a version 1 resource pack")
    if len(directory) != length or hashlib.sha256(directory).digest() != digest:
        raise PackFormatError("damaged directory")
    (size,) = struct.unpack_from("<H", directory)
    label, at = directory[2 : 2 + size].decode(), 2 + size
    block_count, file_count = struct.unpack_from("<II", directory, at)
    at += 8
    start = HEADER.size + length
    table = []
    for _ in range(block_count):
        (size,) = struct.unpack_from("<I", directory, at)
        table.append((start, size, directory[at + 4 : at + 36]))
        start += size
        at += 36
    files = []
    for _ in range(file_count):
        block, offset, size, name = struct.unpack_from("<IIIH", directory, at)
        at += 14
        if offset + size > table[block][1]:
            raise PackFormatError("file outside its block")
        files.append((directory[at : at + name].decode(), table[block][0] + offset, size))
        at += name
    if at != len(directory) or pack.stat().st_size != start:
        raise PackFormatError("length mismatch")
    return label, table, files


def check(tree: Path, pack: Path) -> dict:
    """Read the pack back and compare every byte with the deploy tree."""
    label, table, files = read_directory(pack)
    with pack.open("rb") as source:
        for start, size, digest in table:
            source.seek(start)
            if hashlib.sha256(source.read(size)).digest() != digest:
                raise PackFormatError("damaged block")
        for path, start, size in files:
            source.seek(start)
            if source.read(size) != (tree / "assets" / path).read_bytes():
                raise PackFormatError(f"{path} differs from the tree")
    wanted = [path for path, size in packed_files(tree) if size > 0]
    if wanted != [path for path, _, _ in files]:
        raise PackFormatError("the pack does not hold exactly the tree's files")
    return {"label": label, "files": len(files), "blocks": len(table)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("build", "check"):
        command = commands.add_parser(name)
        command.add_argument("--tree", type=Path, required=True)
        if name == "build":
            command.add_argument("--out", type=Path, required=True)
            command.add_argument("--label", required=True)
        else:
            command.add_argument("--pack", type=Path, required=True)
    arguments = parser.parse_args()
    try:
        if arguments.command == "build":
            result = build(arguments.tree, arguments.out, arguments.label)
            check(arguments.tree, arguments.out)
        else:
            result = check(arguments.tree, arguments.pack)
    except PackFormatError as error:
        sys.exit(f"resource pack: {error}")
    print(" ".join(f"{key}={value}" for key, value in result.items()))


if __name__ == "__main__":
    main()
