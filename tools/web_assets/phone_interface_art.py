#!/usr/bin/env python3
"""Add the window and key pictures of the phone to its art folder.

The phone draws the map and the actors from the originals. Icons, heads and
backdrops of its windows come from the enlarged copies (``hd/``), and the round
keys and the frames have painted pictures (``ui/phone-keys``,
``ui/phone-frames``). The list has to match
``client/crates/godot-client/src/interface_art.rs``.

    phone_interface_art.py --assets assets --art <the phone's art folder>
"""

from __future__ import annotations

import argparse
import shutil
from pathlib import Path

PICTURES = (
    "hd/items/*.webp",
    "hd/skills/*_icon.webp",
    "hd/ui/character-team/portraits/**/*.webp",
    "hd/ui/dialogue/heads/**/*.webp",
    "hd/ui/session/*.webp",
    "hd/ui/tasks/*.webp",
    "hd/ui/character-creation/**/*.webp",
    "ui/phone-keys/*.webp",
    "ui/phone-frames/*.webp",
)

# The figures of these pages move, forty pictures each, and all of them are in
# memory at once: they get the height they are drawn with.
MOVING = "hd/ui/character-creation/heroes"
MOVING_HEIGHT = 640


def add(assets: Path, art: Path) -> dict[str, tuple[int, int]]:
    """Copies the pictures; pattern -> (files, bytes)."""
    added = {}
    for pattern in PICTURES:
        files = [path for path in assets.glob(pattern) if path.is_file()]
        if not files:
            raise SystemExit(f"no picture for {pattern} in {assets}")
        for path in files:
            target = art / path.relative_to(assets)
            target.parent.mkdir(parents=True, exist_ok=True)
            if path.parent == assets / MOVING:
                shrink(path, target)
            else:
                shutil.copyfile(path, target)
        added[pattern] = (len(files), sum((art / path.relative_to(assets)).stat().st_size for path in files))
    return added


def shrink(path: Path, target: Path) -> None:
    from PIL import Image

    with Image.open(path) as picture:
        width = round(picture.width * MOVING_HEIGHT / picture.height)
        # Colours count by their alpha, or the figure gets a dark rim.
        small = picture.convert("RGBa").resize((width, MOVING_HEIGHT), Image.Resampling.LANCZOS)
        small.convert("RGBA").save(target, quality=92, method=4)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--art", type=Path, required=True)
    args = parser.parse_args()
    for pattern, (files, size) in add(args.assets, args.art).items():
        print(f"{pattern}: {files} files, {size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
