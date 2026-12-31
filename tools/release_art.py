#!/usr/bin/env python3
"""Make the art folder of a release: everything but second copies.

    uv run python tools/release_art.py --assets <art> --out <new folder> [--make-on-install]

The enlarged pictures of the world are in the art folder twice: as WebP under
``hd/`` and as blocks for the graphics card under ``bc/``
(``tools/block_pictures.py``). The game loads the blocks, also on a card that
cannot read them (it unpacks them then, ``client/src/runtime_config``), so the
WebP copies of the world are only a gigabyte and a half more to download. The
windows still draw WebP files: those stay, also the skill icons, which are kept
with the effects of the skills.

With --make-on-install (the desktop release) it is the other way round: the WebP
files go, a third of the size, and ``bc/recipe.txt`` in place of the blocks. The
launcher makes the blocks on the player's computer
(``launcher/crates/xlqy-launcher-core/src/xbp.rs``, format of the recipe there).

The client is built with the whole art folder; this one is only for the desktop
package and the web version (``tools/web_assets/build_web_client.sh``).
--out holds hard links into --assets where both are on one disk, and copies
otherwise. --assets is only read; never edit a file of --out in place.
"""
from __future__ import annotations

import argparse
import os
import shutil
import struct
import sys
from pathlib import Path, PurePosixPath

HD = "hd"
BLOCKS = "bc"
BLOCK_FILE = ".xbp"
# Pictures that only the world shows.
WORLD = ("tiles", "img", "skills", "enemies", "summons", "npcs", "effects")
# Kept with the skill effects, but drawn by the windows: the cooldown ring and
# the close button (``ui_*``) and the icons of the skills (``*_icon``).
WINDOW_PREFIX = "ui_"
WINDOW_SUFFIX = "_icon"
RECIPE = "bc/recipe.txt"
RECIPE_HEADER = "xlqy-xbp 1"
# Pictures of a window, kept whole (`WINDOWS` of `tools/block_pictures.py`).
WHOLE = "ui/character-creation/heroes/"
DIRECTIONS = 8


def second_copy(path: PurePosixPath, assets: Path) -> bool:
    """Whether the game never asks for `path`, relative to the art folder."""
    if len(path.parts) < 3 or path.parts[0] != HD or path.parts[1] not in WORLD:
        return False
    if path.name.startswith(WINDOW_PREFIX) or path.stem.endswith(WINDOW_SUFFIX):
        return False
    picture = PurePosixPath(*path.parts[1:]).with_suffix(BLOCK_FILE)
    return (assets / BLOCKS / picture).is_file()


def sources(assets: Path, picture: str) -> list[str]:
    """The WebP files that the blocks of `picture` (no extension) are made from."""
    whole = [f"{HD}/{picture}.webp"]
    parts = [f"{HD}/{picture}_{direction}.webp" for direction in range(DIRECTIONS)]
    for files in (whole, parts):
        if all((assets / file).is_file() for file in files):
            return files
    raise SystemExit(f"{picture}: blocks without the WebP they are made from")


def recipe(assets: Path) -> str:
    """What the launcher needs to make every block picture of `assets`."""
    lines, size = [], 0
    for blocks in sorted((assets / BLOCKS).rglob("*" + BLOCK_FILE)):
        path = blocks.relative_to(assets)
        picture = path.relative_to(BLOCKS).with_suffix("").as_posix()
        with blocks.open("rb") as file:
            magic, columns, rows = struct.unpack("<4s2H", file.read(8))
        if magic != b"XBP1":
            raise SystemExit(f"{path} is no block picture")
        kind = "whole" if picture.startswith(WHOLE) else "cut"
        lines.append("\t".join((path.as_posix(), str(columns), str(rows), kind, *sources(assets, picture))))
        size += blocks.stat().st_size
    return "\n".join((f"{RECIPE_HEADER} {size}", *lines)) + "\n"


def place(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    try:
        os.link(source, target)
    except OSError:
        shutil.copy2(source, target)


def stage(assets: Path, out: Path, make_on_install: bool = False) -> tuple[int, int, int, int]:
    """Files and bytes put into `out`, files and bytes left out."""
    assets = assets.resolve()
    if out.exists():
        raise SystemExit(f"{out} exists")
    if out.resolve().is_relative_to(assets):
        raise SystemExit("--out must not be in the art folder")
    kept = kept_bytes = left = left_bytes = 0
    text = recipe(assets).encode() if make_on_install else b""
    for folder, _, names in os.walk(assets, followlinks=True):
        for name in names:
            source = Path(folder) / name
            if name == ".DS_Store":
                continue
            path = source.relative_to(assets)
            size = source.stat().st_size
            if make_on_install:
                leave = path.parts[0] == BLOCKS and path.suffix == BLOCK_FILE
            else:
                leave = second_copy(PurePosixPath(path.as_posix()), assets)
            if leave:
                left, left_bytes = left + 1, left_bytes + size
                continue
            place(source, out / path)
            kept, kept_bytes = kept + 1, kept_bytes + size
    if make_on_install:
        (out / RECIPE).write_bytes(text)
        kept, kept_bytes = kept + 1, kept_bytes + len(text)
    return kept, kept_bytes, left, left_bytes


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--make-on-install", action="store_true", help="a recipe instead of the block pictures")
    arguments = parser.parse_args(argv)
    kept, kept_bytes, left, left_bytes = stage(arguments.assets, arguments.out, arguments.make_on_install)
    print(f"kept={kept} bytes={kept_bytes} left_out={left} bytes={left_bytes}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
