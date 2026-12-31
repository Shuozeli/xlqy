import json
import os
import struct
import sys
from pathlib import Path

import pytest
from PIL import Image

np = pytest.importorskip("numpy")
zstandard = pytest.importorskip("zstandard")
pytest.importorskip("etcpak")
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import block_pictures as tool  # noqa: E402


def unpack(data, column=0, row=0):
    """The kept box and the pixels of one frame of an .xbp file."""
    assert data[:4] == b"XBP1"
    columns, rows, _, _ = struct.unpack_from("<4H", data, 4)
    x, y, width, height, start, length = struct.unpack_from("<4H2I", data, 12 + 16 * (row * columns + column))
    at, raw = 12 + 16 * columns * rows + start, b""
    end = at + length
    while at < end:
        (size,) = struct.unpack_from("<I", data, at)
        raw += zstandard.ZstdDecompressor().decompress(data[at + 4:at + 4 + size])
        at += 4 + size
    pixels = Image.frombytes("RGBA", (width, height), raw, "bcn", (7, "BC7")) if raw else None
    return (x, y, width, height), pixels and np.asarray(pixels)


def sheet(width, height, *spots):
    picture = np.zeros((height, width, 4), np.uint8)
    for x, y, w, h in spots:
        picture[y:y + h, x:x + w] = (200, 100, 40, 255)
    return picture


def test_each_frame_keeps_only_what_is_drawn_on_it():
    # Arrange: two frames of 32x32, one with a 6x6 spot, one empty
    picture = sheet(64, 32, (11, 9, 6, 6))

    # Act
    data, memory = tool.pack_file(picture, 2, 1)

    # Assert
    box, pixels = unpack(data)
    assert box == (10, 8, 8, 8)
    assert unpack(data, 1) == ((0, 0, 0, 0), None)
    assert memory == 64
    assert abs(pixels[4, 4].astype(int) - (200, 100, 40, 255)).max() <= 3


def test_a_clear_pixel_beside_the_drawing_has_its_colour():
    # Act
    data, _ = tool.pack_file(sheet(32, 32, (8, 8, 8, 8)), 1, 1)

    # Assert
    _, pixels = unpack(data)
    assert pixels[0, 4, 3] <= 3
    assert abs(pixels[0, 4, :3].astype(int) - (200, 100, 40)).max() <= 12


def test_the_edge_goes_on_where_the_last_block_ends_outside():
    # Act
    data, _ = tool.pack_file(sheet(6, 6, (0, 0, 6, 6)), 1, 1)

    # Assert
    box, pixels = unpack(data)
    assert box == (0, 0, 8, 8)
    assert pixels[7, 7, 3] >= 254


def test_a_large_frame_is_packed_in_steps(monkeypatch):
    # Arrange
    monkeypatch.setattr(tool, "CHUNK", 32)

    # Act
    data, memory = tool.pack_file(sheet(16, 16, (0, 0, 16, 16)), 1, 1)

    # Assert
    assert memory == 256
    assert unpack(data)[1].shape == (16, 16, 4)


def test_a_picture_keeps_its_size(tmp_path):
    # Arrange
    name = "skills/a_f000.png"
    for folder, side in (("", 16), ("hd/", 64)):
        path = (tmp_path / folder / name).with_suffix(".webp" if folder else ".png")
        path.parent.mkdir(parents=True)
        Image.fromarray(sheet(side, side, (0, 0, side, side))).save(path, lossless=True)

    # Act
    memory = tool.build(tmp_path, tmp_path / "bc", 1)

    # Assert
    data = (tmp_path / "bc/skills/a_f000.xbp").read_bytes()
    assert memory == {name: 64 ** 2}
    assert struct.unpack_from("<4H", data, 4) == (1, 1, 64, 64)
    assert json.loads((tmp_path / "bc/effects.json").read_text()) == {"skills/a": 64 ** 2}


def test_a_window_picture_is_premultiplied_and_not_cut(tmp_path):
    # Arrange: half clear in the middle, nothing around it
    name = f"{tool.WINDOWS}/a_f000.png"
    picture = sheet(64, 64, (16, 16, 32, 32))
    picture[..., 3] //= 2
    for folder, side in (("", 16), ("hd/", 64)):
        path = (tmp_path / folder / name).with_suffix(".webp" if folder else ".png")
        path.parent.mkdir(parents=True)
        Image.fromarray(picture[:side, :side]).save(path, lossless=True)

    # Act
    tool.build(tmp_path, tmp_path / "bc", 1)

    # Assert
    box, pixels = unpack((tmp_path / "bc" / name).with_suffix(".xbp").read_bytes())
    assert box == (0, 0, 64, 64)
    assert abs(pixels[32, 32].astype(int) - (100, 50, 20, 127)).max() <= 3
    assert pixels[2, 2].max() <= 1


def test_the_directions_of_a_sheet_are_one_file(tmp_path):
    # Arrange: 2 frames x 2 directions, one enlarged file for each direction
    name = "npcs/sheets/a.png"
    (tmp_path / "npcs/sheets").mkdir(parents=True)
    (tmp_path / "hd/npcs/sheets").mkdir(parents=True)
    Image.fromarray(sheet(32, 32)).save(tmp_path / name)
    for row in range(2):
        part = Image.fromarray(sheet(48, 24, (4 + 24 * row, 4, 8, 8)))
        part.save(tmp_path / f"hd/npcs/sheets/a_{row}.webp", lossless=True)
    cells = {name: {"cell": [16, 16], "box": [2, 2, 12, 12]}}
    (tmp_path / "hd/cells.json").write_text(json.dumps(cells))

    # Act
    tool.build(tmp_path, tmp_path / "bc", 1)

    # Assert
    data = (tmp_path / "bc/npcs/sheets/a.xbp").read_bytes()
    assert struct.unpack_from("<4H", data, 4) == (2, 2, 24, 24)
    kept = [[unpack(data, column, row)[0][2] for column in range(2)] for row in range(2)]
    assert kept == [[12, 0], [0, 12]]


def test_a_file_newer_than_its_picture_is_kept_and_a_changed_picture_is_packed_again(tmp_path, monkeypatch):
    # Arrange
    name = "skills/a_f000.png"
    original, enlarged = tmp_path / name, tmp_path / "hd/skills/a_f000.webp"
    for path, side in ((original, 16), (enlarged, 64)):
        path.parent.mkdir(parents=True)
        Image.fromarray(sheet(side, side, (0, 0, side, side))).save(path, lossless=True)
    packed = []
    whole = tool.pack_file
    monkeypatch.setattr(tool, "pack_file", lambda *a: packed.append(a[0].shape[0]) or whole(*a))
    convert = lambda: tool.convert(tmp_path, tmp_path / "bc", name, None)

    # Act
    first, second = convert(), convert()
    os.utime(enlarged, (4e9, 4e9))
    third = convert()

    # Assert
    assert first == second == third == (name, 64 ** 2)
    assert packed == [64, 64]
