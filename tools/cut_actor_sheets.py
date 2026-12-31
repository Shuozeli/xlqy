#!/usr/bin/env python3
"""Cut the empty border off the cells of enlarged actor sheets.

    uv run --with pillow --with numpy python tools/cut_actor_sheets.py \
        --original <art> --enlarged <art> --out <folder>

A sheet has 8 rows of frames, and most of every cell is empty. Enlarged as a
whole one takes up to 200 MiB in memory, more than a browser can hold for each
kind of monster in sight. Here every cell of a sheet is cut to the box that any
of its frames draws in. A sheet that is still too large for the client's cache
is written as one file for each direction (``<id>_0.webp`` to ``<id>_7.webp``).
--enlarged has the sheets as PNG under the originals'
names, larger or redrawn at the same size; --out gets them as WebP with
``cells.json``, ready for ``tools/art_sets.py``. The grids come from
``data/sprites/actor_sprites.json``. Needs ``cwebp`` of libwebp.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
SPRITES = Path(__file__).resolve().parents[1] / "data/sprites/actor_sprites.json"
CATEGORIES = ("enemies", "npcs", "pets", "summons")
# The client keeps a decoded sheet of at most this size (`MAX_CACHED_SHEET_BYTES`).
DECODED_BYTES = 24 * 1024 * 1024
# Empty pixels kept around the drawing, so that smoothing finds no hard edge.
BORDER = 4
ENCODE = ("cwebp", "-quiet", "-q", "82", "-sharp_yuv", "-m", "4")

Cell = tuple[int, int]
Box = tuple[int, int, int, int]


def grids(sprites: object) -> dict[str, Cell]:
    """The cell size of every sheet that the actor data names."""
    found = {}
    if isinstance(sprites, dict):
        if sprites.get("category") in CATEGORIES and "cell_width" in sprites:
            name = f"{sprites['category']}/sheets/{sprites['id']}.png"
            found[name] = (sprites["cell_width"], sprites["cell_height"])
        sprites = list(sprites.values())
    if isinstance(sprites, list):
        for entry in sprites:
            found |= grids(entry)
    return found


def drawn_box(sheet: Image.Image, cell: Cell) -> Box | None:
    """What of a cell any frame draws on, with the border; None for an empty sheet."""
    width, height = cell
    alpha = np.asarray(sheet.convert("RGBA"))[..., 3] > 0
    cells = alpha.reshape(sheet.height // height, height, sheet.width // width, width)
    rows, columns = np.where(cells.any(axis=(0, 2)))
    if not len(rows):
        return None
    left, top = max(columns.min() - BORDER, 0), max(rows.min() - BORDER, 0)
    right, bottom = min(columns.max() + 1 + BORDER, width), min(rows.max() + 1 + BORDER, height)
    return int(left), int(top), int(right - left), int(bottom - top)


def cut(enlarged: Image.Image, grid: Cell, cell: Cell, box: Box) -> Image.Image:
    """The sheet with only ``box`` of every cell."""
    columns, rows = grid
    scale = enlarged.width / (columns * cell[0])
    down = enlarged.height / (rows * cell[1])
    x, y, width, height = box
    size = int(width * scale + 1e-6), int(height * scale + 1e-6)
    whole = Image.new("RGBA", (columns * size[0], rows * size[1]))
    for row in range(rows):
        for column in range(columns):
            left, top = (column * cell[0] + x) * scale, (row * cell[1] + y) * down
            part = (left, top, left + width * scale, top + height * down)
            piece = enlarged.resize(size, Image.Resampling.LANCZOS, box=part)
            whole.paste(piece, (column * size[0], row * size[1]))
    return whole


def files(sheet: Image.Image, rows: int, out: Path) -> dict[Path, Image.Image]:
    """The sheet as one file, or a file for each row when it is too large."""
    if sheet.width * sheet.height * 4 <= DECODED_BYTES:
        return {out: sheet}
    height = sheet.height // rows
    if sheet.width * height * 4 > DECODED_BYTES:
        raise ValueError(f"one row of {out} is too large")
    return {
        out.with_stem(f"{out.stem}_{row}"): sheet.crop((0, row * height, sheet.width, (row + 1) * height))
        for row in range(rows)
    }


def encode(picture: Image.Image, out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "picture.png"
        picture.save(source, compress_level=1)
        subprocess.run([*ENCODE, str(source), "-o", str(out)], check=True)


def convert(original: Path, enlarged: Path, out: Path, cell: Cell) -> dict | None:
    with Image.open(original) as small, Image.open(enlarged) as large:
        if small.width % cell[0] or small.height % cell[1]:
            raise ValueError(f"{original} has no grid of {cell}")
        if abs(small.width * large.height - small.height * large.width) > max(small.size):
            raise ValueError(f"{enlarged} has another shape than its original")
        box = drawn_box(small, cell)
        if box is None:
            return None
        grid = small.width // cell[0], small.height // cell[1]
        sheet = cut(large.convert("RGBA"), grid, cell, box)
    for path, part in files(sheet, grid[1], out).items():
        encode(part, path)
    return {"cell": list(cell), "box": list(box)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("original", "enlarged", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    sheets = {
        name: cell for name, cell in sorted(grids(json.loads(SPRITES.read_text())).items())
        if (args.original / name).is_file() and (args.enlarged / name).is_file()
    }
    cells = {}
    with ProcessPoolExecutor(max(1, (os.cpu_count() or 2) - 2)) as workers:
        jobs = {
            name: workers.submit(
                convert, args.original / name, args.enlarged / name,
                (args.out / name).with_suffix(".webp"), cell)
            for name, cell in sheets.items()
        }
        for name, job in jobs.items():
            if entry := job.result():
                cells[name] = entry
    text = json.dumps(cells, indent=0, sort_keys=True)
    (args.out / "cells.json").write_text(text + "\n", encoding="utf-8")
    print(f"{len(cells)} sheets cut, {len(sheets) - len(cells)} are empty")


if __name__ == "__main__":
    main()
