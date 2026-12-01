"""Writes the mobile art table (schema/mobile/art.fbs) with the FlatBuffers runtime.

Field slots are taken from the schema by `fbs_slots`, so this writer follows
the append-only schema without hand-numbered slots.
"""
from __future__ import annotations

import struct
from dataclasses import dataclass, field
from pathlib import Path

import flatbuffers
import numpy as np

import fbs_slots

SCHEMA = Path(__file__).resolve().parent.parent.parent / "schema" / "mobile" / "art.fbs"
D = fbs_slots.parse(SCHEMA)
FILE_IDENTIFIER = b"XLMA"
SCHEMA_VERSION = 1
EMPTY_PAGE = 0xFFFF
_FRAME_FMT, FRAME_SIZE, FRAME_ALIGN = fbs_slots.struct_layout(D, "AtlasFrame")
FRAME_FIELDS = [f.name for f in D["AtlasFrame"].fields]


@dataclass
class Frame:
    page: int = EMPTY_PAGE
    u: int = 0
    v: int = 0
    w: int = 0
    h: int = 0
    dx: int = 0
    dy: int = 0
    sw: int = 0
    sh: int = 0

    def values(self) -> tuple[int, ...]:
        return tuple(getattr(self, name) for name in FRAME_FIELDS)


@dataclass
class OutAction:
    name: str
    directions: int
    frames_per_direction: int
    frame_ms: int
    frames: list[Frame]
    first_frame_offset_y: list[int] = field(default_factory=list)
    source: str = ""


@dataclass
class OutSprite:
    key: str
    kind: int
    actions: list[OutAction]


@dataclass
class OutComposite:
    key: str
    layers: list[str]
    directions: int
    frames_per_direction: int
    orders: list[list[int]]


@dataclass
class OutPage:
    file: str
    width: int
    height: int
    bytes: int
    sha256: bytes
    format: int = 0


@dataclass
class OutChunk:
    x: int
    y: int
    frame: Frame


@dataclass
class OutGround:
    map: str
    world_width: int
    world_height: int
    chunk_width: int
    chunk_height: int
    chunks: list[OutChunk]


def _slot(table: str, name: str) -> int:
    return D[table].field(name).slot


def _frame_struct(b: flatbuffers.Builder, frame: Frame) -> int:
    b.Prep(FRAME_ALIGN, FRAME_SIZE)
    raw = struct.pack(_FRAME_FMT, *frame.values())
    # Prepend the packed bytes back to front (the builder grows downwards).
    for byte in reversed(raw):
        b.PrependUint8(byte)
    return b.Offset()


def _struct_vector(b: flatbuffers.Builder, frames: list[Frame]) -> int:
    b.StartVector(FRAME_SIZE, len(frames), FRAME_ALIGN)
    for frame in reversed(frames):
        _frame_struct(b, frame)
    return b.EndVector()


def _offset_vector(b: flatbuffers.Builder, offsets: list[int]) -> int:
    b.StartVector(4, len(offsets), 4)
    for off in reversed(offsets):
        b.PrependUOffsetTRelative(off)
    return b.EndVector()


def _strings(b: flatbuffers.Builder, values: list[str]) -> int:
    return _offset_vector(b, [b.CreateString(v) for v in values])


def _by_key(items, key):
    return sorted(items, key=lambda item: key(item).encode("utf-8"))


def _action(b: flatbuffers.Builder, a: OutAction) -> int:
    name = b.CreateString(a.name)
    source = b.CreateString(a.source)
    frames = _struct_vector(b, a.frames)
    ffo = b.CreateNumpyVector(np.asarray(a.first_frame_offset_y, dtype="<i2"))
    b.StartObject(len(D["AtlasAction"].fields))
    b.PrependUOffsetTRelativeSlot(_slot("AtlasAction", "name"), name, 0)
    b.PrependUint8Slot(_slot("AtlasAction", "directions"), a.directions, 1)
    b.PrependUint16Slot(_slot("AtlasAction", "frames_per_direction"), a.frames_per_direction, 1)
    b.PrependUint16Slot(_slot("AtlasAction", "frame_ms"), min(0xFFFF, a.frame_ms), 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasAction", "frames"), frames, 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasAction", "first_frame_offset_y_by_direction"), ffo, 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasAction", "source"), source, 0)
    return b.EndObject()


