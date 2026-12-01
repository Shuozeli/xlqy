"""Tests for the mobile atlas tool.

    uv run --with pillow --with numpy --with flatbuffers --with pytest \
        python -m pytest tools/mobile_atlas/test_mobile_atlas.py
"""
from __future__ import annotations

import struct
import sys
from pathlib import Path

import numpy as np
from flatbuffers.table import Table
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import art_writer as aw  # noqa: E402
import build_atlas  # noqa: E402
import fbs_slots  # noqa: E402
from pack import PagePacker  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent.parent
FIXTURE = ROOT / "mobile" / "test" / "fixtures" / "art-tiny.xlart"


def tiny_table() -> bytes:
    """A two-sprite table: one 2-frame action and one empty frame, plus a composite."""
    frames = [aw.Frame(0, 1, 1, 10, 20, -5, -18, 12, 24), aw.Frame()]
    sprites = [
        aw.OutSprite("enemies/b", 0, [aw.OutAction("站立", 1, 2, 160, frames, [70], "enemies/sheets/b.png")]),
        aw.OutSprite("enemies/a", 0, [aw.OutAction("跑步", 1, 1, 80, [aw.Frame(0, 14, 1, 3, 4, 0, 0, 3, 4)], [], "")]),
    ]
    comps = [aw.OutComposite("player/x/站立", ["enemies/a", "enemies/b"], 1, 2, [[1, 0], [0]])]
    pages = [aw.OutPage("pages/p-000.webp", 2048, 2048, 1234, b"\x01" * 32)]
    return aw.build(0.84, pages, sprites, comps, [])


def read_root(data: bytes) -> Table:
    buf = bytearray(data)
    return Table(buf, struct.unpack_from("<I", buf, 0)[0])


def field(table: Table, decl: str, name: str) -> int:
    return table.Offset(aw.D[decl].field(name).vtable_offset)


def test_union_field_takes_two_slots():
    # Arrange
    decls = fbs_slots.parse(ROOT / "schema" / "protocol" / "wrapper.fbs")

    # Act
    wrapper = decls["S2cWrapper"]

    # Assert
    assert [(f.name, f.slot) for f in wrapper.fields] == [("msg_type", 0), ("msg", 1)]


def test_atlas_frame_struct_layout_matches_schema():
    # Arrange / Act
    fmt, size, align = fbs_slots.struct_layout(aw.D, "AtlasFrame")

    # Assert
    assert (fmt, size, align) == ("<HHHHHhhHH", 18, 2)


def test_art_table_has_identifier_and_version():
    # Arrange
    data = tiny_table()

    # Act
    root = read_root(data)

    # Assert
    assert data[4:8] == aw.FILE_IDENTIFIER
    off = field(root, "ArtTable", "schema_version")
    assert struct.unpack_from("<I", root.Bytes, root.Pos + off)[0] == 1


def test_art_table_sprites_are_sorted_by_key():
    # Arrange
    root = read_root(tiny_table())
    vec = root.Vector(field(root, "ArtTable", "sprites"))

    # Act
    keys = []
    for i in range(root.VectorLen(field(root, "ArtTable", "sprites"))):
        sprite = Table(root.Bytes, root.Indirect(vec + 4 * i))
        keys.append(sprite.String(sprite.Pos + field(sprite, "AtlasSprite", "key")).decode())

    # Assert
    assert keys == ["enemies/a", "enemies/b"]


def test_packer_never_overlaps_and_stays_on_page():
    # Arrange
    rng = np.random.default_rng(7)
    sizes = [(int(w), int(h)) for w, h in rng.integers(8, 300, size=(400, 2))]
    packer = PagePacker(1024)

    # Act
    placed = [(packer.place(w, h), w, h) for w, h in sizes]

    # Assert
    by_page: dict[int, list[tuple[int, int, int, int]]] = {}
    for spot, w, h in placed:
        assert 0 <= spot.x and spot.x + w <= 1024 and 0 <= spot.y and spot.y + h <= 1024
        by_page.setdefault(spot.page, []).append((spot.x, spot.y, w, h))
    for rects in by_page.values():
        for i, (ax, ay, aw_, ah) in enumerate(rects):
            for bx, by, bw, bh in rects[i + 1:]:
                assert ax + aw_ <= bx or bx + bw <= ax or ay + ah <= by or by + bh <= ay


def test_trim_keeps_the_opaque_box_offset(tmp_path, monkeypatch):
    # Arrange: a 2x1 sheet of 20x10 cells; the second cell has a 3x2 opaque box at (5, 4).
    sheet = np.zeros((10, 40, 4), dtype=np.uint8)
    sheet[4:6, 25:28] = (200, 100, 50, 255)
    Image.fromarray(sheet, "RGBA").save(tmp_path / "s.png")
    monkeypatch.setattr(build_atlas, "ASSETS", tmp_path)

    # Act
    _, trims, _ = build_atlas.trim_image(("s.png", [(0, 0, 20, 10), (20, 0, 20, 10)], 1.0, True, "box", 0))

    # Assert
    assert trims[0] is None
    t = trims[1]
    assert (t.bx, t.by, t.bw, t.bh, t.tw, t.th) == (5, 4, 3, 2, 3, 2)


def test_trim_scales_but_keeps_source_size():
    # Arrange
    w, h = 100, 50

    # Act
    tw, th = build_atlas._scaled(w, h, 0.84)

    # Assert
    assert (tw, th) == (84, 42)


def write_fixture() -> None:
    """Regenerate the cross-language fixture read by mobile/test/render/art_table.test.ts."""
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_bytes(tiny_table())


def test_fixture_is_current():
    # Arrange
    expected = tiny_table()

    # Act
    current = FIXTURE.read_bytes() if FIXTURE.exists() else b""

    # Assert
    assert current == expected, "run: python tools/mobile_atlas/test_mobile_atlas.py --write-fixture"


if __name__ == "__main__" and "--write-fixture" in sys.argv:
    write_fixture()
    print(f"wrote {FIXTURE}")
