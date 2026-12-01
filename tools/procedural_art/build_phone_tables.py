"""Build the phone client's procedural-art tables (no pixels).

    uv run --with pillow python tools/procedural_art/build_phone_tables.py phone/public/art

Same measurements as `build_meta.py` (mean opaque colour, roughness, box,
coverage), split into three compact little-endian tables keyed by the low
32 bits of FNV-1a 64 of the `assets/`-relative path, sorted by key:

    tiles.bin    b"XPT1" u32 count, count x {u32 key, u8 r g b, u8 rough}         (8 B)
    objects.bin  b"XPO1" u32 count, count x {u32 key, u16 w h x0 y0 x1 y1,
                                             u8 r g b, u8 cover}                    (20 B)
    actors.bin   b"XPA1" u32 count, count x {u32 key, u8 r g b, u8 0}              (8 B)
    shapes.bin   b"XPS1" u32 count, count x {u32 key, u8 mask[32]}                 (36 B)

shapes = img/**: a 16x16 occupancy grid over the opaque box (bit = the cell is
mostly opaque), row-major, LSB first. Only the silhouette — no colour, no texture.

tiles = tiles/**, objects = img/**, actors = <enemies|npcs|pets|summons>/sheets/<id>.png.
A 32-bit key collision inside one table keeps the first path (sorted) and is reported.
"""
import os
import struct
import sys
from multiprocessing import Pool

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from build_meta import ROOT, measure  # noqa: E402

ACTOR_DIRS = ["enemies", "npcs", "pets", "summons"]


def png_paths(directory: str):
    found = []
    for base, _, files in os.walk(os.path.join(ROOT, directory)):
        found += [os.path.join(base, f) for f in files if f.lower().endswith(".png")]
    return sorted(found)


def relative(path: str) -> str:
    return os.path.relpath(path, ROOT).replace(os.sep, "/")


def measure_all(paths):
    with Pool() as pool:
        return list(pool.imap(measure, paths, chunksize=64))


def unique(rows, name):
    """Sort by key; drop (and report) rows whose 32-bit key repeats."""
    rows.sort(key=lambda r: r[0])
    out, dropped = [], 0
    for row in rows:
        if out and out[-1][0] == row[0]:
            dropped += 1
            continue
        out.append(row)
    if dropped:
        print(f"{name}: {dropped} 32-bit key collisions dropped", file=sys.stderr)
    return out


MASK = 16


def silhouette(path: str):
    """(key, 32 mask bytes) for one scene image: which 16x16 cells of its
    opaque box are mostly opaque. None for unreadable or blank images."""
    from PIL import Image
    try:
        alpha = Image.open(path).convert("RGBA").getchannel("A")
    except Exception:
        return None
    box = alpha.point(lambda a: 255 if a > 16 else 0).getbbox()
    if box is None:
        return None
    grid = alpha.crop(box).resize((MASK, MASK), Image.BOX)
    bits = bytearray(MASK * MASK // 8)
    for i, value in enumerate(grid.getdata()):
        if value >= 96:
            bits[i // 8] |= 1 << (i % 8)
    return (fnv32(relative(path)), bytes(bits))


def fnv32(text: str) -> int:
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value & 0xFFFFFFFF


def u16(v: int) -> int:
    return max(0, min(0xFFFF, v))


def write(path: str, magic: bytes, fmt: str, rows):
    with open(path, "wb") as out:
        out.write(magic + struct.pack("<I", len(rows)))
        for row in rows:
            out.write(struct.pack(fmt, *row))
    print(f"{len(rows)} rows -> {path} ({os.path.getsize(path)} B)", file=sys.stderr)


def main():
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    out_dir = sys.argv[1]
    os.makedirs(out_dir, exist_ok=True)

    tiles, objects, actors = [], [], []
    groups = [("tiles", png_paths("tiles")), ("img", png_paths("img"))]
    groups += [(d, [p for p in png_paths(d) if relative(p).startswith(f"{d}/sheets/")]) for d in ACTOR_DIRS]
    for group, paths in groups:
        for path, m in zip(paths, measure_all(paths)):
            if m is None:
                continue
            key = m[0] & 0xFFFFFFFF
            _, w, h, x0, y0, x1, y1, r, g, b, rough, cover = m
            if group == "tiles":
                tiles.append((key, r, g, b, rough))
            elif group == "img":
                objects.append((key, u16(w), u16(h), u16(x0), u16(y0), u16(x1), u16(y1), r, g, b, cover))
            else:
                actors.append((key, r, g, b, 0))

    write(os.path.join(out_dir, "tiles.bin"), b"XPT1", "<I4B", unique(tiles, "tiles"))
    write(os.path.join(out_dir, "objects.bin"), b"XPO1", "<I6H4B", unique(objects, "objects"))
    write(os.path.join(out_dir, "actors.bin"), b"XPA1", "<I4B", unique(actors, "actors"))
    with Pool() as pool:
        shapes = [row for row in pool.imap(silhouette, png_paths("img"), chunksize=32) if row]
    write(os.path.join(out_dir, "shapes.bin"), b"XPS1", "<I32s", unique(shapes, "shapes"))


if __name__ == "__main__":
    main()
