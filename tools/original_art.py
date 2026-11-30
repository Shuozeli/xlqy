#!/usr/bin/env python3
"""Shared helpers for exporting shipped art from the original .Img sources.

- `Resolver`: static model of KmBigList::Find over xlqy2.ini (patch archives
  first, last listed first; then main archives, last listed first; a path
  present with different content in two main archives is refused). Entries are
  joined to names with the verified UTF-8 FNV-1a bijection
  (tools/item_icon_source.py). Paths under game_data/extracted are mislabelled
  and are never used.
- `Img`: numpy decoder with exactly the semantics of ../img_decode.py ImgFile
  (the exporter every shipped sheet came from), including the engine alpha
  rule (paletted alpha >= 0xC0 and every 16-bit run draw opaque).
- `compress`: the 2026-11-15 lossy step (pngquant 60-90, exact alpha repair,
  oxipng), re-exported from tools/pack_v1_sheets.py.
- `same_art`: the equality used to decide whether a shipped PNG is the
  original: identical alpha, and RGB within the pngquant error band.
"""

from __future__ import annotations

import collections
import struct
from pathlib import Path

import numpy as np

from item_icon_source import normalize_virtual_path, read_big_archive

OPAQUE_FROM = 0xC0
HEAD = struct.Struct("<4sHHHHHH8H")
OFFS = struct.Struct("<II")
FRAME = struct.Struct("<HHHH")

# Band for a fresh re-export written by compress() (exact alpha, pngquant
# 60-90): mean / p99.9 of the per-pixel max |RGB delta| over solid pixels.
# Pixel distance alone cannot separate compressed originals from V1 packs
# (both keep alpha); provenance decides that (restore_original_art.decide).
# Measured on the 860 sheets re-exported on 2026-11-16: mean <= 17.2, p99.9 <= 79.
MAX_MEAN_RGB_DELTA = 20.0
MAX_P999_RGB_DELTA = 96


def ini_sections(text: str) -> dict[str, list[tuple[str, str]]]:
    sections: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
    current = ""
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith((";", "#")):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1].strip()
        elif "=" in line:
            key, value = line.split("=", 1)
            sections[current].append((key.strip(), value.strip()))
    return sections


class Resolver:
    """Static model of KmBigList::Find over the archives listed in xlqy2.ini."""

    def __init__(self, source: Path, only: set[str] | None = None):
        ini = ini_sections((source / "xlqy2.ini").read_bytes().decode("gb18030"))
        names = lambda section: [v for _, v in ini.get(section, []) if v.lower().endswith(".big")]  # noqa: E731
        self.order = list(reversed(names("Patch"))) + list(reversed(names("File")))
        self.patches = set(names("Patch"))
        self.archives = {}
        for name in self.order:
            path = source / name
            if path.exists() and (only is None or Path(name).stem.lower() in only):
                self.archives[name] = read_big_archive(path, name)

    def resolve(self, virtual: str) -> tuple[bytes | None, str]:
        path = normalize_virtual_path(virtual)
        hits = [(n, self.archives[n].by_path[path]) for n in self.order
                if n in self.archives and path in self.archives[n].by_path]
        if not hits:
            return None, "missing"
        first_name, first = hits[0]
        body = first.read_bytes()
        if first_name not in self.patches:
            others = {h.read_bytes() for _, h in hits[1:]}
            if any(o != body for o in others):
                return None, "ambiguous-main-archives"
        return body, first_name


