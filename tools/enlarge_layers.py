#!/usr/bin/env python3
"""Bring the enlarged player and mount pictures to one scale.

    uv run --with pillow --with numpy python tools/enlarge_layers.py \
        --original <art> --enlarged <art> --out <folder>

A player or rider is put together from several sheets (clothes, weapon, shadow,
glow, mount), so all of them need the same scale: ``PLAYER`` times the original
for ``player/``, ``MOUNT`` times for ``mounts/``. The client knows both numbers
(`frames/layers.rs`) and ``build_support/enlarged_art.rs`` checks the sizes. The
sheets of --enlarged are PNG of any scale; --out gets them as WebP, a sheet too
large for the client's cache as one file for each direction (``<name>_0.webp``
to ``<name>_7.webp``), and ``layers.json`` with their names. Put the result into
the art folder with ``tools/art_sets.py``. Needs ``cwebp`` of libwebp.
"""
from __future__ import annotations

import argparse
import json
import math
import os
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction
from pathlib import Path

from PIL import Image

from cut_actor_sheets import encode, files

Image.MAX_IMAGE_PIXELS = None
MOUNTS = Path(__file__).resolve().parents[1] / "data/items/mounts.json"
PLAYER, MOUNT = Fraction(2), Fraction(5, 4)
DIRECTIONS = 8

Cell = tuple[int, int]


def cells(declaration: object) -> dict[str, Cell]:
    """The cell size of every sheet with directions that a declaration names."""
    found = {}
    if isinstance(declaration, dict):
        if "sheet" in declaration and declaration.get("directions", DIRECTIONS) == DIRECTIONS:
            width = declaration.get("cell_width", declaration.get("frame_width"))
            height = declaration.get("cell_height", declaration.get("frame_height"))
            found[declaration["sheet"].removeprefix("/static/")] = (width, height)
        declaration = list(declaration.values())
    if isinstance(declaration, list):
        for entry in declaration:
            found |= cells(entry)
    return found


def rescale(enlarged: Image.Image, size: Cell, cell: Cell, times: Fraction) -> Image.Image:
    """The sheet at ``times`` its original ``size``, each cell on its own so
    that no frame gets pixels of the next one."""
    if size[0] % cell[0] or size[1] != cell[1] * DIRECTIONS:
        raise ValueError(f"{size} is no grid of {cell}")
    # Rounded like `mount_pixels` of the client (`frames/layers.rs`).
    width, height = (math.floor(side * times + Fraction(1, 2)) for side in cell)
    across, down = enlarged.width / size[0], enlarged.height / size[1]
    whole = Image.new("RGBA", (size[0] // cell[0] * width, DIRECTIONS * height))
    for row in range(DIRECTIONS):
        for column in range(size[0] // cell[0]):
            left, top = column * cell[0], row * cell[1]
            part = (left * across, top * down,
                    min((left + cell[0]) * across, enlarged.width),
                    min((top + cell[1]) * down, enlarged.height))
            edge = (math.floor(part[0] + 1e-6), math.floor(part[1] + 1e-6),
                    math.ceil(part[2] - 1e-6), math.ceil(part[3] - 1e-6))
            inside = (max(part[0] - edge[0], 0), max(part[1] - edge[1], 0),
                      min(part[2], edge[2]) - edge[0], min(part[3], edge[3]) - edge[1])
            piece = enlarged.crop(edge).resize((width, height), Image.Resampling.LANCZOS, box=inside)
            whole.paste(piece, (column * width, row * height))
    return whole


def convert(name: str, cell: Cell, original: Path, enlarged: Path, out: Path) -> int:
    times = MOUNT if name.startswith("mounts/") else PLAYER
    with Image.open(original / name) as small, Image.open(enlarged / name) as large:
        sheet = rescale(large.convert("RGBA"), small.size, cell, times)
    parts = files(sheet, DIRECTIONS, (out / name).with_suffix(".webp"))
    for path, part in parts.items():
        encode(part, path)
    return len(parts)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("original", "enlarged", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    player = json.loads((args.original / "player/manifest.json").read_text())
    declared = cells(json.loads(MOUNTS.read_text())) | cells(player)
    there = {name: cell for name, cell in declared.items() if (args.enlarged / name).is_file()}
    with ProcessPoolExecutor(max(1, (os.cpu_count() or 2) - 2)) as workers:
        jobs = [workers.submit(convert, name, cell, args.original, args.enlarged, args.out)
                for name, cell in sorted(there.items())]
        count = sum(job.result() for job in jobs)
    text = json.dumps(sorted(there), indent=0, ensure_ascii=False)
    (args.out / "layers.json").write_text(text + "\n", encoding="utf-8")
    print(f"{len(there)} sheets in {count} files; {len(declared) - len(there)} have no enlarged picture")


if __name__ == "__main__":
    main()
