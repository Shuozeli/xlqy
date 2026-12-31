#!/usr/bin/env python3
"""Give enlarged pictures the colours of their originals.

    uv run --with pillow --with numpy --with scipy python tools/restore_colours.py \\
        --original <art> --enlarged <art> --out <folder> [--list <names.txt>]

The enlarging model saw see-through pictures on black. What is half clear came
back half black, so most skill effects, flames, water and glows were drawn much
darker than the originals. Here the coarse colour of the original, without its
detail, replaces that of the enlarged picture; the new detail and the outline
stay. A picture is changed when its mean colour is off, together with all other
frames of its animation, so that nothing flickers.

--enlarged has PNG pictures; --out gets the changed ones as PNG under the same
names, to be used instead by ``tools/cut_actor_sheets.py`` and
``tools/enlarge_layers.py``, or as WebP by ``tools/art_sets.py``. --list limits the
work to the names in a file. Both art folders are only read.
"""
from __future__ import annotations

import argparse
import os
import re
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

Image.MAX_IMAGE_PIXELS = None
#: A mean brightness under this share, or a mean channel this far away, is off.
DARK, FAR = 0.92, 15
#: Less cover than this has no colour of its own.
CLEAR = 0.004
FRAME = re.compile(r"_f\d+$")


def split(picture: Image.Image) -> tuple[np.ndarray, np.ndarray]:
    """Colour (0 to 255) and cover (0 to 1)."""
    values = np.asarray(picture.convert("RGBA")).astype(np.float32)
    return values[..., :3], values[..., 3] / 255


def mean(picture: Image.Image) -> np.ndarray:
    colour, cover = split(picture)
    return (colour * cover[..., None]).sum((0, 1)) / max(float(cover.sum()), 1)


def is_off(original: Image.Image, enlarged: Image.Image) -> bool:
    small, large = mean(original), mean(enlarged)
    if small.sum() <= 30:
        return False
    return bool(large.mean() < DARK * small.mean() or abs(small - large).max() > FAR)


def coarse(colour: np.ndarray, cover: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """The colour around each pixel, from ``colour`` times ``cover``, and the cover there."""
    weight = gaussian_filter(cover, 1)
    parts = [gaussian_filter(colour[..., k], 1) for k in range(3)]
    return np.stack(parts, -1) / np.maximum(weight, 1e-4)[..., None], weight


def resized(plane: np.ndarray, size: tuple[int, int], how: Image.Resampling) -> np.ndarray:
    return np.asarray(Image.fromarray(plane.astype(np.float32), "F").resize(size, how))


def restored(original: Image.Image, enlarged: Image.Image) -> Image.Image:
    """Compared at the size of the original: only its coarse colour is wanted."""
    size = original.size
    colour, cover = split(original)
    large, large_cover = split(enlarged)
    small = lambda plane: resized(plane, size, Image.Resampling.BOX)
    shrunk = np.stack([small(large[..., k] * large_cover) for k in range(3)], -1)
    wanted, a = coarse(colour * cover[..., None], cover)
    there, b = coarse(shrunk, small(large_cover))
    change = (wanted - there) * np.clip(np.minimum(a, b) / CLEAR, 0, 1)[..., None]
    out = np.asarray(enlarged.convert("RGBA")).copy()
    for k in range(3):
        grown = resized(change[..., k], enlarged.size, Image.Resampling.BILINEAR)
        out[..., k] = np.clip(large[..., k] + grown, 0, 255).round()
    return Image.fromarray(out, "RGBA")


def check(original: Path, enlarged: Path) -> bool:
    with Image.open(original) as small, Image.open(enlarged) as large:
        return is_off(small, large)


def convert(original: Path, enlarged: Path, out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    with Image.open(original) as small, Image.open(enlarged) as large:
        restored(small, large).save(out, compress_level=1)


def build(original: Path, enlarged: Path, out: Path, names: list[str] | None = None) -> list[str]:
    """Fill ``out``; the names of the pictures that were changed."""
    if names is None:
        names = [path.relative_to(enlarged).as_posix() for path in sorted(enlarged.rglob("*.png"))]
    names = [name for name in names if (original / name).is_file() and (enlarged / name).is_file()]
    animations = defaultdict(list)
    for name in names:
        animations[FRAME.sub("", name.removesuffix(".png"))].append(name)
    with ProcessPoolExecutor(max(1, (os.cpu_count() or 2) // 2)) as workers:
        off = workers.map(check, [original / n for n in names], [enlarged / n for n in names], chunksize=8)
        wrong = {name for name, is_wrong in zip(names, off) if is_wrong}
        changed = [name for frames in animations.values() if wrong & set(frames) for name in frames]
        jobs = [workers.submit(convert, original / n, enlarged / n, out / n) for n in changed]
        for job in jobs:
            job.result()
    return changed


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("original", "enlarged", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--list", type=Path)
    args = parser.parse_args()
    names = args.list.read_text(encoding="utf-8").split("\n") if args.list else None
    print(f"{len(build(args.original, args.enlarged, args.out, names))} pictures got their colours back")


if __name__ == "__main__":
    main()