def _sprite(b: flatbuffers.Builder, s: OutSprite) -> int:
    key = b.CreateString(s.key)
    actions = _offset_vector(b, [_action(b, a) for a in sorted(s.actions, key=lambda a: a.name.encode())])
    b.StartObject(len(D["AtlasSprite"].fields))
    b.PrependUOffsetTRelativeSlot(_slot("AtlasSprite", "key"), key, 0)
    b.PrependUint8Slot(_slot("AtlasSprite", "kind"), s.kind, 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasSprite", "actions"), actions, 0)
    return b.EndObject()


def _composite(b: flatbuffers.Builder, c: OutComposite) -> int:
    key = b.CreateString(c.key)
    layers = _strings(b, c.layers)
    stride = len(c.layers)
    flat = []
    for order in c.orders:
        row = list(order)[:stride]
        flat += row + [0xFF] * (stride - len(row))
    orders = b.CreateNumpyVector(np.asarray(flat, dtype="u1"))
    b.StartObject(len(D["AtlasComposite"].fields))
    b.PrependUOffsetTRelativeSlot(_slot("AtlasComposite", "key"), key, 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasComposite", "layers"), layers, 0)
    b.PrependUint8Slot(_slot("AtlasComposite", "directions"), c.directions, 8)
    b.PrependUint16Slot(_slot("AtlasComposite", "frames_per_direction"), c.frames_per_direction, 10)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasComposite", "orders"), orders, 0)
    return b.EndObject()


def _page(b: flatbuffers.Builder, p: OutPage) -> int:
    file = b.CreateString(p.file)
    sha = b.CreateNumpyVector(np.frombuffer(p.sha256, dtype="u1"))
    b.StartObject(len(D["AtlasPage"].fields))
    b.PrependUOffsetTRelativeSlot(_slot("AtlasPage", "file"), file, 0)
    b.PrependUint16Slot(_slot("AtlasPage", "width"), p.width, 0)
    b.PrependUint16Slot(_slot("AtlasPage", "height"), p.height, 0)
    b.PrependUint8Slot(_slot("AtlasPage", "format"), p.format, 0)
    b.PrependUint32Slot(_slot("AtlasPage", "bytes"), p.bytes, 0)
    b.PrependUOffsetTRelativeSlot(_slot("AtlasPage", "sha256"), sha, 0)
    return b.EndObject()


def _chunk(b: flatbuffers.Builder, c: OutChunk) -> int:
    b.StartObject(len(D["GroundChunk"].fields))
    b.PrependInt32Slot(_slot("GroundChunk", "x"), c.x, 0)
    b.PrependInt32Slot(_slot("GroundChunk", "y"), c.y, 0)
    _frame_struct(b, c.frame)
    b.PrependStructSlot(_slot("GroundChunk", "frame"), b.Offset(), 0)
    return b.EndObject()


def _ground(b: flatbuffers.Builder, g: OutGround) -> int:
    name = b.CreateString(g.map)
    chunks = _offset_vector(b, [_chunk(b, c) for c in g.chunks])
    b.StartObject(len(D["GroundMap"].fields))
    b.PrependUOffsetTRelativeSlot(_slot("GroundMap", "map"), name, 0)
    b.PrependUint32Slot(_slot("GroundMap", "world_width"), g.world_width, 0)
    b.PrependUint32Slot(_slot("GroundMap", "world_height"), g.world_height, 0)
    b.PrependUint16Slot(_slot("GroundMap", "chunk_width"), g.chunk_width, 0)
    b.PrependUint16Slot(_slot("GroundMap", "chunk_height"), g.chunk_height, 0)
    b.PrependUOffsetTRelativeSlot(_slot("GroundMap", "chunks"), chunks, 0)
    return b.EndObject()


def build(scale: float, pages: list[OutPage], sprites: list[OutSprite],
          composites: list[OutComposite], grounds: list[OutGround]) -> bytes:
    b = flatbuffers.Builder(1 << 20)
    page_offs = _offset_vector(b, [_page(b, p) for p in pages])
    sprite_offs = _offset_vector(b, [_sprite(b, s) for s in _by_key(sprites, lambda s: s.key)])
    comp_offs = _offset_vector(b, [_composite(b, c) for c in _by_key(composites, lambda c: c.key)])
    ground_offs = _offset_vector(b, [_ground(b, g) for g in _by_key(grounds, lambda g: g.map)])
    b.StartObject(len(D["ArtTable"].fields))
    b.PrependUint32Slot(_slot("ArtTable", "schema_version"), SCHEMA_VERSION, 0)
    b.PrependFloat32Slot(_slot("ArtTable", "scale"), scale, 0.0)
    b.PrependUOffsetTRelativeSlot(_slot("ArtTable", "pages"), page_offs, 0)
    b.PrependUOffsetTRelativeSlot(_slot("ArtTable", "sprites"), sprite_offs, 0)
    b.PrependUOffsetTRelativeSlot(_slot("ArtTable", "composites"), comp_offs, 0)
    b.PrependUOffsetTRelativeSlot(_slot("ArtTable", "grounds"), ground_offs, 0)
    root = b.EndObject()
    b.Finish(root, file_identifier=FILE_IDENTIFIER)
    return bytes(b.Output())
