#!/usr/bin/env python3
"""Write down how much memory each enlarged skill effect takes.

    uv run --with pillow python tools/effect_memory.py --art <art>

The client keeps every frame of an effect, without the empty part around the
drawing. This tool measures that for the WebP frames in ``<art>/hd/skills`` and
writes ``<art>/hd/effects.json``, which ``build_support/enlarged_art.rs`` compiles
into the client: the skills of the quick bar are loaded at map entry only as
far as they fit (``game_render/preload/effect_lru.rs``). Run it after
``tools/art_sets.py``. The frames keep their full size (owner, 2026-12-23); as
block pictures (``tools/block_pictures.py``) the largest effect takes 56 MB.
"""
from __future__ import annotations

import argparse
import json
import os
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from PIL import Image

from art_sets import EFFECTS, HD


def kept_bytes(frame: Image.Image) -> int:
    """Memory of a frame in the client: the drawn part and a pixel around it."""
    box = frame.convert("RGBA").getchannel("A").getbbox()
    if box is None:
        return 4
    width = min(box[2] + 1, frame.width) - max(box[0] - 1, 0)
    height = min(box[3] + 1, frame.height) - max(box[1] - 1, 0)
    return width * height * 4


def measure(path: Path) -> int:
    with Image.open(path) as frame:
        return kept_bytes(frame)


def build(art: Path) -> dict[str, int]:
    """The bytes of every effect, also written to ``hd/effects.json``."""
    root = art / HD
    frames = [path for path in sorted((root / "skills").rglob("*.webp")) if "_f" in path.stem]
    sizes = defaultdict(int)
    with ProcessPoolExecutor(max(1, (os.cpu_count() or 2) - 2)) as workers:
        for path, size in zip(frames, workers.map(measure, frames, chunksize=16)):
            sizes[path.relative_to(root).as_posix().rsplit("_f", 1)[0]] += size
    text = json.dumps(sizes, indent=0, sort_keys=True, ensure_ascii=False)
    (root / EFFECTS).write_text(text + "\n", encoding="utf-8")
    return dict(sizes)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--art", type=Path, required=True)
    sizes = build(parser.parse_args().art)
    print(f"{len(sizes)} effects, the largest takes {max(sizes.values()) / 1e6:.0f} MB")


if __name__ == "__main__":
    main()
