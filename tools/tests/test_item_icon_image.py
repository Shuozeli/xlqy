from __future__ import annotations

import importlib.util
import struct
import sys
import unittest
from pathlib import Path


GAME_ROOT = Path(__file__).resolve().parents[2]
MODULE_PATH = GAME_ROOT / "tools/item_icon_image.py"
SPEC = importlib.util.spec_from_file_location("item_icon_image", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
IMAGE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = IMAGE
SPEC.loader.exec_module(IMAGE)


def one_pixel_img() -> bytes:
    frame = struct.pack("<HHHH", 1, 1, 0, 0) + bytes((1, 255, 0))
    return (
        struct.pack(
            "<4sHHHHHH8H",
            b"IMG\0",
            1,
            1,
            0,
            0,
            1,
            1,
            *([0] * 8),
        )
        + bytes((255, 0, 0))
        + struct.pack("<II", 0, len(frame))
        + frame
    )


class ItemIconImageTests(unittest.TestCase):
    def test_decodes_frame_zero_from_bytes(self) -> None:
        # Arrange
        source = one_pixel_img()

        # Act
        decoded = IMAGE.decode_frame_zero(source)

        # Assert
        self.assertEqual(decoded.image.size, (1, 1))
        self.assertEqual(decoded.image.getpixel((0, 0)), (255, 0, 0, 255))
        self.assertEqual(len(decoded.pixel_sha256), 64)

    def test_rejects_truncated_frame_pixels(self) -> None:
        # Arrange
        source = one_pixel_img()[:-1]

        # Act / Assert
        with self.assertRaisesRegex(ValueError, "truncated IMG frame"):
            IMAGE.decode_frame_zero(source)

    def test_rejects_palette_indices_outside_the_declared_palette(self) -> None:
        # Arrange
        source = one_pixel_img()[:-1] + bytes((1,))

        # Act / Assert
        with self.assertRaisesRegex(ValueError, "palette index 1 exceeds 1"):
            IMAGE.decode_frame_zero(source)


if __name__ == "__main__":
    unittest.main()
