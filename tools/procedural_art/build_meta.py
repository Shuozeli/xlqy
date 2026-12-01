"""Build the procedural-art layout table (no pixels) from the package images.

    uv run --with pillow python tools/procedural_art/build_meta.py

The phone client draws every world image procedurally. It still needs to
know *where* an object sits inside its canvas and roughly what colour the
ground is, so this tool records per image only: canvas size, opaque
bounding box, mean opaque colour, luma roughness and coverage. Output is a
sorted little-endian table keyed by FNV-1a 64 of the `assets/`-relative path:

    b"XPA1" u32 count, then count x 26 bytes:
    u64 hash | u16 w h | u16 x0 y0 x1 y1 | u8 r g b | u8 rough | u8 cover | u8 0
"""
import os
import struct
import sys
from multiprocessing import Pool

from PIL import Image

ROOT = os.path.join(os.path.dirname(__file__), "..", "..", "assets")
OUT = os.path.join(os.path.dirname(__file__), "..", "..", "client", "src", "platform",
                   "package_assets", "procedural", "art_meta.bin")
DIRS = ["tiles", "img", "skills", "items", "png", "enemies", "npcs", "pets", "summons"]


def fnv1a(text: str) -> int:
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def measure(path: str):
    relative = os.path.relpath(path, ROOT).replace(os.sep, "/")
    try:
        image = Image.open(path).convert("RGBA")
    except Exception:
        return None
    w, h = image.size
    small = image if w * h <= 65536 else image.resize((max(1, w // 4), max(1, h // 4)))
    sw, sh = small.size
    alpha = small.getchannel("A")
    box = alpha.point(lambda a: 255 if a > 16 else 0).getbbox()
    if box is None:
        return (fnv1a(relative), w, h, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    pixels = [p for p in small.crop(box).getdata() if p[3] > 16]
    n = len(pixels)
    r = sum(p[0] for p in pixels) // n
    g = sum(p[1] for p in pixels) // n
    b = sum(p[2] for p in pixels) // n
    luma = [0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2] for p in pixels]
    mean = sum(luma) / n
    rough = min(255, int((sum((v - mean) ** 2 for v in luma) / n) ** 0.5 * 2))
    area = (box[2] - box[0]) * (box[3] - box[1])
    cover = min(255, n * 255 // max(1, area))
    fx, fy = w / sw, h / sh
    x0, y0, x1, y1 = (int(box[0] * fx), int(box[1] * fy), min(w, int(box[2] * fx + 0.999)),
                      min(h, int(box[3] * fy + 0.999)))
    return (fnv1a(relative), w, h, x0, y0, x1, y1, r, g, b, rough, cover)


def main():
    paths = []
    for directory in DIRS:
        for base, _, files in os.walk(os.path.join(ROOT, directory)):
            paths += [os.path.join(base, f) for f in files if f.lower().endswith(".png")]
    with Pool() as pool:
        rows = [row for row in pool.imap_unordered(measure, paths, chunksize=64) if row]
    rows.sort()
    with open(OUT, "wb") as out:
        out.write(b"XPA1" + struct.pack("<I", len(rows)))
        for row in rows:
            out.write(struct.pack("<Q6H5Bx", *row))
    print(f"{len(rows)} images -> {os.path.relpath(OUT)}", file=sys.stderr)


if __name__ == "__main__":
    main()
