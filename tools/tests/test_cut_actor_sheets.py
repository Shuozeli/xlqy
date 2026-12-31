import shutil
import sys
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import cut_actor_sheets as sheets  # noqa: E402

CELL = (40, 30)


def sheet(scale: float = 1.0) -> Image.Image:
    """2 rows of 3 frames; frame n is a block of its own colour, 10 x 12 at (15, 8)."""
    pixels = np.zeros((60, 120, 4), "uint8")
    for frame in range(6):
        row, column = divmod(frame, 3)
        top, left = row * 30 + 8, column * 40 + 15
        pixels[top:top + 12, left:left + 10] = (40 * frame, 200, 90, 255)
    whole = Image.fromarray(pixels)
    size = round(whole.width * scale), round(whole.height * scale)
    return whole.resize(size, Image.Resampling.NEAREST)


def test_the_box_holds_what_any_frame_draws_and_a_border():
    # Act
    box = sheets.drawn_box(sheet(), CELL)

    # Assert
    assert box == (11, 4, 18, 20)


def test_an_empty_sheet_has_no_box():
    # Act
    box = sheets.drawn_box(Image.new("RGBA", (120, 60)), CELL)

    # Assert
    assert box is None


@pytest.mark.parametrize("scale", [1.0, 1.28, 4.0])
def test_every_frame_stays_in_its_cell_at_its_place(scale):
    # Arrange: at 1.28 a cell is 51.2 pixels wide.
    box = sheets.drawn_box(sheet(), CELL)

    # Act
    result = np.asarray(sheets.cut(sheet(scale), (3, 2), CELL, box)).astype(int)

    # Assert
    width, height = int(18 * scale + 1e-6), int(20 * scale + 1e-6)
    assert result.shape == (2 * height, 3 * width, 4)
    for frame in range(6):
        row, column = divmod(frame, 3)
        cell = result[row * height:(row + 1) * height, column * width:(column + 1) * width]
        assert abs(cell[height // 2, width // 2] - (40 * frame, 200, 90, 255)).max() <= 2
        assert cell[0, :, 3].max() == cell[-1, :, 3].max() == 0


def test_a_sheet_too_large_for_memory_becomes_a_file_for_each_direction(monkeypatch):
    # Arrange
    whole = sheets.cut(sheet(4.0), (3, 2), CELL, (11, 4, 18, 20))
    monkeypatch.setattr(sheets, "DECODED_BYTES", whole.width * whole.height * 4 - 1)

    # Act
    parts = sheets.files(whole, 2, Path("x/0a.webp"))

    # Assert
    assert [(str(path), part.size) for path, part in parts.items()] == [
        ("x/0a_0.webp", (3 * 72, 80)), ("x/0a_1.webp", (3 * 72, 80))]
    assert parts[Path("x/0a_1.webp")].tobytes() == whole.crop((0, 80, 216, 160)).tobytes()


def test_a_sheet_that_fits_stays_one_file():
    # Arrange
    whole = sheets.cut(sheet(4.0), (3, 2), CELL, (11, 4, 18, 20))

    # Act
    parts = sheets.files(whole, 2, Path("x/0a.webp"))

    # Assert
    assert list(parts.values()) == [whole]


@pytest.mark.skipif(shutil.which("cwebp") is None, reason="needs cwebp")
def test_a_converted_sheet_is_a_webp_with_the_cut_grid(tmp_path):
    # Arrange
    sheet().save(tmp_path / "small.png")
    sheet(2.0).save(tmp_path / "large.png")

    # Act
    entry = sheets.convert(tmp_path / "small.png", tmp_path / "large.png", tmp_path / "x/0a.webp", CELL)

    # Assert
    assert entry == {"cell": [40, 30], "box": [11, 4, 18, 20]}
    with Image.open(tmp_path / "x/0a.webp") as result:
        assert (result.format, result.size) == ("WEBP", (3 * 36, 2 * 40))


def test_the_grid_of_every_kind_of_actor_is_found():
    # Arrange
    entry = {"category": "pets", "id": "0a", "cell_width": 40, "cell_height": 30}
    player = {"category": "players", "id": "0b", "cell_width": 40, "cell_height": 30}

    # Act
    found = sheets.grids({"supplemental": {"x": entry | {"actions": [{"sprite": entry | {"id": "0c"}}]}, "y": player}})

    # Assert
    assert found == {"pets/sheets/0a.png": CELL, "pets/sheets/0c.png": CELL}
