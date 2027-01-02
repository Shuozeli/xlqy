#!/usr/bin/env python3
"""Deterministic procedural generator for the XLQY 3.0 「灵材秘境」 map.

Reads `data/maps/custom/spirit_material_realm.json` and writes public-repo
navigation, obstacle, catalogue, trap, and population data under `data/`.
With `--emit-assets <out_dir>`, also generates procedural 128x64 isometric
terrain tiles, the 800x600 minimap overview JPG, and the compiled size-prefixed
`S2cWrapper(S2cMapResource)` FlatBuffers frame — never committing anything
under `assets/`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import random
import struct
import zlib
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
        self._vtables: list[int] = []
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
        # Patch table's soffset (table_off - vtable_off) as signed i32 LE.
        soff = vtable_off - table_off
        patched = struct.pack("<i", soff)
        # In reversed buffer, the i32 at table_off occupies [table_off - 4 : table_off].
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


def generate_obstacle_grid(bp: dict) -> list[int]:
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    seed = bp["seed"]
    plaza = bp["plaza"]
    cx = plaza["center_col"]
    cy = plaza["center_row"]
    rx = plaza["radius_cols"]
    ry = plaza["radius_rows"]

    grid = [PASSABLE] * (cols * rows)

    for r in range(rows):
        for c in range(cols):
            # Organic perimeter cliff/water boundary wall (5..8 cells thick).
            edge_dist = min(c, cols - 1 - c, r, rows - 1 - r)
            coast_noise = value_noise(c * 0.12, r * 0.12, seed + 17)
            border_thickness = 5 + int(coast_noise * 4)
            if edge_dist < border_thickness:
                grid[r * cols + c] = MAP_OBST
                continue

            # Central sanctuary plaza: always completely passable.
            dx_p = (c - cx) / rx
            dy_p = (r - cy) / ry
            if dx_p * dx_p + dy_p * dy_p <= 1.15:
                grid[r * cols + c] = PASSABLE
                continue

            # Cardinal stone avenues (width ~9 cols / 13 rows) connecting quadrants.
            on_ew_road = abs(r - cy) <= 6
            on_ns_road = abs(c - cx) <= 5
            # Diagonal ring road around mid-radius so players can flank between quadrants.
            ring_d = math.hypot((c - cx) / 56.0, (r - cy) / 84.0)
            on_ring_road = abs(ring_d - 1.0) <= 0.10
            if on_ew_road or on_ns_road or on_ring_road:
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

    # Guarantee entrance and 5x5 neighborhood around (6400, 4800) are passable.
    ex = bp["entrance"][0] // bp["obs_cell_width"]
    ey = bp["entrance"][1] // bp["obs_cell_height"]
    for dr in range(-4, 5):
        for dc in range(-4, 5):
            grid[(ey + dr) * cols + (ex + dc)] = PASSABLE

    return grid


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
        # Require the cell itself AND its 4-neighbors to be strictly passable.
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
                        # Keep clear of entrance plaza center (radius 640).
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


# ── Procedural Art & Compiled Map Frame (--emit-assets) ──────────────────────

TILE_PALETTES = [
    # 1..4: Central sanctuary marble/jade stone plaza
    ((186, 184, 174), (168, 166, 155), (204, 202, 192)),
    ((176, 180, 172), (158, 164, 156), (195, 198, 190)),
    ((192, 186, 170), (174, 168, 152), (210, 204, 188)),
    ((166, 174, 168), (148, 158, 152), (184, 192, 186)),
    # 5..8: NW Jade-slate mineral canyon
    ((74, 96, 108), (58, 78, 90), (104, 134, 148)),
    ((66, 88, 102), (52, 70, 84), (92, 122, 136)),
    ((82, 104, 114), (66, 86, 96), (124, 162, 174)),
    ((62, 82, 96), (48, 64, 78), (138, 186, 198)),
    # 9..12: NE Emerald spirit herb meadow
    ((72, 126, 78), (58, 108, 64), (104, 162, 98)),
    ((66, 118, 74), (52, 98, 60), (96, 152, 92)),
    ((80, 134, 82), (64, 114, 68), (144, 188, 118)),
    ((74, 122, 84), (58, 104, 68), (168, 196, 132)),
    # 13..16: SW Ancient mossy woodland & crystal springs
    ((56, 108, 92), (44, 90, 76), (86, 146, 128)),
    ((50, 98, 86), (38, 82, 72), (76, 134, 120)),
    ((62, 116, 102), (48, 96, 86), (106, 172, 164)),
    ((46, 112, 118), (34, 92, 98), (94, 184, 196)),
    # 17..20: SE Golden savanna beast grove
    ((142, 126, 74), (122, 106, 60), (174, 156, 98)),
    ((134, 118, 68), (114, 98, 56), (164, 148, 90)),
    ((150, 134, 80), (130, 114, 66), (184, 166, 108)),
    ((128, 114, 66), (108, 96, 54), (156, 140, 86)),
    # 21..22: Stone avenues & border cliff/water
    ((152, 146, 134), (134, 128, 116), (172, 166, 154)),
    ((144, 138, 126), (126, 120, 110), (164, 158, 146)),
    ((40, 52, 62), (28, 38, 48), (62, 78, 92)),
    ((34, 58, 76), (24, 44, 60), (58, 92, 116)),
]


def tile_index_for(bp: dict, grid: list[int], tx: int, ty: int) -> int:
    """Return 1-based tile index (1..24) for isometric tile (tx, ty)."""
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    oc = min(cols - 1, tx * 2 + 1)
    orow = min(rows - 1, ty * 2 + 1)
    obs_val = grid[orow * cols + oc]
    h = (tx * 73856093 ^ ty * 19349663) & 3

    if obs_val == MAP_OBST:
        return 23 if (h & 1) == 0 else 24

    cx = bp["plaza"]["center_col"]
    cy = bp["plaza"]["center_row"]
    dx_p = (oc - cx) / bp["plaza"]["radius_cols"]
    dy_p = (orow - cy) / bp["plaza"]["radius_rows"]
    if dx_p * dx_p + dy_p * dy_p <= 1.15:
        return 1 + h

    ring_d = math.hypot((oc - cx) / 56.0, (orow - cy) / 84.0)
    if abs(orow - cy) <= 6 or abs(oc - cx) <= 5 or abs(ring_d - 1.0) <= 0.10:
        return 21 + (h & 1)

    if oc < cx and orow < cy:
        return 5 + h  # NW mine
    if oc >= cx and orow < cy:
        return 9 + h  # NE herbs
    if oc < cx and orow >= cy:
        return 13 + h  # SW wood + spring
    return 17 + h  # SE beasts


def emit_assets(bp: dict, grid: list[int], out_dir: Path) -> None:
    tiles_dir = out_dir / "tiles" / bp["name"]
    maps_dir = out_dir / "maps"
    tiles_dir.mkdir(parents=True, exist_ok=True)
    maps_dir.mkdir(parents=True, exist_ok=True)

    tw = bp["tile_width"]
    th = bp["tile_height"]
    tile_names: list[str] = []

    # 1. Procedural 128x64 seamless tiles
    for idx, (base_c, dark_c, accent_c) in enumerate(TILE_PALETTES, start=1):
        stem = f"{idx:04d}_f000"
        name = f"{stem}.png"
        tile_names.append(stem)
        img = Image.new("RGB", (tw, th), base_c)
        px = img.load()
        rng = random.Random(bp["seed"] + idx * 7919)
        for y in range(th):
            for x in range(tw):
                n = value_noise(x * 0.14, y * 0.22, bp["seed"] + idx * 31)
                if n < 0.36:
                    c = dark_c
                elif n > 0.72:
                    c = accent_c
                else:
                    c = base_c
                jitter = rng.randint(-6, 6)
                px[x, y] = (
                    max(0, min(255, c[0] + jitter)),
                    max(0, min(255, c[1] + jitter)),
                    max(0, min(255, c[2] + jitter)),
                )
        # Subtle stone tile seam for plaza/road tiles
        if idx <= 4 or idx in (21, 22):
            draw = ImageDraw.Draw(img)
            draw.line([(0, th // 2), (tw // 2, 0), (tw - 1, th // 2), (tw // 2, th - 1), (0, th // 2)], fill=dark_c)
        img.save(tiles_dir / name, "PNG", optimize=True)

    # 2. 800x600 minimap overview JPG (exact 16 world units / pixel)
    mm_w = bp["world_width"] // 16
    mm_h = bp["world_height"] // 16
    cols = bp["obs_cols"]
    rows = bp["obs_rows"]
    mini = Image.new("RGB", (mm_w, mm_h))
    mpx = mini.load()
    for py in range(mm_h):
        orow = min(rows - 1, (py * 16) // bp["obs_cell_height"])
        ty = min(bp["tile_rows"] - 1, (py * 16) // th)
        for px_i in range(mm_w):
            oc = min(cols - 1, (px_i * 16) // bp["obs_cell_width"])
            tx = min(bp["tile_columns"] - 1, (px_i * 16) // tw)
            tidx = tile_index_for(bp, grid, tx, ty)
            col = TILE_PALETTES[tidx - 1][0]
            if grid[orow * cols + oc] == LOW_OBST:
                col = TILE_PALETTES[tidx - 1][1]
            mpx[px_i, py] = col
    mini.save(maps_dir / f"{bp['hash']}.jpg", "JPEG", quality=88)

    # 3. Compiled S2cWrapper(S2cMapResource) FlatBuffers frame
    tcols = bp["tile_columns"]
    trows = bp["tile_rows"]
    tile_indices = [
        tile_index_for(bp, grid, tx, ty)
        for ty in range(trows)
        for tx in range(tcols)
    ]
    blocked_coords = [
        (c, r)
        for r in range(rows)
        for c in range(cols)
        if grid[r * cols + c] != PASSABLE
    ]
    obs_classes = pack_obstacle_classes(grid)

    b = FbBuilder()
    map_off = b.create_string(bp["name"])
    img_off = b.create_string(f"assets/maps/{bp['hash']}.jpg")
    base_off = b.create_string(f"assets/tiles/{bp['name']}")
    tn_offs = [b.create_string(n) for n in tile_names]
    tile_names_off = b.create_offset_vector(tn_offs)
    tile_indices_off = b.create_u16_vector(tile_indices)
    sprite_names_off = b.create_offset_vector([])
    ground_off = b.create_offset_vector([])
    scene_off = b.create_offset_vector([])
    blocked_off = b.create_map_coord_vector(blocked_coords)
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
    b.add_f32(7, float(bp["obs_cell_width"]), 0.0)
    b.add_f32(8, float(bp["obs_cell_height"]), 0.0)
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
    print(f"[emit-assets] tiles={len(tile_names)} minimap={mm_w}x{mm_h} map_fbs={len(frame)}B -> {out_dir}")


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
        help="Optional directory to emit procedural tiles, minimap JPG, and S2cMapResource .fbs.",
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

    if not args.skip_data:
        update_public_data(bp, grid, spawns)
    if args.emit_assets is not None:
        emit_assets(bp, grid, args.emit_assets)


if __name__ == "__main__":
    main()
