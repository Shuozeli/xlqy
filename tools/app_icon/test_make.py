"""Tests with a drawn stand-in: the real picture is not in the repository."""

import pathlib
import struct
import sys

import numpy as np
import pytest
from PIL import Image, ImageDraw

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import make  # noqa: E402

PAINT, FRAME_WHITE = (200, 90, 150), (255, 255, 255)


@pytest.fixture
def picture() -> Image.Image:
    image = Image.new("RGB", (make.SIDE, make.SIDE), PAINT)
    draw = ImageDraw.Draw(image)
    draw.rectangle((24, 24, 999, 999), outline=FRAME_WHITE, width=22)
    draw.rectangle((300, 200, 700, 800), fill=(0, 0, 0), outline=FRAME_WHITE, width=30)
    return image


def test_the_frame_is_gone_and_the_paint_goes_on(picture):
    # Act
    wide = np.asarray(make.without_frame(picture)).astype(int)

    # Assert
    rows = wide[[make.BORDER - 200, make.BORDER + 35, make.BORDER + make.SIDE + 200]]
    assert np.abs(rows - PAINT).max() < 12
    assert wide[make.BORDER + 500, make.BORDER + 500].max() < 5


def test_android_masks_keep_the_letters(picture, tmp_path):
    # Act
    make.write_android(make.without_frame(picture), tmp_path)

    # Assert
    layer = Image.open(tmp_path / "res/mipmap-xxxhdpi/ic_launcher_fg.webp").convert("L")
    assert layer.size == (432, 432)
    y, x = np.where(np.asarray(layer) < 30)
    units = np.hypot(x - 215.5, y - 215.5) * make.CANVAS / 432
    assert units.max() <= make.SAFE


def test_the_smallest_sizes_show_the_same_letters_on_one_colour(picture):
    # Act
    small = np.asarray(make.letters_only(picture))

    # Assert
    assert {tuple(int(v) for v in colour) for colour in np.unique(small.reshape(-1, 3), axis=0)} == {
        (0, 0, 0),
        (255, 255, 255),
        make.GROUND,
    }
    y, x = np.where(small.max(2) == 0)
    left, top, *_ = make.CLOSE
    assert abs(x.min() + left - 329) < 5 and abs(x.max() + left - 671) < 5
    assert abs(y.min() + top - 229) < 5 and abs(y.max() + top - 771) < 5


def test_the_windows_icon_holds_every_size_in_order():
    # Arrange
    pictures = [Image.new("RGB", (size, size), PAINT) for size in make.WINDOWS]

    # Act
    data = make.ico(pictures)

    # Assert
    count = struct.unpack("<HHH", data[:6])[2]
    entries = [struct.unpack("<BBBBHHII", data[6 + 16 * i : 22 + 16 * i]) for i in range(count)]
    assert [entry[0] or 256 for entry in entries] == list(make.WINDOWS)
    assert all(data[at : at + 4] == b"\x89PNG" for *_, at in entries)
    assert entries[-1][-1] + entries[-1][-2] == len(data)


def test_a_picture_of_another_size_is_refused(tmp_path):
    # Arrange
    Image.new("RGB", (400, 400)).save(tmp_path / "small.png")

    # Act / Assert
    with pytest.raises(SystemExit, match="400x400"):
        make.make(tmp_path / "small.png", tmp_path / "out")
