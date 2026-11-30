from __future__ import annotations

import importlib.util
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path


GAME_ROOT = Path(__file__).resolve().parents[2]
MODULE_PATH = GAME_ROOT / "tools/item_icon_source.py"

SPEC = importlib.util.spec_from_file_location("item_icon_source", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
SOURCE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = SOURCE
SPEC.loader.exec_module(SOURCE)

BIG_MAGIC = 0x12345678
ZIP_MAGIC = 0x55AA55AA


def independent_fnv1a(raw_path: bytes) -> int:
    value = 0x811C9DC5
    for byte in raw_path:
        if 0x41 <= byte <= 0x5A:
            byte += 0x20
        value = ((value ^ byte) * 0x01000193) & 0xFFFFFFFF
    return value


def compressed_section(raw: bytes) -> bytes:
    packed = zlib.compress(raw)
    return struct.pack("<III", ZIP_MAGIC, len(packed), len(raw)) + packed


def write_synthetic_big(
    path: Path,
    listed_files: list[tuple[bytes, bytes]],
    *,
    corrupt_file_id: bool = False,
) -> None:
    indexed = sorted(
        (
            independent_fnv1a(raw_name),
            raw_name,
            payload,
        )
        for raw_name, payload in listed_files
    )
    archive = bytearray(b"\0" * 16)
    rows: list[tuple[int, int, int, int]] = []
    for ordinal, (file_id, _raw_name, payload) in enumerate(indexed):
        packed = zlib.compress(payload)
        if len(packed) > 0xFFFF:
            raise AssertionError("synthetic payload compressed beyond one BIG block")
        offset = len(archive)
        archive.extend(struct.pack("<H", len(packed)))
        archive.extend(packed)
        if corrupt_file_id and ordinal == 0:
            file_id ^= 1
        rows.append((file_id, offset, len(payload), 1))

    index_offset = len(archive)
    index = b"".join(struct.pack("<IIII", *row) for row in rows)
    archive.extend(compressed_section(index))
    list_offset = len(archive)
    archive.extend(compressed_section(b"\\item\r\n"))
    file_list = (
        b"C:\\xlqy\r\n"
        + b"\r\n".join(raw_name for raw_name, _payload in listed_files)
        + b"\r\n"
    )
    archive.extend(compressed_section(file_list))
    struct.pack_into(
        "<IIII",
        archive,
        0,
        BIG_MAGIC,
        len(rows),
        index_offset,
        list_offset,
    )
    path.write_bytes(archive)


class ItemIconSourceTests(unittest.TestCase):
    def test_filename_list_is_joined_by_file_id_not_position(self) -> None:
        # Arrange
        listed = [
            ("\\Item\\任务\\古卷_2.img".encode(), b"ancient-scroll"),
            ("\\Item\\其他\\礼盒_2.img".encode(), b"gift-box"),
            ("\\Item\\材料\\药材\\莲花_2.img".encode("utf-8"), b"lotus"),
        ]
        self.assertNotEqual(
            [independent_fnv1a(name) for name, _payload in listed],
            sorted(independent_fnv1a(name) for name, _payload in listed),
        )
        with tempfile.TemporaryDirectory() as temporary:
            archive_path = Path(temporary) / "item.big"
            write_synthetic_big(archive_path, listed)

            # Act
            archive = SOURCE.read_big_archive(archive_path, "item")

            # Assert
            for raw_name, expected_payload in listed:
                key = SOURCE.normalize_virtual_path(raw_name.decode("utf-8"))
                self.assertEqual(archive.by_path[key].read_bytes(), expected_payload)

    def test_filename_and_index_ids_must_form_an_exact_bijection(self) -> None:
        # Arrange
        with tempfile.TemporaryDirectory() as temporary:
            archive_path = Path(temporary) / "item.big"
            write_synthetic_big(
                archive_path,
                [(b"\\Item\\Other\\One_2.img", b"one")],
                corrupt_file_id=True,
            )

            # Act / Assert
            with self.assertRaisesRegex(ValueError, "filename/FileId bijection"):
                SOURCE.read_big_archive(archive_path, "item")

    def test_later_patch_archive_wins_and_collision_is_recorded(self) -> None:
        # Arrange
        shared = b"\\Item\\Other\\Shared_2.img"
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            base_path = root / "item.big"
            patch_path = root / "item2.big"
            write_synthetic_big(base_path, [(shared, b"base")])
            write_synthetic_big(patch_path, [(shared, b"patch")])
            base = SOURCE.read_big_archive(base_path, "item")
            patch = SOURCE.read_big_archive(patch_path, "item2")

            # Act
            overlay = SOURCE.build_overlay([base, patch])

            # Assert
            key = SOURCE.normalize_virtual_path(shared.decode())
            self.assertEqual(overlay.by_path[key].archive, "item2")
            self.assertEqual(overlay.by_path[key].read_bytes(), b"patch")
            self.assertEqual(len(overlay.collisions), 1)
            self.assertTrue(overlay.collisions[0].content_changed)


if __name__ == "__main__":
    unittest.main()
