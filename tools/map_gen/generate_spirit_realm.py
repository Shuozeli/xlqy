#!/usr/bin/env python3
"""Deterministic map & asset compiler for the XLQY 3.0 「灵材秘境」 map.

Reads `data/maps/custom/spirit_material_realm.json` and writes public-repo
navigation, obstacle, catalogue, trap, and population data under `data/`.

With `--emit-assets <out_dir>`, compiles the complete 128x64 seamless tile set,
2.5D transparent sprites under `img/<map>/`, the true-composited 800x600 minimap
overview JPG, and the size-prefixed `S2cWrapper(S2cMapResource)` FlatBuffers
frame — never committing anything under `assets/`.

When `--art-dir <path>` (or `$XLQY_SPIRIT_ART_DIR`, or the local custom-art
scratch directory) contains processed seamless tiles and RGBA sprites, those
hand-painted assets are compiled directly; otherwise the script falls back to
clean procedural tiles and sprites so public-repo CI never depends on external
art files.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import random
import shutil
import struct
import zlib
from collections import deque
from dataclasses import dataclass
from pathlib import Path

from PIL import Image, ImageDraw

REPO_ROOT = Path(__file__).resolve().parents[2]
BLUEPRINT_PATH = REPO_ROOT / "data/maps/custom/spirit_material_realm.json"

PASSABLE = 0
LOW_OBST = 65534
MAP_OBST = 65535

# AnyS2c::S2cMapResource in schema/protocol/wrapper.fbs (1-based union tag).
ANY_S2C_MAP_RESOURCE = 64
WEB_MAP_NAV_DIGEST_VERSION = 1

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x00000100000001B3

BIOME_ORDER = [
    "plaza",
    "nw_mine",
    "ne_herbs",
    "sw_wood",
    "se_beasts",
    "avenue",
    "border",
]
TILES_PER_BIOME = 32  # 4 cols x 8 rows = 512x512 seamless plate of 128x64 tiles

# Procedural fallback RGB triplets (base, dark, accent) for each biome.
BIOME_FALLBACK_PALETTES: dict[str, tuple[tuple[int, int, int], tuple[int, int, int], tuple[int, int, int]]] = {
    "plaza": ((186, 184, 174), (164, 162, 152), (206, 204, 194)),
    "nw_mine": ((72, 92, 104), (54, 72, 84), (108, 144, 156)),
    "ne_herbs": ((76, 126, 78), (58, 104, 62), (118, 164, 102)),
    "sw_wood": ((54, 102, 88), (40, 82, 70), (88, 148, 134)),
    "se_beasts": ((146, 126, 74), (122, 104, 58), (178, 156, 98)),
    "avenue": ((150, 144, 132), (130, 124, 112), (172, 166, 152)),
    "border": ((38, 54, 66), (26, 40, 52), (76, 104, 116)),
}

# Sprite metadata: name -> (fallback_w, fallback_h, kind, foot_frac, quad_rx, fallback_rgb)
SPRITE_CATALOG: dict[str, tuple[int, int, str, float, int, tuple[int, int, int]]] = {
    # Ground decals (flat on terrain)
    "plaza_formation": (540, 322, "ground", 0.50, 0, (212, 204, 178)),
    "jade_spring_pool": (380, 227, "ground", 0.50, 0, (74, 158, 156)),
    "flower_meadow_patch": (250, 121, "ground", 0.50, 0, (118, 164, 86)),
    "mineral_crack_decal": (250, 114, "ground", 0.50, 0, (66, 134, 138)),
    "autumn_leaf_patch": (250, 134, "ground", 0.50, 0, (186, 132, 64)),
    # Vertical depth-sorted scene props
    "jade_archway": (288, 340, "scene", 0.90, 90, (194, 204, 192)),
    "jade_pillar": (89, 290, "scene", 0.91, 30, (198, 206, 196)),
    "stone_lantern": (90, 175, "scene", 0.91, 24, (176, 166, 144)),
    "crystal_spire_cyan": (230, 255, "scene", 0.88, 62, (88, 176, 192)),
    "ore_monolith_gold": (210, 203, "scene", 0.88, 60, (92, 86, 78)),
    "spirit_peach_tree": (320, 268, "scene", 0.88, 48, (216, 164, 170)),
    "giant_lingzhi_rock": (190, 185, "scene", 0.88, 54, (164, 148, 92)),
    "jianmu_ancient_tree": (339, 370, "scene", 0.90, 56, (56, 118, 96)),
    "mossy_waterfall_rock": (195, 250, "scene", 0.89, 58, (108, 148, 136)),
    "golden_ginkgo_tree": (296, 340, "scene", 0.89, 48, (194, 134, 52)),
    "ancient_totem_stele": (176, 245, "scene", 0.89, 44, (168, 154, 126)),
    "border_cliff_pine": (266, 290, "scene", 0.86, 76, (82, 102, 104)),
}


@dataclass(frozen=True)
class PlacedObject:
    sprite_name: str
    x: int
    y: int
    x1: int
    y1: int
    x2: int
    y2: int
    quad: tuple[tuple[int, int], tuple[int, int], tuple[int, int], tuple[int, int]] | None


def fnv1a64(data: bytes) -> int:
    h = FNV_OFFSET
    for b in data:
        h = ((h ^ b) * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
    return h


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# ── Minimal Pure-Python Canonical FlatBuffers Builder ────────────────────────


class FbBuilder:
    """Minimal little-endian FlatBuffers builder (tables, vectors, strings, structs)."""

    def __init__(self) -> None:
        self._buf = bytearray()
        self._cur_vtable: list[int] | None = None
        self._obj_start: int = 0

    def offset(self) -> int:
        return len(self._buf)

    def _pad(self, n: int) -> None:
        if n > 0:
            self._buf.extend(b"\x00" * n)

    def _prep(self, size: int, additional: int = 0) -> None:
        align_size = (~(len(self._buf) + additional) + 1) & (size - 1)
        self._pad(align_size)

    def _place_bytes(self, raw: bytes) -> None:
        # FlatBuffers grows backwards; we store reversed and flip at finish().
        self._buf.extend(reversed(raw))

    def place_u8(self, v: int) -> None:
        self._prep(1)
        self._place_bytes(struct.pack("<B", v))

    def place_u16(self, v: int) -> None:
        self._prep(2)
        self._place_bytes(struct.pack("<H", v))

    def place_i32(self, v: int) -> None:
        self._prep(4)
        self._place_bytes(struct.pack("<i", v))

    def place_u32(self, v: int) -> None:
        self._prep(4)
        self._place_bytes(struct.pack("<I", v))

    def place_f32(self, v: float) -> None:
        self._prep(4)
        self._place_bytes(struct.pack("<f", v))

    def place_uoffset(self, target_off: int) -> None:
        self._prep(4)
        rel = len(self._buf) - target_off + 4
        self._place_bytes(struct.pack("<I", rel))

    def create_string(self, s: str) -> int:
        raw = s.encode("utf-8")
        self._prep(4, len(raw) + 1)
        self._buf.append(0)
        self._place_bytes(raw)
        self._place_bytes(struct.pack("<I", len(raw)))
        return self.offset()

    def create_byte_vector(self, data: bytes) -> int:
        self._prep(4, len(data))
        self._place_bytes(data)
        self._place_bytes(struct.pack("<I", len(data)))
        return self.offset()

    def create_u16_vector(self, values: list[int]) -> int:
        n = len(values)
        self._prep(4, n * 2)
        for v in reversed(values):
            self._place_bytes(struct.pack("<H", v))
        self._place_bytes(struct.pack("<I", n))
        return self.offset()

    def create_offset_vector(self, offsets: list[int]) -> int:
        n = len(offsets)
        self._prep(4, n * 4)
        for off in reversed(offsets):
            self.place_uoffset(off)
        self._place_bytes(struct.pack("<I", n))
        return self.offset()

    def create_map_coord_vector(self, coords: list[tuple[int, int]]) -> int:
        n = len(coords)
        self._prep(4, n * 8)
        for x, y in reversed(coords):
            self._place_bytes(struct.pack("<ii", x, y))
        self._place_bytes(struct.pack("<I", n))
        return self.offset()

    def start_table(self, num_fields: int) -> None:
        self._cur_vtable = [0] * num_fields
        self._obj_start = self.offset()

    def add_u8(self, slot: int, v: int, default: int = 0) -> None:
        if v != default:
            self.place_u8(v)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def add_u16(self, slot: int, v: int, default: int = 0) -> None:
        if v != default:
            self.place_u16(v)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def add_i32(self, slot: int, v: int, default: int = 0) -> None:
        if v != default:
            self.place_i32(v)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def add_u32(self, slot: int, v: int, default: int = 0) -> None:
        if v != default:
            self.place_u32(v)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def add_f32(self, slot: int, v: float, default: float = 0.0) -> None:
        if v != default:
            self.place_f32(v)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def add_uoffset(self, slot: int, off: int | None) -> None:
        if off is not None:
            self.place_uoffset(off)
            assert self._cur_vtable is not None
            self._cur_vtable[slot] = self.offset()

    def end_table(self) -> int:
        assert self._cur_vtable is not None
        self.place_i32(0)  # placeholder for soffset to vtable
        table_off = self.offset()
        vtable_fields = self._cur_vtable
        while vtable_fields and vtable_fields[-1] == 0:
            vtable_fields.pop()
        for foff in reversed(vtable_fields):
            self.place_u16(table_off - foff if foff != 0 else 0)
        obj_size = table_off - self._obj_start
        vtable_size = (len(vtable_fields) + 2) * 2
        self.place_u16(obj_size)
        self.place_u16(vtable_size)
        vtable_off = self.offset()
        soff = vtable_off - table_off
        patched = struct.pack("<i", soff)
        self._buf[table_off - 4 : table_off] = reversed(patched)
        self._cur_vtable = None
        return table_off

    def finish_size_prefixed(self, root_off: int) -> bytes:
        self._prep(4, 8)
        self.place_uoffset(root_off)
        body_len = len(self._buf)
        self._place_bytes(struct.pack("<I", body_len))
        return bytes(reversed(self._buf))


# ── Procedural Terrain & Obstacle Grid Generation ────────────────────────────


def value_noise(x: float, y: float, seed: int) -> float:
    """Deterministic smooth 2D hash noise in [0, 1]."""
    xi = math.floor(x)
    yi = math.floor(y)
    xf = x - xi
    yf = y - yi
    u = xf * xf * (3.0 - 2.0 * xf)
    v = yf * yf * (3.0 - 2.0 * yf)

    def h(ix: int, iy: int) -> float:
        n = (ix * 374761393 + iy * 668265263 + seed * 1442695041) & 0xFFFFFFFF
        n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
        return ((n ^ (n >> 16)) & 0xFFFF) / 65535.0

    a = h(xi, yi)
    b = h(xi + 1, yi)
    c = h(xi, yi + 1)
    d = h(xi + 1, yi + 1)
    return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v


def border_thickness_at(c: int, r: int, seed: int) -> int:
    coast_noise = value_noise(c * 0.12, r * 0.12, seed + 17)
    return 5 + int(coast_noise * 4)


def is_border_cell(bp: dict, c: int, r: int) -> bool:
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    edge_dist = min(c, cols - 1 - c, r, rows - 1 - r)
    return edge_dist < border_thickness_at(c, r, bp["seed"])


def is_plaza_cell(bp: dict, c: int, r: int) -> bool:
    cx = bp["plaza"]["center_col"]
    cy = bp["plaza"]["center_row"]
    dx_p = (c - cx) / bp["plaza"]["radius_cols"]
    dy_p = (r - cy) / bp["plaza"]["radius_rows"]
    return dx_p * dx_p + dy_p * dy_p <= 1.15


def is_road_cell(bp: dict, c: int, r: int) -> bool:
    cx = bp["plaza"]["center_col"]
    cy = bp["plaza"]["center_row"]
    on_ew_road = abs(r - cy) <= 6
    on_ns_road = abs(c - cx) <= 5
    ring_d = math.hypot((c - cx) / 56.0, (r - cy) / 84.0)
    on_ring_road = abs(ring_d - 1.0) <= 0.10
    return on_ew_road or on_ns_road or on_ring_road


def generate_obstacle_grid(bp: dict) -> list[int]:
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    seed = bp["seed"]

    grid = [PASSABLE] * (cols * rows)

    for r in range(rows):
        for c in range(cols):
            if is_border_cell(bp, c, r):
                grid[r * cols + c] = MAP_OBST
                continue

            if is_plaza_cell(bp, c, r):
                grid[r * cols + c] = PASSABLE
                continue

            if is_road_cell(bp, c, r):
                grid[r * cols + c] = PASSABLE
                continue

            # Scenic rock pillars / spirit ponds / ancient grove trunks inside quadrants.
            n1 = value_noise(c * 0.16, r * 0.16, seed + 101)
            n2 = value_noise(c * 0.34, r * 0.34, seed + 307)
            val = n1 * 0.72 + n2 * 0.28
            if val > 0.79:
                grid[r * cols + c] = MAP_OBST
            elif val > 0.74:
                grid[r * cols + c] = LOW_OBST

    # Guarantee entrance and 9x9 neighborhood around (6400, 4800) are passable.
    ex = bp["entrance"][0] // bp["obs_cell_width"]
    ey = bp["entrance"][1] // bp["obs_cell_height"]
    for dr in range(-4, 5):
        for dc in range(-4, 5):
            grid[(ey + dr) * cols + (ex + dc)] = PASSABLE

    return grid


def verify_spawn_reachability(bp: dict, grid: list[int], spawns: list[dict]) -> None:
    """Verify 100% BFS passability from entrance to every spawn cell."""
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    cw = bp["obs_cell_width"]
    ch = bp["obs_cell_height"]
    start = (bp["entrance"][0] // cw, bp["entrance"][1] // ch)
    visited = bytearray(cols * rows)
    visited[start[1] * cols + start[0]] = 1
    q: deque[tuple[int, int]] = deque([start])
    while q:
        c, r = q.popleft()
        for dc, dr in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            nc, nr = c + dc, r + dr
            if 0 <= nc < cols and 0 <= nr < rows:
                idx = nr * cols + nc
                if not visited[idx] and grid[idx] == PASSABLE:
                    visited[idx] = 1
                    q.append((nc, nr))
    unreachable = [
        sp["spawn_id"]
        for sp in spawns
        if not visited[(sp["y"] // ch) * cols + (sp["x"] // cw)]
    ]
    if unreachable:
        raise RuntimeError(
            f"{len(unreachable)} spawns unreachable from entrance: {unreachable[:5]}"
        )


def pack_obstacle_classes(grid: list[int]) -> bytes:
    """2-bit packed obstacle classes: 0=passable, 1=LOW_OBST, 2=MAP_OBST."""
    out = bytearray((len(grid) + 3) // 4)
    for i, val in enumerate(grid):
        cls = 0 if val == PASSABLE else (1 if val == LOW_OBST else 2)
        out[i >> 2] |= cls << ((i & 3) * 2)
    return bytes(out)


def pack_blocked_bits(grid: list[int]) -> bytes:
    """1-bit packed blocked flags for WebMapNavDigest: 1 if val != PASSABLE."""
    out = bytearray((len(grid) + 7) // 8)
    for i, val in enumerate(grid):
        if val != PASSABLE:
            out[i >> 3] |= 1 << (i & 7)
    return bytes(out)


def build_nav_digest_fbs(bp: dict, grid: list[int]) -> bytes:
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    blocked_bits = pack_blocked_bits(grid)
    obs_classes = pack_obstacle_classes(grid)

    b = FbBuilder()
    map_off = b.create_string(bp["name"])
    bits_off = b.create_byte_vector(blocked_bits)
    npcs_off = b.create_offset_vector([])
    obs_off = b.create_byte_vector(obs_classes)

    # WebMapNavDigest fields (schema/protocol/map_resource.fbs:126-143)
    b.start_table(11)
    b.add_u16(0, WEB_MAP_NAV_DIGEST_VERSION, 0)
    b.add_uoffset(1, map_off)
    b.add_f32(2, float(bp["obs_cell_width"]), 0.0)
    b.add_f32(3, float(bp["obs_cell_height"]), 0.0)
    b.add_u32(4, cols, 0)
    b.add_u32(5, rows, 0)
    b.add_uoffset(6, bits_off)
    b.add_uoffset(7, npcs_off)
    b.add_u32(8, cols, 0)
    b.add_u32(9, rows, 0)
    b.add_uoffset(10, obs_off)
    root = b.end_table()
    return b.finish_size_prefixed(root)


def generate_spawns(bp: dict, grid: list[int]) -> list[dict]:
    rng = random.Random(bp["seed"] + 999)
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    cw = bp["obs_cell_width"]
    ch = bp["obs_cell_height"]
    ex, ey = bp["entrance"]

    def is_clear_cell(c: int, r: int) -> bool:
        if c < 4 or c >= cols - 4 or r < 4 or r >= rows - 4:
            return False
        for dr, dc in ((0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)):
            if grid[(r + dr) * cols + (c + dc)] != PASSABLE:
                return False
        return True

    used_points: list[tuple[int, int]] = [(ex, ey)]
    spawns: list[dict] = []
    slot_by_name: dict[str, int] = {}
    row_idx = 0

    def place_group(entries: list[dict], x_range: list[int], y_range: list[int]) -> None:
        nonlocal row_idx
        c_min = max(4, x_range[0] // cw)
        c_max = min(cols - 5, x_range[1] // cw)
        r_min = max(4, y_range[0] // ch)
        r_max = min(rows - 5, y_range[1] // ch)
        for spec in entries:
            row_idx += 1
            name = spec["name"]
            tpl = spec["template_id"]
            count = spec["count"]
            for _ in range(count):
                placed = None
                for min_dist in (220, 150, 96, 48):
                    for _attempt in range(120):
                        c = rng.randint(c_min, c_max)
                        r = rng.randint(r_min, r_max)
                        if not is_clear_cell(c, r):
                            continue
                        wx = c * cw + cw // 2
                        wy = r * ch + ch // 2
                        if abs(wx - ex) + abs(wy - ey) < 700:
                            continue
                        if all(abs(wx - ux) + abs(wy - uy) >= min_dist for ux, uy in used_points):
                            placed = (wx, wy, c, r)
                            break
                    if placed is not None:
                        break
                if placed is None:
                    raise RuntimeError(f"failed to find passable spawn cell for {name}")
                wx, wy, c, r = placed
                used_points.append((wx, wy))
                slot = slot_by_name.get(name, 0) + 1
                slot_by_name[name] = slot
                spawns.append(
                    {
                        "template_id": tpl,
                        "spawn_id": f"npc-spawn/population/{bp['name']}/{name}/{slot:04d}",
                        "name": name,
                        "x": wx,
                        "y": wy,
                        "direction": rng.randint(0, 7),
                        "anchor_x": c,
                        "anchor_y": r,
                        "has_anchor": True,
                        "source_file": "v3/custom/spirit_material_realm.json",
                        "source_row": row_idx,
                        "source_slot": slot,
                    }
                )

    for q in bp["quadrants"]:
        place_group(q["inner_spawns"], q["x_range"], q["y_range"])
        place_group(q["outer_spawns"], q["outer_x_range"], q["outer_y_range"])

    return spawns


# ── Seamless Biome Tiles, Sprites, Objects & Compiled Map Frame ──────────────


def resolve_art_dir(explicit: Path | None) -> Path | None:
    """Resolve optional custom AI art directory without hardcoding any user path."""
    candidates: list[Path] = []
    if explicit is not None:
        candidates.append(explicit)
    else:
        env = os.environ.get("XLQY_SPIRIT_ART_DIR")
        if env:
            candidates.append(Path(env))
        candidates.append(
            Path.home() / "projects" / "scratch" / "xlqy-custom-art" / "spirit_material_realm"
        )
    for cand in candidates:
        if (cand / "processed_tiles").is_dir() and (cand / "processed_sprites").is_dir():
            return cand
    return None


def biome_for_tile(bp: dict, tx: int, ty: int) -> str:
    """Determine biome name for tile cell (tx, ty) on the 100x150 tile grid."""
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    oc = min(cols - 1, tx * 2 + 1)
    orow = min(rows - 1, ty * 2 + 1)

    if is_border_cell(bp, oc, orow):
        return "border"
    if is_plaza_cell(bp, oc, orow):
        return "plaza"
    if is_road_cell(bp, oc, orow):
        return "avenue"

    cx = bp["plaza"]["center_col"]
    cy = bp["plaza"]["center_row"]
    if oc < cx and orow < cy:
        return "nw_mine"
    if oc >= cx and orow < cy:
        return "ne_herbs"
    if oc < cx and orow >= cy:
        return "sw_wood"
    return "se_beasts"


def tile_index_for(bp: dict, tx: int, ty: int) -> int:
    """Return 1-based tile index (1..224) selecting seamless sub-tile (tx%4, ty%8)."""
    biome = biome_for_tile(bp, tx, ty)
    b_idx = BIOME_ORDER.index(biome)
    sub = (ty % 8) * 4 + (tx % 4)
    return b_idx * TILES_PER_BIOME + sub + 1


def _build_procedural_tile_plate(biome: str, seed: int) -> Image.Image:
    """Clean procedural 512x512 fallback tile plate when external art is absent."""
    base_c, dark_c, accent_c = BIOME_FALLBACK_PALETTES[biome]
    plate = Image.new("RGB", (512, 512), base_c)
    px = plate.load()
    b_seed = seed + BIOME_ORDER.index(biome) * 1009
    # Periodic trig+noise blend so even fallback tiles have smooth boundaries
    for y in range(512):
        ay = y * (2.0 * math.pi / 512.0)
        for x in range(512):
            ax = x * (2.0 * math.pi / 512.0)
            v = (
                0.50
                + 0.22 * math.sin(ax * 4.0 + math.cos(ay * 4.0 + b_seed))
                + 0.16 * math.cos(ay * 6.0 - ax * 2.0 + b_seed * 0.3)
                + 0.12 * math.sin((ax + ay) * 8.0)
            )
            c = dark_c if v < 0.38 else (accent_c if v > 0.68 else base_c)
            px[x, y] = c
    if biome in ("plaza", "avenue"):
        draw = ImageDraw.Draw(plate)
        for row in range(8):
            for col in range(4):
                x0, y0 = col * 128, row * 64
                draw.line(
                    [(x0, y0 + 32), (x0 + 64, y0), (x0 + 127, y0 + 32), (x0 + 64, y0 + 63), (x0, y0 + 32)],
                    fill=dark_c,
                )
    return plate


def _build_procedural_sprite(name: str) -> Image.Image:
    """Clean translucent procedural fallback sprite when external art is absent."""
    w, h, kind, _foot, _rx, rgb = SPRITE_CATALOG[name]
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(im)
    dark = (max(0, rgb[0] - 42), max(0, rgb[1] - 42), max(0, rgb[2] - 42), 235)
    light = (min(255, rgb[0] + 28), min(255, rgb[1] + 28), min(255, rgb[2] + 28), 245)
    if kind == "ground":
        draw.ellipse([8, 8, w - 9, h - 9], fill=(rgb[0], rgb[1], rgb[2], 190), outline=dark, width=3)
        draw.ellipse([w // 5, h // 5, w - w // 5, h - h // 5], fill=(light[0], light[1], light[2], 150))
    else:
        draw.ellipse([w // 6, h - h // 5, w - w // 6, h - 4], fill=(16, 20, 18, 70))
        draw.polygon(
            [(w // 2, 8), (w - 14, h - h // 4), (w // 2, h - 12), (14, h - h // 4)],
            fill=(rgb[0], rgb[1], rgb[2], 235),
            outline=dark,
        )
        draw.ellipse([w // 4, h // 6, w - w // 4, h // 2 + h // 8], fill=light)
    return im


def make_placed_object(
    sprite_name: str,
    ax: int,
    ay: int,
    sprite_sizes: dict[str, tuple[int, int]],
    scale: float = 1.0,
) -> PlacedObject:
    sw, sh = sprite_sizes[sprite_name]
    _, _, kind, foot_frac, quad_rx, _ = SPRITE_CATALOG[sprite_name]
    w = max(16, int(round(sw * scale)))
    h = max(16, int(round(sh * scale)))
    if kind == "ground":
        x1 = ax - w // 2
        y1 = ay - h // 2
        return PlacedObject(sprite_name, ax, ay, x1, y1, x1 + w, y1 + h, None)
    x1 = ax - w // 2
    y1 = ay - int(round(h * foot_frac))
    rx = max(14, int(round(quad_rx * scale)))
    ry = max(7, rx // 2)
    # Exact XLQY KmQuad vertex order: TOP, LEFT, BOTTOM, RIGHT (2:1 isometric diamond)
    quad = (
        (ax, ay - ry),
        (ax - rx, ay),
        (ax, ay + ry),
        (ax + rx, ay),
    )
    return PlacedObject(sprite_name, ax, ay, x1, y1, x1 + w, y1 + h, quad)


def source_quad_compare(
    existing: tuple[tuple[int, int], ...],
    incoming: tuple[tuple[int, int], ...],
) -> int:
    """Exact port of `KmQuad::Compare` (`client/.../world_overlays/painter.rs`)."""
    x01 = incoming[0][1] + (incoming[0][0] >> 1)
    x02 = existing[0][1] + (existing[0][0] >> 1)
    y11 = incoming[1][1] - (incoming[1][0] >> 1)
    x22 = existing[2][1] + (existing[2][0] >> 1)
    y31 = incoming[3][1] - (incoming[3][0] >> 1)
    y32 = existing[3][1] - (existing[3][0] >> 1)

    if y11 < y32 and x01 < x22:
        return 2
    if y31 > y32 and x01 > x02:
        return 0

    y12 = existing[1][1] - (existing[1][0] >> 1)
    x21 = incoming[2][1] + (incoming[2][0] >> 1)
    if x21 < x02 and y31 < y12:
        return 2
    if x01 > x02 and y31 > y32:
        return 0
    return 1


def sort_scene_objects_painter_order(objects: list[PlacedObject]) -> list[PlacedObject]:
    """Depth-sort scene objects back-to-front using exact `KmQuad::Compare`."""
    # Pre-sort by base y so insertion runs fast and ties stay deterministic.
    pre = sorted(objects, key=lambda o: (o.y, o.x))
    ordered: list[PlacedObject] = []
    for inc in pre:
        assert inc.quad is not None
        pos = len(ordered)
        # Only need to scan nearby objects in Y band for exact topological order
        lo = max(0, len(ordered) - 64)
        for i in range(lo, len(ordered)):
            ex_q = ordered[i].quad
            assert ex_q is not None
            if source_quad_compare(ex_q, inc.quad) == 2:
                pos = i
                break
        ordered.insert(pos, inc)
    return ordered


def _find_obstacle_cluster_centers(
    bp: dict,
    grid: list[int],
    target_val: int,
) -> list[tuple[int, int, int]]:
    """Find connected components of interior `MAP_OBST` or `LOW_OBST` islands.
    Returns list of (world_x, world_y, cell_count)."""
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    cw = bp["obs_cell_width"]
    ch = bp["obs_cell_height"]
    visited = bytearray(cols * rows)
    clusters: list[tuple[int, int, int]] = []
    for r in range(rows):
        for c in range(cols):
            idx = r * cols + c
            if visited[idx] or grid[idx] != target_val or is_border_cell(bp, c, r):
                continue
            visited[idx] = 1
            q: deque[tuple[int, int]] = deque([(c, r)])
            sx = sy = cnt = 0
            while q:
                cc, rr = q.popleft()
                sx += cc * cw + cw // 2
                sy += rr * ch + ch // 2
                cnt += 1
                for dc, dr in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    nc, nr = cc + dc, rr + dr
                    if 0 <= nc < cols and 0 <= nr < rows:
                        nidx = nr * cols + nc
                        if not visited[nidx] and grid[nidx] == target_val and not is_border_cell(bp, nc, nr):
                            visited[nidx] = 1
                            q.append((nc, nr))
            clusters.append((sx // cnt, sy // cnt, cnt))
    return clusters


def generate_scene_layout(
    bp: dict,
    grid: list[int],
    spawns: list[dict],
    sprite_sizes: dict[str, tuple[int, int]],
) -> tuple[list[PlacedObject], list[PlacedObject]]:
    """Generate tasteful, non-overlapping `ground_objects` and `scene_objects`."""
    rng = random.Random(bp["seed"] + 202701)
    ww = bp["world_width"]
    wh = bp["world_height"]
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    cw = bp["obs_cell_width"]
    ch = bp["obs_cell_height"]
    ex, ey = bp["entrance"]

    spawn_pts = [(sp["x"], sp["y"]) for sp in spawns]
    ground_objs: list[PlacedObject] = []
    scene_objs: list[PlacedObject] = []
    placed_scene_anchors: list[tuple[int, int, int]] = []  # (x, y, min_clearance)

    def near_any_spawn(ax: int, ay: int, min_dist: int = 115) -> bool:
        md2 = min_dist * min_dist
        for sx, sy in spawn_pts:
            dx = ax - sx
            dy = ay - sy
            if dx * dx + dy * dy < md2:
                return True
        return False

    def clear_of_scene_objs(ax: int, ay: int, radius: int) -> bool:
        for ox, oy, orad in placed_scene_anchors:
            req = radius + orad
            dx = ax - ox
            dy = ay - oy
            if dx * dx + dy * dy < req * req:
                return False
        return True

    def try_add_scene(
        name: str,
        ax: int,
        ay: int,
        scale: float = 1.0,
        clearance: int = 90,
        allow_road: bool = False,
        spawn_margin: int = 115,
    ) -> bool:
        if ax < 180 or ax > ww - 180 or ay < 180 or ay > wh - 180:
            return False
        oc = min(cols - 1, max(0, ax // cw))
        orow = min(rows - 1, max(0, ay // ch))
        if not allow_road and (is_plaza_cell(bp, oc, orow) or is_road_cell(bp, oc, orow)):
            return False
        if math.hypot(ax - ex, ay - ey) < 420:
            return False
        if spawn_margin > 0 and near_any_spawn(ax, ay, spawn_margin):
            return False
        if not clear_of_scene_objs(ax, ay, clearance):
            return False
        scene_objs.append(make_placed_object(name, ax, ay, sprite_sizes, scale))
        placed_scene_anchors.append((ax, ay, clearance))
        return True

    # ── 1. Central Sanctuary Plaza (6400, 4800) ──────────────────────────────
    # Grand Eight-Trigram celestial portal medallion at exact map center
    ground_objs.append(make_placed_object("plaza_formation", ex, ey, sprite_sizes, scale=1.18))

    # Grand Jade Archways framing North & South plaza exits (and outer ring gates)
    for ax, ay, sc in [
        (ex, ey - 760, 1.12),
        (ex, ey + 780, 1.12),
        (ex, ey - 2680, 1.02),
        (ex, ey + 2690, 1.02),
    ]:
        scene_objs.append(make_placed_object("jade_archway", ax, ay, sprite_sizes, sc))
        placed_scene_anchors.append((ax, ay, 110))

    # Twin Jade Pillars flanking West & East plaza gates + inner & outer plaza octagon
    plaza_pillars = [
        (ex - 480, ey - 235),
        (ex + 480, ey - 235),
        (ex - 480, ey + 265),
        (ex + 480, ey + 265),
        (ex - 1140, ey - 210),
        (ex - 1140, ey + 210),
        (ex + 1140, ey - 210),
        (ex + 1140, ey + 210),
    ]
    for deg in (32, 62, 118, 148, 212, 242, 298, 328):
        rad = math.radians(deg)
        px = int(round(ex + math.cos(rad) * 1030))
        py = int(round(ey + math.sin(rad) * 690))
        plaza_pillars.append((px, py))
    for px, py in plaza_pillars:
        scene_objs.append(make_placed_object("jade_pillar", px, py, sprite_sizes, 1.0))
        placed_scene_anchors.append((px, py, 75))

    # Stone lanterns along inner plaza ring and lining all 4 cardinal avenues
    for lx, ly in [
        (ex - 360, ey - 160),
        (ex + 360, ey - 160),
        (ex - 360, ey + 200),
        (ex + 360, ey + 200),
    ]:
        scene_objs.append(make_placed_object("stone_lantern", lx, ly, sprite_sizes, 0.94))
        placed_scene_anchors.append((lx, ly, 55))
    for deg in (47, 133, 227, 313):
        rad = math.radians(deg)
        lx = int(round(ex + math.cos(rad) * 760))
        ly = int(round(ey + math.sin(rad) * 510))
        scene_objs.append(make_placed_object("stone_lantern", lx, ly, sprite_sizes, 0.94))
        placed_scene_anchors.append((lx, ly, 55))

    # Cardinal avenue lanterns on shoulders (keeping road centers wide open!)
    for dist in (1580, 2320, 3180, 4120, 4980):
        for side in (-235, 235):
            # West & East avenues
            for sgn in (-1, 1):
                lx = ex + sgn * dist
                ly = ey + side
                if 700 < lx < ww - 700 and not near_any_spawn(lx, ly, 90):
                    if clear_of_scene_objs(lx, ly, 60):
                        scene_objs.append(make_placed_object("stone_lantern", lx, ly, sprite_sizes, 0.92))
                        placed_scene_anchors.append((lx, ly, 55))
    for dist in (1220, 1940, 3220, 3920):
        for side in (-350, 350):
            # North & South avenues
            for sgn in (-1, 1):
                lx = ex + side
                ly = ey + sgn * dist
                if 560 < ly < wh - 560 and not near_any_spawn(lx, ly, 90):
                    if clear_of_scene_objs(lx, ly, 60):
                        scene_objs.append(make_placed_object("stone_lantern", lx, ly, sprite_sizes, 0.92))
                        placed_scene_anchors.append((lx, ly, 55))

    # ── 2. Perimeter Cliff & Pine Framing ────────────────────────────────────
    # Top & bottom inner cliff rims
    for wx in range(620, ww - 560, 420):
        oc = min(cols - 1, wx // cw)
        # Top rim
        bt_top = border_thickness_at(oc, 0, bp["seed"])
        ry_top = bt_top * ch + rng.randint(-10, 42)
        try_add_scene(
            "border_cliff_pine",
            wx + rng.randint(-55, 55),
            ry_top,
            scale=rng.uniform(0.95, 1.18),
            clearance=110,
            allow_road=False,
            spawn_margin=95,
        )
        # Bottom rim
        bt_bot = border_thickness_at(oc, rows - 1, bp["seed"])
        ry_bot = (rows - bt_bot) * ch + rng.randint(-24, 34)
        try_add_scene(
            "border_cliff_pine",
            wx + rng.randint(-55, 55),
            ry_bot,
            scale=rng.uniform(0.95, 1.18),
            clearance=110,
            allow_road=False,
            spawn_margin=95,
        )
    # Left & right inner cliff rims
    for wy in range(520, wh - 480, 380):
        orow = min(rows - 1, wy // ch)
        bt_l = border_thickness_at(0, orow, bp["seed"])
        rx_l = bt_l * cw + rng.randint(-18, 44)
        try_add_scene(
            "border_cliff_pine",
            rx_l,
            wy + rng.randint(-45, 45),
            scale=rng.uniform(0.95, 1.18),
            clearance=110,
            allow_road=False,
            spawn_margin=95,
        )
        bt_r = border_thickness_at(cols - 1, orow, bp["seed"])
        rx_r = (cols - bt_r) * cw + rng.randint(-44, 18)
        try_add_scene(
            "border_cliff_pine",
            rx_r,
            wy + rng.randint(-45, 45),
            scale=rng.uniform(0.95, 1.18),
            clearance=110,
            allow_road=False,
            spawn_margin=95,
        )

    # ── 3. Decorate Scenic Interior Obstacle Islands (MAP_OBST & LOW_OBST) ───
    def quadrant_of(wx: int, wy: int) -> str:
        if wx < ex and wy < ey:
            return "nw_mine"
        if wx >= ex and wy < ey:
            return "ne_herbs"
        if wx < ex and wy >= ey:
            return "sw_wood"
        return "se_beasts"

    sw_pools_placed: list[tuple[int, int]] = []
    map_clusters = _find_obstacle_cluster_centers(bp, grid, MAP_OBST)
    low_clusters = _find_obstacle_cluster_centers(bp, grid, LOW_OBST)
    rng.shuffle(map_clusters)
    rng.shuffle(low_clusters)

    for wx, wy, cnt in map_clusters:
        q = quadrant_of(wx, wy)
        sc = rng.uniform(0.95, 1.18) if cnt >= 6 else rng.uniform(0.84, 1.04)
        if q == "nw_mine":
            prop = "crystal_spire_cyan" if rng.random() < 0.56 else "ore_monolith_gold"
            if try_add_scene(prop, wx, wy, scale=sc, clearance=95):
                if rng.random() < 0.65:
                    ground_objs.append(
                        make_placed_object(
                            "mineral_crack_decal",
                            wx + rng.randint(-70, 70),
                            wy + rng.randint(25, 80),
                            sprite_sizes,
                            rng.uniform(0.85, 1.12),
                        )
                    )
        elif q == "ne_herbs":
            prop = "spirit_peach_tree" if rng.random() < 0.58 else "giant_lingzhi_rock"
            if try_add_scene(prop, wx, wy, scale=sc, clearance=105):
                if rng.random() < 0.65:
                    ground_objs.append(
                        make_placed_object(
                            "flower_meadow_patch",
                            wx + rng.randint(-80, 80),
                            wy + rng.randint(20, 75),
                            sprite_sizes,
                            rng.uniform(0.88, 1.15),
                        )
                    )
        elif q == "sw_wood":
            # Pair glowing lotus spring pools with mossy waterfall rocks on larger clear islands!
            if (
                len(sw_pools_placed) < 14
                and rng.random() < 0.34
                and all(math.hypot(wx - px, wy - py) > 640 for px, py in sw_pools_placed)
                and not near_any_spawn(wx, wy, 130)
            ):
                pool_sc = rng.uniform(0.92, 1.14)
                ground_objs.append(make_placed_object("jade_spring_pool", wx, wy, sprite_sizes, pool_sc))
                sw_pools_placed.append((wx, wy))
                # Waterfall cascading into the northern bank of the lotus pond!
                try_add_scene(
                    "mossy_waterfall_rock",
                    wx + rng.randint(-28, 28),
                    wy - int(72 * pool_sc),
                    scale=rng.uniform(0.92, 1.08),
                    clearance=90,
                    spawn_margin=85,
                )
            else:
                prop = "jianmu_ancient_tree" if rng.random() < 0.68 else "mossy_waterfall_rock"
                try_add_scene(prop, wx, wy, scale=sc, clearance=108)
        else:  # se_beasts
            prop = "golden_ginkgo_tree" if rng.random() < 0.64 else "ancient_totem_stele"
            if try_add_scene(prop, wx, wy, scale=sc, clearance=102):
                if rng.random() < 0.68:
                    ground_objs.append(
                        make_placed_object(
                            "autumn_leaf_patch",
                            wx + rng.randint(-80, 80),
                            wy + rng.randint(22, 72),
                            sprite_sizes,
                            rng.uniform(0.88, 1.15),
                        )
                    )

    # Secondary accents on LOW_OBST shoulders
    for wx, wy, _cnt in low_clusters:
        if rng.random() > 0.45:
            continue
        q = quadrant_of(wx, wy)
        sc = rng.uniform(0.82, 1.02)
        if q == "nw_mine":
            try_add_scene(
                "ore_monolith_gold" if rng.random() < 0.52 else "crystal_spire_cyan",
                wx, wy, scale=sc, clearance=95,
            )
        elif q == "ne_herbs":
            try_add_scene(
                "giant_lingzhi_rock" if rng.random() < 0.55 else "spirit_peach_tree",
                wx, wy, scale=sc, clearance=100,
            )
        elif q == "sw_wood":
            if (
                len(sw_pools_placed) < 16
                and rng.random() < 0.28
                and all(math.hypot(wx - px, wy - py) > 600 for px, py in sw_pools_placed)
                and not near_any_spawn(wx, wy, 125)
            ):
                ground_objs.append(make_placed_object("jade_spring_pool", wx, wy, sprite_sizes, rng.uniform(0.88, 1.08)))
                sw_pools_placed.append((wx, wy))
                try_add_scene("mossy_waterfall_rock", wx, wy - 68, scale=0.92, clearance=88, spawn_margin=85)
            else:
                try_add_scene("jianmu_ancient_tree", wx, wy, scale=sc, clearance=108)
        else:
            try_add_scene(
                "ancient_totem_stele" if rng.random() < 0.42 else "golden_ginkgo_tree",
                wx, wy, scale=sc, clearance=100,
            )

    # ── 4. Natural Quadrant Groves & Feathered Ground Decals ─────────────────
    quadrant_boxes = [
        ("nw_mine", (760, 5650), (540, 4220), ["crystal_spire_cyan", "ore_monolith_gold"], "mineral_crack_decal", 46, 36),
        ("ne_herbs", (7150, 12040), (540, 4220), ["spirit_peach_tree", "giant_lingzhi_rock"], "flower_meadow_patch", 50, 48),
        ("sw_wood", (760, 5650), (5380, 9060), ["jianmu_ancient_tree", "mossy_waterfall_rock"], "jade_spring_pool", 48, 8),
        ("se_beasts", (7150, 12040), (5380, 9060), ["golden_ginkgo_tree", "ancient_totem_stele"], "autumn_leaf_patch", 48, 44),
    ]

    for qid, (x0, x1), (y0, y1), props, decal_name, target_props, target_decals in quadrant_boxes:
        added_props = 0
        for _ in range(target_props * 14):
            if added_props >= target_props:
                break
            ax = rng.randint(x0, x1)
            ay = rng.randint(y0, y1)
            oc = ax // cw
            orow = ay // ch
            if is_border_cell(bp, oc, orow) or is_plaza_cell(bp, oc, orow) or is_road_cell(bp, oc, orow):
                continue
            prop = props[0] if rng.random() < 0.58 else props[1]
            sc = rng.uniform(0.84, 1.12)
            if try_add_scene(prop, ax, ay, scale=sc, clearance=135, spawn_margin=125):
                added_props += 1

        # Feathered ground decals (never block walking; add rich ground detail)
        decal_anchors: list[tuple[int, int]] = []
        added_decals = 0
        min_d_gap = 620 if decal_name == "jade_spring_pool" else 280
        for _ in range(target_decals * 12):
            if added_decals >= target_decals:
                break
            ax = rng.randint(x0, x1)
            ay = rng.randint(y0, y1)
            oc = ax // cw
            orow = ay // ch
            if is_border_cell(bp, oc, orow) or is_plaza_cell(bp, oc, orow) or is_road_cell(bp, oc, orow):
                continue
            if decal_name == "jade_spring_pool":
                if any(math.hypot(ax - px, ay - py) < min_d_gap for px, py in sw_pools_placed):
                    continue
                if near_any_spawn(ax, ay, 130):
                    continue
                sw_pools_placed.append((ax, ay))
                sc = rng.uniform(0.88, 1.08)
                ground_objs.append(make_placed_object(decal_name, ax, ay, sprite_sizes, sc))
                try_add_scene("mossy_waterfall_rock", ax, ay - 68, scale=0.92, clearance=88, spawn_margin=85)
                added_decals += 1
            else:
                if any(math.hypot(ax - px, ay - py) < min_d_gap for px, py in decal_anchors):
                    continue
                decal_anchors.append((ax, ay))
                sc = rng.uniform(0.82, 1.16)
                ground_objs.append(make_placed_object(decal_name, ax, ay, sprite_sizes, sc))
                added_decals += 1

    # Deterministic painter order for scene objects
    scene_objs = sort_scene_objects_painter_order(scene_objs)
    return ground_objs, scene_objs


def _encode_scene_objects(
    b: FbBuilder,
    objects: list[PlacedObject],
    sprite_index_map: dict[str, int],
) -> int:
    obj_offs: list[int] = []
    for obj in objects:
        s_idx = sprite_index_map[obj.sprite_name]
        quad_off = (
            b.create_map_coord_vector(list(obj.quad))
            if obj.quad is not None
            else None
        )
        # MapSceneObject fields (schema/protocol/map_resource.fbs:15-31)
        b.start_table(10)
        b.add_u32(0, s_idx, 0)
        b.add_i32(1, obj.x, 0)
        b.add_i32(2, obj.y, 0)
        b.add_i32(3, obj.x1, 0)
        b.add_i32(4, obj.y1, 0)
        b.add_i32(5, obj.x2, 0)
        b.add_i32(6, obj.y2, 0)
        b.add_uoffset(7, quad_off)
        # frame_count (slot 8) & frame_interval (slot 9) remain 0 (static)
        obj_offs.append(b.end_table())
    return b.create_offset_vector(obj_offs)


def render_composited_minimap(
    bp: dict,
    tiles_by_idx: dict[int, Image.Image],
    sprites_by_name: dict[str, Image.Image],
    ground_objs: list[PlacedObject],
    scene_objs: list[PlacedObject],
) -> Image.Image:
    """Render a true 2x-supersampled (1600x1200 -> 800x600) hand-painted minimap
    compositing real seamless tiles, ground_objects, and depth-sorted scene_objects."""
    ww = bp["world_width"]
    wh = bp["world_height"]
    tcols = bp["tile_columns"]
    trows = bp["tile_rows"]
    # Supersample at 1:8 (1600x1200) -> downsample to 1:16 (800x600)
    ss = 8
    ss_w = ww // ss  # 1600
    ss_h = wh // ss  # 1200
    tw_s = bp["tile_width"] // ss  # 16
    th_s = bp["tile_height"] // ss  # 8

    # Downsample each of the 224 tiles once to 16x8
    mini_tiles: dict[int, Image.Image] = {
        idx: img.resize((tw_s, th_s), Image.Resampling.LANCZOS)
        for idx, img in tiles_by_idx.items()
    }
    canvas = Image.new("RGBA", (ss_w, ss_h), (24, 34, 42, 255))
    for ty in range(trows):
        py = ty * th_s
        for tx in range(tcols):
            tidx = tile_index_for(bp, tx, ty)
            canvas.paste(mini_tiles[tidx], (tx * tw_s, py))

    # Composite ground_objects & depth-sorted scene_objects at 1:8 scale
    resized_cache: dict[tuple[str, int, int], Image.Image] = {}

    def paste_obj(obj: PlacedObject) -> None:
        dw = max(2, int(round((obj.x2 - obj.x1) / ss)))
        dh = max(2, int(round((obj.y2 - obj.y1) / ss)))
        key = (obj.sprite_name, dw, dh)
        spr = resized_cache.get(key)
        if spr is None:
            spr = sprites_by_name[obj.sprite_name].resize((dw, dh), Image.Resampling.LANCZOS)
            resized_cache[key] = spr
        px = int(round(obj.x1 / ss))
        py = int(round(obj.y1 / ss))
        canvas.alpha_composite(spr, (px, py))

    for obj in ground_objs:
        paste_obj(obj)
    for obj in scene_objs:
        paste_obj(obj)

    final_w = ww // 16  # 800
    final_h = wh // 16  # 600
    return canvas.convert("RGB").resize((final_w, final_h), Image.Resampling.LANCZOS)


def render_in_engine_previews(
    bp: dict,
    tiles_by_idx: dict[int, Image.Image],
    sprites_by_name: dict[str, Image.Image],
    ground_objs: list[PlacedObject],
    scene_objs: list[PlacedObject],
    preview_dir: Path,
) -> None:
    """Render 5 high-res 1280x720 in-engine-accurate 1:1 screenshots (plaza + 4 quadrants)."""
    preview_dir.mkdir(parents=True, exist_ok=True)
    tw = bp["tile_width"]
    th = bp["tile_height"]
    tcols = bp["tile_columns"]
    trows = bp["tile_rows"]
    vp_w, vp_h = 1280, 720

    # Pick visually rich showcase camera centers for each area
    # For SW wood, center near the richest lotus spring pool + waterfall + Jianmu grove!
    sw_pool = next(
        ((o.x, o.y) for o in ground_objs if o.sprite_name == "jade_spring_pool" and 1400 < o.x < 4800 and 5900 < o.y < 8400),
        (3100, 7150),
    )
    cameras = {
        "preview_plaza": (6400, 4800),
        "preview_nw_mine": (2850, 2250),
        "preview_ne_herbs": (9850, 2250),
        "preview_sw_wood": (sw_pool[0] + 60, sw_pool[1] - 40),
        "preview_se_beasts": (9950, 7250),
    }

    for stem, (cam_x, cam_y) in cameras.items():
        left = cam_x - vp_w // 2
        top = cam_y - vp_h // 2
        right = left + vp_w
        bottom = top + vp_h

        img = Image.new("RGBA", (vp_w, vp_h), (24, 30, 32, 255))
        c0 = max(0, left // tw)
        c1 = min(tcols - 1, right // tw)
        r0 = max(0, top // th)
        r1 = min(trows - 1, bottom // th)
        for ty in range(r0, r1 + 1):
            for tx in range(c0, c1 + 1):
                tidx = tile_index_for(bp, tx, ty)
                img.paste(tiles_by_idx[tidx], (tx * tw - left, ty * th - top))

        def draw_obj(obj: PlacedObject) -> None:
            if obj.x2 < left or obj.x1 > right or obj.y2 < top or obj.y1 > bottom:
                return
            w = obj.x2 - obj.x1
            h = obj.y2 - obj.y1
            spr = sprites_by_name[obj.sprite_name]
            if spr.size != (w, h):
                spr = spr.resize((w, h), Image.Resampling.LANCZOS)
            dx = obj.x1 - left
            dy = obj.y1 - top
            # Clip cleanly against viewport edges for alpha_composite
            sx0 = max(0, -dx)
            sy0 = max(0, -dy)
            sx1 = min(w, vp_w - dx)
            sy1 = min(h, vp_h - dy)
            if sx1 > sx0 and sy1 > sy0:
                crop = spr if (sx0 == 0 and sy0 == 0 and sx1 == w and sy1 == h) else spr.crop((sx0, sy0, sx1, sy1))
                img.alpha_composite(crop, (dx + sx0, dy + sy0))

        for obj in ground_objs:
            draw_obj(obj)
        for obj in scene_objs:
            draw_obj(obj)

        out_path = preview_dir / f"{stem}.png"
        img.convert("RGB").save(out_path, "PNG", optimize=True)
        print(f"[preview] {stem} @ ({cam_x},{cam_y}) -> {out_path}")


def emit_assets(
    bp: dict,
    grid: list[int],
    spawns: list[dict],
    out_dir: Path,
    art_dir: Path | None = None,
    preview_dir: Path | None = None,
) -> None:
    tiles_dir = out_dir / "tiles" / bp["name"]
    img_dir = out_dir / "img" / bp["name"]
    maps_dir = out_dir / "maps"
    tiles_dir.mkdir(parents=True, exist_ok=True)
    img_dir.mkdir(parents=True, exist_ok=True)
    maps_dir.mkdir(parents=True, exist_ok=True)

    tw = bp["tile_width"]
    th = bp["tile_height"]
    use_custom = art_dir is not None
    mode_label = f"custom-art ({art_dir})" if use_custom else "procedural-fallback"

    # 1. Emit 7 x 32 = 224 seamless 128x64 tiles
    tile_names: list[str] = []
    tiles_by_idx: dict[int, Image.Image] = {}
    t_idx = 0
    for biome in BIOME_ORDER:
        fallback_plate: Image.Image | None = None
        for sub in range(TILES_PER_BIOME):
            t_idx += 1
            stem = f"{biome}_{sub:02d}"
            tile_names.append(stem)
            dst = tiles_dir / f"{stem}.png"
            src = (art_dir / "processed_tiles" / biome / f"{stem}.png") if art_dir is not None else None
            if src is not None and src.is_file():
                shutil.copy2(src, dst)
                tiles_by_idx[t_idx] = Image.open(dst).convert("RGB")
            else:
                if fallback_plate is None:
                    fallback_plate = _build_procedural_tile_plate(biome, bp["seed"])
                r, c = divmod(sub, 4)
                tile_im = fallback_plate.crop((c * tw, r * th, (c + 1) * tw, (r + 1) * th))
                tile_im.save(dst, "PNG", optimize=True)
                tiles_by_idx[t_idx] = tile_im

    # 2. Emit 17 RGBA sprites under assets/img/<map>/
    sprite_order = list(SPRITE_CATALOG.keys())
    sprite_names: list[str] = []
    sprite_index_map: dict[str, int] = {}
    sprites_by_name: dict[str, Image.Image] = {}
    sprite_sizes: dict[str, tuple[int, int]] = {}
    for s_idx, name in enumerate(sprite_order):
        sprite_index_map[name] = s_idx
        sprite_names.append(f"/png/source/image/{bp['name']}/{name}.png")
        dst = img_dir / f"{name}.png"
        src = (art_dir / "processed_sprites" / f"{name}.png") if art_dir is not None else None
        if src is not None and src.is_file():
            shutil.copy2(src, dst)
            im = Image.open(dst).convert("RGBA")
        else:
            im = _build_procedural_sprite(name)
            im.save(dst, "PNG", optimize=True)
        sprites_by_name[name] = im
        sprite_sizes[name] = im.size

    # 3. Generate ground_objects & depth-sorted scene_objects
    ground_objs, scene_objs = generate_scene_layout(bp, grid, spawns, sprite_sizes)

    # 4. Composite true 800x600 hand-painted minimap overview JPG
    mini = render_composited_minimap(bp, tiles_by_idx, sprites_by_name, ground_objs, scene_objs)
    mini.save(maps_dir / f"{bp['hash']}.jpg", "JPEG", quality=90)

    # 5. Optional 1280x720 in-engine preview screenshots
    if preview_dir is not None:
        render_in_engine_previews(bp, tiles_by_idx, sprites_by_name, ground_objs, scene_objs, preview_dir)

    # 6. Compiled S2cWrapper(S2cMapResource) FlatBuffers frame
    # Matches production XLQY maps: cell_width=128.0, cell_height=64.0, blocked=[],
    # obstacle_columns=200, obstacle_rows=300, obstacle_classes=2-bit packed .obs grid.
    tcols = bp["tile_columns"]
    trows = bp["tile_rows"]
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    tile_indices = [
        tile_index_for(bp, tx, ty)
        for ty in range(trows)
        for tx in range(tcols)
    ]
    obs_classes = pack_obstacle_classes(grid)

    b = FbBuilder()
    map_off = b.create_string(bp["name"])
    img_off = b.create_string(f"assets/maps/{bp['hash']}.jpg")
    base_off = b.create_string(f"assets/tiles/{bp['name']}")
    tn_offs = [b.create_string(n) for n in tile_names]
    tile_names_off = b.create_offset_vector(tn_offs)
    tile_indices_off = b.create_u16_vector(tile_indices)
    sn_offs = [b.create_string(n) for n in sprite_names]
    sprite_names_off = b.create_offset_vector(sn_offs)
    ground_off = _encode_scene_objects(b, ground_objs, sprite_index_map)
    scene_off = _encode_scene_objects(b, scene_objs, sprite_index_map)
    blocked_off = b.create_map_coord_vector([])
    npcs_off = b.create_offset_vector([])
    obs_off = b.create_byte_vector(obs_classes)

    # S2cMapResource fields (schema/protocol/map_resource.fbs:48-76)
    b.start_table(19)
    b.add_uoffset(0, map_off)
    b.add_uoffset(1, img_off)
    b.add_uoffset(2, base_off)
    b.add_u32(3, bp["world_width"], 0)
    b.add_u32(4, bp["world_height"], 0)
    b.add_u32(5, tcols, 0)
    b.add_u32(6, trows, 0)
    b.add_f32(7, float(bp["world_width"]) / float(tcols), 0.0)
    b.add_f32(8, float(bp["world_height"]) / float(trows), 0.0)
    b.add_uoffset(9, tile_names_off)
    b.add_uoffset(10, tile_indices_off)
    b.add_uoffset(11, sprite_names_off)
    b.add_uoffset(12, ground_off)
    b.add_uoffset(13, scene_off)
    b.add_uoffset(14, blocked_off)
    b.add_uoffset(15, npcs_off)
    b.add_u32(16, cols, 0)
    b.add_u32(17, rows, 0)
    b.add_uoffset(18, obs_off)
    res_off = b.end_table()

    # S2cWrapper { msg_type: AnyS2c, msg: table }
    b.start_table(2)
    b.add_u8(0, ANY_S2C_MAP_RESOURCE, 0)
    b.add_uoffset(1, res_off)
    wrap_off = b.end_table()

    frame = b.finish_size_prefixed(wrap_off)
    (maps_dir / f"{bp['hash']}.fbs").write_bytes(frame)
    print(
        f"[emit-assets] mode={mode_label} tiles={len(tile_names)} sprites={len(sprite_names)} "
        f"ground_objs={len(ground_objs)} scene_objs={len(scene_objs)} "
        f"minimap={mini.size[0]}x{mini.size[1]} map_fbs={len(frame)}B -> {out_dir}"
    )


# ── Public Data Writers ──────────────────────────────────────────────────────


def update_public_data(bp: dict, grid: list[int], spawns: list[dict]) -> None:
    name = bp["name"]
    mhash = bp["hash"]
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]

    # 1. data/maps/obstacles/<hash>.obs
    obs_bytes = struct.pack(f"<{len(grid)}H", *grid)
    obs_path = REPO_ROOT / "data/maps/obstacles" / f"{mhash}.obs"
    obs_path.write_bytes(obs_bytes)
    obs_sha = sha256_hex(obs_bytes)
    passable_count = sum(1 for v in grid if v == PASSABLE)
    low_count = sum(1 for v in grid if v == LOW_OBST)
    blocked_count = sum(1 for v in grid if v == MAP_OBST)

    # 2. data/maps/catalogue.json
    cat_path = REPO_ROOT / "data/maps/catalogue.json"
    cat = json.loads(cat_path.read_text(encoding="utf-8"))
    cat["maps"] = [m for m in cat["maps"] if m["name"] != name]
    cat["maps"].append(
        {
            "name": name,
            "area": bp["area"],
            "type": bp["type"],
            "type_zh": bp["type_zh"],
            "width": bp["tile_columns"],
            "height": bp["tile_rows"],
            "hash": mhash,
        }
    )
    cat["total"] = len(cat["maps"])
    cat_path.write_text(json.dumps(cat, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # 3. data/maps/obstacles/catalogue.json
    obs_cat_path = REPO_ROOT / "data/maps/obstacles/catalogue.json"
    obs_cat = json.loads(obs_cat_path.read_text(encoding="utf-8"))
    obs_cat["maps"] = [m for m in obs_cat["maps"] if m["name"] != name]
    obs_cat["maps"].append(
        {
            "name": name,
            "id": mhash,
            "width_px": bp["world_width"],
            "height_px": bp["world_height"],
            "cell_width": bp["obs_cell_width"],
            "cell_height": bp["obs_cell_height"],
            "cols": cols,
            "rows": rows,
            "city_quad": bp["city_quad"],
            "byte_length": len(obs_bytes),
            "counts": {
                "passable": passable_count,
                "low_obstacle": low_count,
                "map_obstacle": blocked_count,
            },
            "file": f"obstacles/{mhash}.obs",
            "url": f"/data/maps/obstacles/{mhash}.obs",
            "source": f"v3/custom/{name}.obs",
            "sha256": obs_sha,
            "client_source": f"v3/custom/{name}.obs",
            "client_sha256": obs_sha,
            "client_server_match": True,
        }
    )
    obs_cat["map_count"] = len(obs_cat["maps"])
    obs_cat["totals"] = {
        "cells": sum(m["cols"] * m["rows"] for m in obs_cat["maps"]),
        "passable": sum(m["counts"]["passable"] for m in obs_cat["maps"]),
        "low_obstacle": sum(m["counts"]["low_obstacle"] for m in obs_cat["maps"]),
        "map_obstacle": sum(m["counts"]["map_obstacle"] for m in obs_cat["maps"]),
    }
    obs_cat_bytes = (json.dumps(obs_cat, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    obs_cat_path.write_bytes(obs_cat_bytes)

    # 4. data/maps/interactions/catalogue.json
    inter_path = REPO_ROOT / "data/maps/interactions/catalogue.json"
    inter = json.loads(inter_path.read_text(encoding="utf-8"))
    inter["maps"] = [m for m in inter["maps"] if m["name"] != name]
    inter["maps"].append(
        {
            "name": name,
            "id": mhash,
            "pk_mode": bp["pk_mode"],
            "city_quad": bp["city_quad"],
            "source": f"v3/custom/{name}.map",
            "sha256": obs_sha,
            "region_ids": [],
        }
    )
    inter["counts"]["maps"] = len(inter["maps"])
    inter_path.write_text(json.dumps(inter, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # 5. data/maps/client_traps/catalogue.json
    traps_path = REPO_ROOT / "data/maps/client_traps/catalogue.json"
    traps = json.loads(traps_path.read_text(encoding="utf-8"))
    traps["maps"] = [m for m in traps["maps"] if m["name"] != name]
    traps["maps"].append(
        {
            "name": name,
            "id": mhash,
            "source_archive": "v3_custom",
            "source_path": f"/map/v3/{name}.map",
            "source_sha256": obs_sha,
            "width_px": bp["world_width"],
            "height_px": bp["world_height"],
            "declared_trap_count": 0,
            "traps": [],
        }
    )
    traps["counts"]["maps"] = len(traps["maps"])
    traps_bytes = (json.dumps(traps, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    traps_path.write_bytes(traps_bytes)

    # 6. data/maps/nav_digests/<fnv16>.fbs (remove any prior digest for this map name)
    nav_dir = REPO_ROOT / "data/maps/nav_digests"
    name_utf8 = name.encode("utf-8")
    for existing in nav_dir.glob("*.fbs"):
        if name_utf8 in existing.read_bytes():
            existing.unlink()
    nav_bytes = build_nav_digest_fbs(bp, grid)
    nav_hash = f"{fnv1a64(nav_bytes):016x}"
    (nav_dir / f"{nav_hash}.fbs").write_bytes(nav_bytes)
    nav_gz = len(zlib.compress(nav_bytes, 9))

    # 7. data/monsters/population_by_map.json (compact JSON for recipe_stone_tests!)
    pop_path = REPO_ROOT / "data/monsters/population_by_map.json"
    pop = json.loads(pop_path.read_text(encoding="utf-8"))
    pop[name] = spawns
    pop_path.write_text(
        json.dumps(pop, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )

    print(
        f"[data] map={name} hash={mhash} obs={len(obs_bytes)}B "
        f"(passable={passable_count}, low={low_count}, wall={blocked_count}) "
        f"spawns={len(spawns)} nav={nav_hash}.fbs ({len(nav_bytes)}B, ~{nav_gz}B zlib)"
    )
    print(f"[fnv] obstacles/catalogue.json   = 0x{fnv1a64(obs_cat_bytes):016x}")
    print(f"[fnv] client_traps/catalogue.json = 0x{fnv1a64(traps_bytes):016x}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--blueprint",
        type=Path,
        default=BLUEPRINT_PATH,
        help="Path to spirit_material_realm.json blueprint.",
    )
    parser.add_argument(
        "--emit-assets",
        type=Path,
        default=None,
        help="Optional directory to emit tiles, sprites, minimap JPG, and S2cMapResource .fbs.",
    )
    parser.add_argument(
        "--art-dir",
        type=Path,
        default=None,
        help="Optional directory holding processed_tiles/ and processed_sprites/ custom art.",
    )
    parser.add_argument(
        "--no-art",
        action="store_true",
        help="Force procedural fallback even when custom art directory is present.",
    )
    parser.add_argument(
        "--render-previews",
        type=Path,
        default=None,
        help="Optional directory to render 5 high-res 1280x720 in-engine preview PNGs.",
    )
    parser.add_argument(
        "--skip-data",
        action="store_true",
        help="Only emit assets without modifying data/ files.",
    )
    args = parser.parse_args()

    bp = json.loads(args.blueprint.read_text(encoding="utf-8"))
    grid = generate_obstacle_grid(bp)
    spawns = generate_spawns(bp, grid)
    verify_spawn_reachability(bp, grid, spawns)

    if not args.skip_data:
        update_public_data(bp, grid, spawns)
    if args.emit_assets is not None:
        resolved_art = None if args.no_art else resolve_art_dir(args.art_dir)
        emit_assets(
            bp,
            grid,
            spawns,
            args.emit_assets,
            art_dir=resolved_art,
            preview_dir=args.render_previews,
        )


if __name__ == "__main__":
    main()
