import sys
from fractions import Fraction
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import enlarge_layers as layers  # noqa: E402

CELL = (8, 4)


def sheet(scale: float) -> Image.Image:
    """8 directions of 2 frames; each cell is filled with a colour of its own."""
    pixels = np.zeros((32, 16, 4), "uint8")
    for row in range(8):
        for column in range(2):
            pixels[row * 4:row * 4 + 4, column * 8:column * 8 + 8] = (30 * row, 120 * column, 9, 255)
    whole = Image.fromarray(pixels)
    return whole.resize((round(16 * scale), round(32 * scale)), Image.Resampling.NEAREST)


@pytest.mark.parametrize("scale", [1.0, 2.0, 4.0])
@pytest.mark.parametrize("times", [layers.PLAYER, layers.MOUNT])
def test_every_sheet_gets_the_same_scale_and_no_frame_runs_into_the_next(scale, times):
    # Act
    result = layers.rescale(sheet(scale), (16, 32), CELL, times)

    # Assert
    expected = sheet(1.0).resize((int(16 * times), int(32 * times)), Image.Resampling.NEAREST)
    assert result.size == expected.size
    assert np.abs(np.asarray(result).astype(int) - np.asarray(expected)).max() <= 1


def test_a_cell_without_a_whole_size_is_rounded_to_a_pixel():
    # Act: 2 x 4 pixels at 9/8 and at 11/8
    sizes = [layers.rescale(sheet(1.0), (16, 32), CELL, Fraction(times, 8)).size for times in (9, 11)]

    # Assert
    assert CELL == (8, 4)
    assert sizes == [(18, 5 * 8), (22, 6 * 8)]


def test_the_cells_of_a_declaration_are_found_by_sheet():
    # Arrange: a packed glow, a mount canvas and an aura strip.
    declaration = {"variants": [
        {"sheet": "/static/player/a/glow.png", "cell_width": 37, "cell_height": 39},
        {"clothes": {"1": {"sheet": "/static/mounts/sheets/b.png", "directions": 8,
                           "frame_width": 320, "frame_height": 240}}},
        {"sheet": "/static/player/effects/c.png", "directions": 1, "frame_width": 300, "frame_height": 400},
    ]}

    # Act
    found = layers.cells(declaration)

    # Assert
    assert found == {"player/a/glow.png": (37, 39), "mounts/sheets/b.png": (320, 240)}
