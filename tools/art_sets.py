#!/usr/bin/env python3
"""Put the original and the enlarged pictures side by side in one art folder.

    uv run python tools/art_sets.py --original <art> --enlarged <art> --out <art>

The enlarged set names its pictures like the originals, but they may be WebP
(``ui/x.webp`` for ``ui/x.png``), which takes about an eighth of the space of
PNG. Every window, icon, cursor, portrait, effect, aura and map picture that is in
both goes into --out twice: the original at its own path, the enlarged one, byte
for byte, under ``hd/``. A player swaps the two sets with 系统设置 界面图片.
Pictures without another version, and every other file of --out, stay as they
are. --original and --enlarged are only read. When --out has both versions already,
its originals must be those of --original: other ones are not written over.

The enlarged set may also have actor sheets whose cells are cut to the part
that is drawn on (``tools/cut_actor_sheets.py`` makes them); ``cells.json`` in
its root names the cut of each. They go under ``hd/`` too, and their entries
into ``hd/cells.json``. The sheets that players and mounts are put together from
are taken only from a folder with ``layers.json``, where all have the same scale
(``tools/enlarge_layers.py``). Run ``tools/effect_memory.py`` afterwards.
``build_support/enlarged_art.rs`` checks the result.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
from pathlib import Path

FOLDERS = ("ui", "items", "skills", "tiles", "img", "maps", "npcs/sheets", "player/effects",
           "png/source/magic")
PORTRAIT = "_portrait"
HD = "hd"
CELLS = "cells.json"
EFFECTS = "effects.json"
LAYERS = "layers.json"
KINDS = (".png", ".jpg", ".webp")

Size = tuple[int, int]


def picture_size(path: Path) -> Size:
    """Width and height of a PNG, WebP or JPEG file."""
    with path.open("rb") as file:
        head = file.read(30)
    if head[:8] == b"\x89PNG\r\n\x1a\n":
        return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")
    if head[:4] == b"RIFF" and head[8:12] == b"WEBP":
        number = lambda at, size: int.from_bytes(head[at:at + size], "little")
        if head[12:16] == b"VP8X":
            return number(24, 3) + 1, number(27, 3) + 1
        if head[12:16] == b"VP8L":
            return (number(21, 4) & 0x3FFF) + 1, (number(21, 4) >> 14 & 0x3FFF) + 1
        if head[12:16] == b"VP8 ":
            return number(26, 2) & 0x3FFF, number(28, 2) & 0x3FFF
    if head[:2] == b"\xff\xd8":
        data, at = path.read_bytes(), 2
        while data[at + 1] not in (0xC0, 0xC1, 0xC2):
            at += 2 + int.from_bytes(data[at + 2:at + 4], "big")
        return int.from_bytes(data[at + 7:at + 9], "big"), int.from_bytes(data[at + 5:at + 7], "big")
    raise ValueError(f"{path} is no PNG, WebP or JPEG picture")


def same_shape(small: Size, large: Size) -> bool:
    """Whether one size is the other enlarged; a side may be rounded to a pixel."""
    return abs(small[0] * large[1] - small[1] * large[0]) <= max(small)


def pairs(original: Path, enlarged: Path) -> dict[str, str]:
    """Original to enlarged picture, for all that are not the same file."""
    found = {}
    for folder in FOLDERS:
        for path in sorted((enlarged / folder).rglob("*")):
            if path.suffix not in KINDS:
                continue
            if folder == "npcs/sheets" and not path.stem.endswith(PORTRAIT):
                continue
            large = path.relative_to(enlarged).as_posix()
            names = (str(Path(large).with_suffix(kind)) for kind in (".png", ".jpg"))
            name = next((name for name in names if (original / name).is_file()), large)
            small = original / name
            if not small.is_file() or small.read_bytes() == path.read_bytes():
                continue
            if name in found:
                raise ValueError(f"{name} has two enlarged pictures")
            if not same_shape(picture_size(small), picture_size(path)):
                raise ValueError(f"{name}: the two pictures have different shapes")
            found[name] = large
    return found


def put(source: Path, target: Path) -> None:
    """A copy that never writes through a link another folder shares."""
    target.parent.mkdir(parents=True, exist_ok=True)
    partial = target.with_name(target.name + ".part")
    shutil.copyfile(source, partial)
    os.replace(partial, target)


def read_entries(folder: Path, name: str) -> dict | list:
    path = folder / name
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def sheet_copies(enlarged: Path, sheet: str) -> list[str]:
    """The enlarged file of a sheet, or its files for each direction."""
    whole = Path(sheet).with_suffix(".webp")
    if (enlarged / whole).is_file():
        return [str(whole)]
    parts = [str(whole.with_stem(f"{whole.stem}_{row}")) for row in range(8)]
    return [part for part in parts if (enlarged / part).is_file()]


def other_originals(original: Path, out: Path, names: list[str]) -> list[str]:
    """Those that an earlier run put into ``out`` from other originals."""
    has_copy = lambda name: any((out / HD / name).with_suffix(kind).is_file() for kind in KINDS)
    known = [name for name in names if (out / name).is_file() and (has_copy(name) or sheet_copies(out / HD, name))]
    return [name for name in known if (out / name).read_bytes() != (original / name).read_bytes()]


def build(original: Path, enlarged: Path, out: Path) -> list[str]:
    """Fill ``out``; the enlarged pictures and sheets that are now under ``hd/``."""
    if out.resolve() in (original.resolve(), enlarged.resolve()):
        raise ValueError("--out must be a folder of its own")
    found = pairs(original, enlarged)
    sheets = read_entries(enlarged, CELLS)
    actors = [*sheets, *read_entries(enlarged, LAYERS)]
    if wrong := other_originals(original, out, [*found, *actors]):
        raise ValueError(f"--out has other originals of {len(wrong)} pictures, such as {wrong[0]}")
    for name, large in found.items():
        put(original / name, out / name)
        put(enlarged / large, out / HD / large)
        for old in set(KINDS) - {Path(large).suffix}:
            (out / HD / name).with_suffix(old).unlink(missing_ok=True)
    names = list(found.values())
    for sheet in actors:
        copies = sheet_copies(enlarged, sheet)
        put(original / sheet, out / sheet)
        for old in [*sheet_copies(out / HD, sheet), sheet]:
            (out / HD / old).unlink(missing_ok=True)
        for copy in copies:
            put(enlarged / copy, out / HD / copy)
        names += copies
    if sheets:
        merged = read_entries(out / HD, CELLS) | sheets
        text = json.dumps(merged, indent=0, sort_keys=True, ensure_ascii=False)
        (out / HD / CELLS).write_text(text + "\n", encoding="utf-8")
    return names


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("original", "enlarged", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    names = build(args.original, args.enlarged, args.out)
    size = sum((args.out / HD / name).stat().st_size for name in names)
    print(f"{len(names)} pictures in two versions; the enlarged ones take {size / 1e6:.0f} MB")


if __name__ == "__main__":
    main()
