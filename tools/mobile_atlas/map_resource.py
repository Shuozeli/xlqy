"""Reader for the typed map frames `assets/maps/<hash>.fbs`.

Each file is an `S2cWrapper { msg: AnyS2c }` whose message is an
`S2cMapResource` (schema/protocol/map_resource.fbs). Field slots come from
the schema, never from hard-coded numbers.
"""
from __future__ import annotations

import struct
from dataclasses import dataclass
from pathlib import Path

from flatbuffers.table import Table

import fbs_slots

HERE = Path(__file__).resolve().parent
SCHEMA = HERE.parent.parent / "schema" / "protocol"


@dataclass
class MapObject:
    sprite: str
    x1: int
    y1: int
    x2: int
    y2: int
    frame_count: int
    frame_interval: int


@dataclass
class MapResource:
    map: str
    tile_base: str
    world_width: int
    world_height: int
    tile_columns: int
    tile_rows: int
    cell_width: float
    cell_height: float
    tile_names: list[str]
    tile_indices: list[int]
    ground_objects: list[MapObject]
    scene_objects: list[MapObject]
    npc_names: list[str]


_RES = fbs_slots.parse(SCHEMA / "map_resource.fbs")
_WRAP = fbs_slots.parse(SCHEMA / "wrapper.fbs")


class _T:
    def __init__(self, table: Table, decl: fbs_slots.Decl):
        self.t, self.d = table, decl

    def _off(self, name: str) -> int:
        return self.t.Offset(self.d.field(name).vtable_offset)

    def scalar(self, name: str, fmt: str, default=0):
        o = self._off(name)
        return struct.unpack_from("<" + fmt, self.t.Bytes, self.t.Pos + o)[0] if o else default

    def string(self, name: str) -> str:
        o = self._off(name)
        return self.t.String(self.t.Pos + o).decode("utf-8") if o else ""

    def vector(self, name: str) -> tuple[int, int]:
        o = self._off(name)
        if not o:
            return 0, 0
        return self.t.Vector(o), self.t.VectorLen(o)

    def strings(self, name: str) -> list[str]:
        start, n = self.vector(name)
        return [self.t.String(start + 4 * i).decode("utf-8") for i in range(n)]

    def scalars(self, name: str, fmt: str) -> list[int]:
        start, n = self.vector(name)
        size = struct.calcsize("<" + fmt)
        return list(struct.unpack_from(f"<{n}{fmt}", self.t.Bytes, start)) if n else [] if size else []

    def tables(self, name: str, decl: fbs_slots.Decl) -> list["_T"]:
        start, n = self.vector(name)
        out = []
        for i in range(n):
            pos = self.t.Indirect(start + 4 * i)
            out.append(_T(Table(self.t.Bytes, pos), decl))
        return out


def _objects(t: _T, name: str, sprites: list[str]) -> list[MapObject]:
    out = []
    for o in t.tables(name, _RES["MapSceneObject"]):
        index = o.scalar("sprite_index", "I")
        out.append(MapObject(
            sprite=sprites[index] if index < len(sprites) else "",
            x1=o.scalar("x1", "i"), y1=o.scalar("y1", "i"), x2=o.scalar("x2", "i"), y2=o.scalar("y2", "i"),
            frame_count=o.scalar("frame_count", "H"), frame_interval=o.scalar("frame_interval", "i"),
        ))
    return out


def read(path: str | Path) -> MapResource:
    buf = bytearray(Path(path).read_bytes())
    if len(buf) >= 8 and struct.unpack_from("<I", buf, 0)[0] == len(buf) - 4:
        buf = buf[4:]  # size-prefixed frame, as on the wire
    root = Table(buf, struct.unpack_from("<I", buf, 0)[0])
    wrapper = _T(root, _WRAP["S2cWrapper"])
    msg_off = wrapper._off("msg")
    if not msg_off:
        raise ValueError(f"{path}: S2cWrapper without a message")
    res = _T(Table(buf, root.Indirect(root.Pos + msg_off)), _RES["S2cMapResource"])
    sprites = res.strings("sprite_names")
    return MapResource(
        map=res.string("map"), tile_base=res.string("tile_base"),
        world_width=res.scalar("world_width", "I"), world_height=res.scalar("world_height", "I"),
        tile_columns=res.scalar("tile_columns", "I"), tile_rows=res.scalar("tile_rows", "I"),
        cell_width=res.scalar("cell_width", "f", 0.0), cell_height=res.scalar("cell_height", "f", 0.0),
        tile_names=res.strings("tile_names"), tile_indices=res.scalars("tile_indices", "H"),
        ground_objects=_objects(res, "ground_objects", sprites),
        scene_objects=_objects(res, "scene_objects", sprites),
        npc_names=[n.string("name") for n in res.tables("npc_placements", _RES["MapNpcPlacement"])],
    )


def find(maps_dir: str | Path, name: str) -> tuple[Path, MapResource]:
    for path in sorted(Path(maps_dir).glob("*.fbs")):
        try:
            res = read(path)
        except Exception:  # noqa: BLE001 - not a map frame
            continue
        if res.map == name:
            return path, res
    raise FileNotFoundError(f"no typed map frame for {name} in {maps_dir}")


def package_path(reference: str) -> str:
    """Map-frame sprite reference -> `assets/`-relative path (mobile/src/world/paths.ts)."""
    path = reference.lstrip("/")
    for prefix in ("static/", "assets/"):
        if path.startswith(prefix):
            path = path[len(prefix):]
    if path.startswith("png/source/tile/"):
        return "tiles/" + path[len("png/source/tile/"):]
    if path.startswith("png/source/image/"):
        return "img/" + path[len("png/source/image/"):]
    return path
