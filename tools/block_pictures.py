#!/usr/bin/env python3
"""Store the enlarged world pictures the way the graphics card keeps them.

    uv run --with pillow --with numpy --with etcpak --with zstandard \\
        python tools/block_pictures.py --art <art> --out <art>/bc

A WebP is small on disk, but the client unpacks it to four bytes for each
pixel. BC7 blocks take one byte and go to the graphics card as they are. This
tool writes every enlarged effect, ground tile, map object and actor sheet of
``<art>/hd`` (``tools/art_sets.py``) as an ``.xbp`` file: each frame cut to what
is drawn on it, compressed to BC7, then packed with zstd.

``effects.json`` has the memory of each effect. A file that is newer than its
picture is kept. The client
reads the files in ``client/src/platform/package_assets/blocks``; the format is
described there.
"""
from __future__ import annotations

import argparse
import json
import struct
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import etcpak
import numpy as np
import zstandard
from PIL import Image

from art_sets import CELLS, EFFECTS, HD, picture_size, read_entries, sheet_copies

Image.MAX_IMAGE_PIXELS = None
# `BLOCK_COPIES` of `build_support/enlarged_art.rs`; the click marker lies on the
# ground. The windows draw the heroes of the character creation, 40 pictures of a
# whole screen each: their colours are premultiplied, and none is cut.
WINDOWS = "ui/character-creation/heroes"
FOLDERS = ("skills", "tiles", "img", "png/source/magic", "ui/click-marker", WINDOWS)
KIND = ".xbp"
MAGIC = b"XBP1"
BLOCK = 4
#: BC7 bytes in one zstd frame: about a millisecond of unpacking.
CHUNK = 256 * 1024
LEVEL = 19

Box = tuple[int, int, int, int]


