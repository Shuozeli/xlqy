#!/usr/bin/env python3
"""Draw the enlarged minimaps from the enlarged world pictures.

    uv run --with pillow --with numpy --with flatbuffers \\
        python tools/minimap_pictures.py --art <art> --out <folder> [--only <id>]

The original minimap is a small photograph of the map: 1600 pixels and fewer
for a whole town. Enlarging it only makes it softer, so this tool paints every
map again, ground, ground objects and scene objects, from ``<art>/hd`` at a
multiple of the minimap's size (``factor``). The client keeps placing points by
the original's size (``client/src/screen_ui/hud/minimap``).
"""
from __future__ import annotations

import argparse
import struct
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

import numpy as np
from flatbuffers import encode, number_types as kinds
from flatbuffers.table import Table
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
HD = "hd"
#: Painted this much larger and then averaged: sprites land between pixels.
SUPERSAMPLED = 2
QUALITY = 85


def factor(width: int) -> int:
    """How much larger than the original; at most 3600 pixels wide."""
    return 4 if width <= 480 else 3 if width <= 1200 else 2


class Node:
    """The fields of one FlatBuffers table by their number in the schema."""

    def __init__(self, table: Table) -> None:
        self.table = table

    def at(self, field: int) -> int:
        return self.table.Offset(4 + 2 * field)

    def number(self, field: int, kind=kinds.Uint32Flags) -> int:
        offset = self.at(field)
        return self.table.Get(kind, self.table.Pos + offset) if offset else 0

    def text(self, field: int) -> str:
        offset = self.at(field)
        return self.table.String(self.table.Pos + offset).decode() if offset else ""

    def texts(self, field: int) -> list[str]:
        offset = self.at(field)
        if not offset:
            return []
        start = self.table.Vector(offset)
        return [self.table.String(start + 4 * i).decode() for i in range(self.table.VectorLen(offset))]

    def shorts(self, field: int) -> np.ndarray:
        offset = self.at(field)
        if not offset:
            return np.zeros(0, np.uint16)
        return np.frombuffer(self.table.Bytes, "<u2", self.table.VectorLen(offset), self.table.Vector(offset))

    def nodes(self, field: int) -> list["Node"]:
        offset = self.at(field)
        if not offset:
            return []
        start = self.table.Vector(offset)
        return [Node(Table(self.table.Bytes, self.table.Indirect(start + 4 * i))) for i in range(self.table.VectorLen(offset))]


def read_map(path: Path) -> Node:
    """The `S2cMapResource` in the length-prefixed `S2cWrapper` of a map file."""
    data = bytearray(path.read_bytes())
    wrapper = Node(Table(data, 4 + struct.unpack_from("<I", data, 4)[0]))
    body = wrapper.at(1)
    return Node(Table(data, wrapper.table.Indirect(wrapper.table.Pos + body)))


@lru_cache(maxsize=512)
def sprite(path: Path, size: tuple[int, int]) -> Image.Image | None:
    """A picture at the size it has on the canvas, with premultiplied colours."""
    if not path.is_file():
        return None
    picture = Image.open(path).convert("RGBA").convert("RGBa")
    return picture.resize(size, Image.Resampling.BOX if picture.width >= size[0] else Image.Resampling.BILINEAR)


def stored(reference: str) -> str:
    """Where the art folder has a picture that map data names
    (``client/src/platform/package_assets/reference.rs``)."""
    name = reference.removeprefix("/").removeprefix("assets/")
    for source, folder in (("png/source/image/", "img/"), ("png/source/tile/", "tiles/")):
        if name.startswith(source):
            return folder + name.removeprefix(source)
    return name


def enlarged(art: Path, name: str) -> Path:
    path = (art / HD / name).with_suffix(".webp")
    return path if path.is_file() else art / name


def paint(canvas: Image.Image, art: Path, name: str, box: tuple[float, float, float, float]) -> bool:
    left, top, right, bottom = (round(side) for side in box)
    if right <= 0 or bottom <= 0 or left >= canvas.width or top >= canvas.height:
        return True
    picture = sprite(enlarged(art, name), (max(right - left, 1), max(bottom - top, 1)))
    if picture is None:
        return False
    # Source over, for premultiplied colours.
    part = (max(left, 0), max(top, 0), min(right, canvas.width), min(bottom, canvas.height))
    over = np.asarray(picture.crop((part[0] - left, part[1] - top, part[2] - left, part[3] - top)), np.uint16)
    under = np.asarray(canvas.crop(part), np.uint16)
    mixed = over[..., :3] + (under * (255 - over[..., 3:]) + 127) // 255
    canvas.paste(Image.fromarray(mixed.clip(0, 255).astype(np.uint8)), part[:2])
    return True


def draw(art: Path, node: Node, size: tuple[int, int]) -> tuple[Image.Image, set[str]]:
    """The whole map in `size` pixels and the pictures it lacks."""
    world, missing = (node.number(3), node.number(4)), set()
    canvas = Image.new("RGB", size)
    across, down = size[0] / world[0], size[1] / world[1]
    columns, rows, names = node.number(5), node.number(6), node.texts(9)
    folder = stored(node.text(2))
    tiles = node.shorts(10)
    wide, high = size[0] / max(columns, 1), size[1] / max(rows, 1)
    for index in np.flatnonzero(tiles[:columns * rows]):
        row, column = divmod(int(index), columns)
        name = f"{folder}/{names[tiles[index] - 1]}.png"
        if not paint(canvas, art, name, (column * wide, row * high, (column + 1) * wide, (row + 1) * high)):
            missing.add(name)
    sprites = node.texts(11)
    signed = lambda thing, field: thing.number(field, kinds.Int32Flags)
    # Things that stand on the ground are painted from the back to the front.
    scene = sorted(node.nodes(13), key=lambda thing: signed(thing, 2))
    for thing in [*node.nodes(12), *scene]:
        left, top, right, bottom = (signed(thing, field) for field in (3, 4, 5, 6))
        name = stored(sprites[thing.number(0)])
        if right <= left or bottom <= top or not name:
            continue
        if not paint(canvas, art, name, (left * across, top * down, right * across, bottom * down)):
            missing.add(name)
    return canvas, missing


def convert(art: Path, out: Path, path: Path) -> str:
    """Write the minimap of one map; what to say about it."""
    node = read_map(path)
    name = stored(node.text(1))
    with Image.open(art / name) as original:
        width, height = original.size
    times = factor(width)
    size = (width * times, height * times)
    picture, missing = draw(art, node, (size[0] * SUPERSAMPLED, size[1] * SUPERSAMPLED))
    target = (out / name).with_suffix(".webp")
    target.parent.mkdir(parents=True, exist_ok=True)
    picture.resize(size, Image.Resampling.BOX).save(target, quality=QUALITY, method=6)
    lacks = f", lacks {len(missing)}: {sorted(missing)[:3]}" if missing else ""
    return f"{name}: {node.text(0)} {width}x{height} -> {size[0]}x{size[1]}{lacks}"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("art", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--only", nargs="*", help="the ids of the maps to draw")
    parser.add_argument("--workers", type=int, default=4)
    args = parser.parse_args()
    maps = [path for path in sorted((args.art / "maps").glob("*.fbs")) if not args.only or path.stem in args.only]
    with ProcessPoolExecutor(args.workers) as pool:
        for job in [pool.submit(convert, args.art, args.out, path) for path in maps]:
            print(job.result(), flush=True)


if __name__ == "__main__":
    main()