class Img:
    """Decoder equal to ../img_decode.py ImgFile.decode_frame (engine alpha rule)."""

    def __init__(self, data: bytes):
        fields = HEAD.unpack_from(data, 0)
        if fields[0] not in (b"SPR\x00", b"IMG\x00"):
            raise ValueError(f"bad magic {fields[0]!r}")
        self.data = data
        self.width, self.height, self.center_x, self.center_y, self.frames, self.colors = fields[1:7]
        self.vertex = fields[7:]
        defaults = ((0, -5), (-10, 0), (0, 5), (10, 0))
        quads = []
        for i, (dx, dy) in enumerate(defaults):
            vx, vy = self.vertex[i * 2], self.vertex[i * 2 + 1]
            if vx <= 0 and vy <= 0:
                vx, vy = self.center_x + dx, self.center_y + dy
            quads.append((vx - self.center_x, vy - self.center_y))
        self.quad_offsets = quads
        self.is_16bit = self.colors == 0
        pos = HEAD.size
        pal = np.zeros((256, 3), np.uint8)
        if not self.is_16bit:
            raw = np.frombuffer(data, np.uint8, self.colors * 3, pos).reshape(-1, 3)
            pal[: len(raw)] = raw[:256]
            pos += self.colors * 3
        self.palette = pal
        self.offsets = [OFFS.unpack_from(data, pos + i * OFFS.size) for i in range(self.frames)]
        self.base = pos + self.frames * OFFS.size

    def frame_geometry(self, index: int) -> tuple[int, int, int, int]:
        return FRAME.unpack_from(self.data, self.base + self.offsets[index][0])

    def decode_frame(self, index: int) -> np.ndarray:
        """Full-canvas H x W x 4 uint8 RGBA."""
        out = np.zeros((self.height, self.width, 4), np.uint8)
        data, n = self.data, len(self.data)
        fw, fh, ox, oy = self.frame_geometry(index)
        pos = self.base + self.offsets[index][0] + FRAME.size
        W, H = self.width, self.height
        colors = self.colors
        for row in range(fh):
            y = oy + row
            cx, remaining = ox, fw
            while remaining > 0:
                if pos + 2 > n:
                    break
                count, alpha = data[pos], data[pos + 1]
                pos += 2
                if count == 0:
                    break
                if alpha == 0:
                    cx += count
                    remaining -= count
                    continue
                a = 255 if (self.is_16bit or alpha >= OPAQUE_FROM) else alpha
                if self.is_16bit:
                    take = min(count, (n - pos) // 2)
                    words = np.frombuffer(data, "<u2", take, pos).astype(np.uint32)
                    pos += take * 2
                    rgb = np.stack([((words >> 11) & 0x1F) * 255 // 31,
                                    ((words >> 5) & 0x3F) * 255 // 63,
                                    (words & 0x1F) * 255 // 31], axis=1).astype(np.uint8)
                else:
                    take = min(count, n - pos)
                    idx = np.frombuffer(data, np.uint8, take, pos)
                    pos += take
                    rgb = self.palette[idx].copy()
                    if colors < 256:
                        rgb[idx >= colors] = 0
                if 0 <= y < H:
                    xs = np.arange(cx, cx + take)
                    keep = (xs >= 0) & (xs < W)
                    out[y, xs[keep], :3] = rgb[keep]
                    out[y, xs[keep], 3] = a
                cx += take
                remaining -= take
                if take < count:
                    break
        return out

    def frames_array(self) -> list[np.ndarray]:
        return [self.decode_frame(i) for i in range(self.frames)]


def actor_sheet(img: Img, directions: int) -> np.ndarray:
    """Exporter layout of enemy/pet/summon/NPC sheets: canvas cells,
    frames_per_direction columns, ceil(frames / columns) rows."""
    columns = max(1, img.frames // directions)
    rows = -(-img.frames // columns)
    sheet = np.zeros((img.height * rows, img.width * columns, 4), np.uint8)
    for index in range(img.frames):
        y, x = (index // columns) * img.height, (index % columns) * img.width
        sheet[y : y + img.height, x : x + img.width] = img.decode_frame(index)
    return sheet


def compare(shipped: np.ndarray, expected: np.ndarray) -> dict:
    """Pixel comparison of a shipped RGBA image with a fresh original export."""
    if shipped.shape != expected.shape:
        return dict(same=False, exact=False, size_mismatch=True, reason=f"size {shipped.shape[1]}x{shipped.shape[0]} != "
                                       f"{expected.shape[1]}x{expected.shape[0]}")
    alpha_diff = int((shipped[..., 3] != expected[..., 3]).sum())
    cls = lambda a: np.digitize(a, (1, OPAQUE_FROM))  # noqa: E731  0 / 1-191 / 192-255
    alpha_class_diff = int((cls(shipped[..., 3]) != cls(expected[..., 3])).sum())
    visible = expected[..., 3] >= OPAQUE_FROM  # RGB of solid pixels; blended ones barely show
    if visible.any():
        d = np.abs(shipped[..., :3][visible].astype(np.int16) - expected[..., :3][visible].astype(np.int16)).max(axis=1)
        mean, p99, p999 = float(d.mean()), int(np.percentile(d, 99)), int(np.percentile(d, 99.9))
    else:
        mean, p99, p999 = 0.0, 0, 0
    same = alpha_diff == 0 and mean <= MAX_MEAN_RGB_DELTA and p999 <= MAX_P999_RGB_DELTA
    return dict(same=same, alpha_diff_pixels=alpha_diff, alpha_class_diff_pixels=alpha_class_diff,
                exact=alpha_diff == 0 and p999 == 0 and mean == 0.0, p99_rgb_delta=p99, mean_rgb_delta=round(mean, 3), p999_rgb_delta=p999,
                reason=None if same else f"alpha_diff={alpha_diff} mean={mean:.2f} p999={p999}")


def compress(rgba: np.ndarray, out_path: Path) -> dict:
    from pack_v1_sheets import compress as _compress  # pngquant 60-90 + exact alpha + oxipng

    return _compress(np.ascontiguousarray(rgba), out_path)