def kept_box(alpha: np.ndarray) -> Box:
    """What is drawn on, with a one-pixel border, in whole blocks; an empty
    frame keeps nothing. The box may end outside the frame."""
    rows, columns = np.flatnonzero(alpha.any(axis=1)), np.flatnonzero(alpha.any(axis=0))
    if not len(rows):
        return 0, 0, 0, 0
    height, width = alpha.shape
    left, top = max(int(columns[0]) - 1, 0), max(int(rows[0]) - 1, 0)
    right, bottom = min(int(columns[-1]) + 2, width), min(int(rows[-1]) + 2, height)
    whole = lambda length: -(-length // BLOCK) * BLOCK
    return left, top, whole(right - left), whole(bottom - top)


def spread_colour(frame: np.ndarray) -> np.ndarray:
    """Clear pixels take the colour of what is drawn beside them: the card
    mixes neighbours, and a black one would leave a dark edge."""
    colour, clear = frame.copy(), frame[..., 3] == 0
    if not clear.any():
        return colour
    colour[clear] = 0
    known = ~clear
    for _ in range(BLOCK):
        weight = np.pad(known, 1).astype(np.uint16)
        total = np.pad(colour[..., :3].astype(np.uint16) * known[..., None], ((1, 1), (1, 1), (0, 0)))
        around = lambda a: sum(np.roll(a, (y, x), (0, 1)) for y in (-1, 0, 1) for x in (-1, 0, 1))[1:-1, 1:-1]
        count = around(weight)
        new = ~known & (count > 0)
        if not new.any():
            break
        colour[new, :3] = around(total)[new] // count[new][:, None]
        known = known | new
    return colour


def premultiplied(picture: np.ndarray) -> np.ndarray:
    out, cover = picture.copy(), picture[..., 3:].astype(np.uint16)
    out[..., :3] = (picture[..., :3] * cover + 127) // 255
    return out


def blocks(frame: np.ndarray, box: Box, window: bool = False) -> bytes:
    """The BC7 blocks of ``box``; outside the frame its edge goes on."""
    x, y, width, height = box
    part = frame[y:y + height, x:x + width]
    over = ((0, height - part.shape[0]), (0, width - part.shape[1]), (0, 0))
    part = np.pad(part, over, mode="edge")
    part = premultiplied(part) if window else spread_colour(part)
    return bytes(etcpak.compress_bc7(part.tobytes(), width, height))


def packed(raw: bytes) -> bytes:
    compressor = zstandard.ZstdCompressor(level=LEVEL)
    chunks = (compressor.compress(raw[at:at + CHUNK]) for at in range(0, len(raw), CHUNK))
    return b"".join(struct.pack("<I", len(chunk)) + chunk for chunk in chunks)


def pack_file(sheet: np.ndarray, columns: int, rows: int, window: bool = False) -> tuple[bytes, int]:
    """The ``.xbp`` file of a grid of frames and the memory of all its frames."""
    height, width = sheet.shape[0] // rows, sheet.shape[1] // columns
    table, body, memory = [], b"", 0
    for row in range(rows):
        for column in range(columns):
            frame = sheet[row * height:(row + 1) * height, column * width:(column + 1) * width]
            box = kept_box(np.ones((height, width)) if window else frame[..., 3])
            data = packed(blocks(frame, box, window)) if box[2] else b""
            table.append(struct.pack("<4H2I", *box, len(body), len(data)))
            body += data
            memory += box[2] * box[3]
    head = MAGIC + struct.pack("<4H", columns, rows, width, height)
    return head + b"".join(table) + body, memory


def stored(target: Path, grid: tuple[int, int], frame: tuple[int, int], sources: list[Path]) -> int | None:
    """The memory of a file made from ``sources`` as they are now."""
    if not target.is_file() or target.stat().st_mtime <= max(path.stat().st_mtime for path in sources):
        return None
    with target.open("rb") as file:
        if file.read(12) != MAGIC + struct.pack("<4H", *grid, *frame):
            return None
        table = np.frombuffer(file.read(16 * grid[0] * grid[1]), "<u2").reshape(-1, 8).astype(int)
    return int((table[:, 2] * table[:, 3]).sum())


def pixels(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("RGBA"))


def convert(art: Path, out: Path, name: str, cell: dict | None) -> tuple[str, int]:
    """Write the file of one original; the memory it takes."""
    original = picture_size(art / name)
    sources = [art / HD / copy for copy in sheet_copies(art / HD, name)]
    grid = (1, 1)
    if cell:
        grid = original[0] // cell["cell"][0], original[1] // cell["cell"][1]
    parts = [picture_size(path) for path in sources]
    frame = parts[0][0] // grid[0], sum(height for _, height in parts) // grid[1]
    target = (out / name).with_suffix(KIND)
    memory = stored(target, grid, frame, sources)
    if memory is None:
        data, memory = pack_file(np.concatenate([pixels(path) for path in sources]), *grid, name.startswith(WINDOWS))
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    return name, memory


def names(art: Path) -> list[str]:
    """The originals with a block picture of their WebP copy, besides the sheets."""
    found = []
    for folder in FOLDERS:
        for path in sorted((art / HD / folder).rglob("*.webp")):
            found.append(str(path.relative_to(art / HD).with_suffix(".png")))
    return found


def build(art: Path, out: Path, workers: int | None = None) -> dict[str, int]:
    """Fill ``out``; the memory of each picture."""
    cells = read_entries(art / HD, CELLS)
    memory = {}
    with ProcessPoolExecutor(workers) as pool:
        jobs = [pool.submit(convert, art, out, name, cells.get(name)) for name in [*names(art), *cells]]
        for job in jobs:
            name, size = job.result()
            memory[name] = size
    effects = defaultdict(int)
    for name, size in memory.items():
        if name.startswith("skills/"):
            effects[name.rsplit("_f", 1)[0]] += size
    out.mkdir(parents=True, exist_ok=True)
    text = json.dumps(effects, indent=0, sort_keys=True, ensure_ascii=False)
    (out / EFFECTS).write_text(text + "\n", encoding="utf-8")
    return memory


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("art", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    memory = build(args.art, args.out)
    files = sum(path.stat().st_size for path in args.out.rglob("*" + KIND))
    print(f"{len(memory)} pictures, {sum(memory.values()) / 1e6:.0f} MB in the graphics card, "
          f"{files / 1e6:.0f} MB on disk")


if __name__ == "__main__":
    main()
