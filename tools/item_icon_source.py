#!/usr/bin/env python3
"""Strict reader for the item BIG archives used by the icon pipeline.

The embedded filename list is not parallel to the sorted BIG index.  Item
archives are joined by their verified UTF-8, ASCII-case-folded FNV-1a FileIds.
Any archive that cannot prove an exact filename/FileId bijection is rejected.
"""

from __future__ import annotations

import hashlib
import struct
import zlib
from dataclasses import dataclass
from pathlib import Path


BIG_MAGIC = 0x12345678
ZIP_MAGIC = 0x55AA55AA
BLOCK_SIZE = 0x10000


def sha256_bytes(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def normalize_virtual_path(value: str) -> str:
    return "/" + value.replace("\\", "/").strip("/").casefold()


def fnv1a_file_id(raw_path: bytes) -> int:
    value = 0x811C9DC5
    for byte in raw_path:
        if 0x41 <= byte <= 0x5A:
            byte += 0x20
        value = ((value ^ byte) * 0x01000193) & 0xFFFFFFFF
    return value


def _read_section(data: bytes, offset: int) -> tuple[bytes, int]:
    if offset < 0 or offset + 12 > len(data):
        raise ValueError("truncated BIG compressed-section header")
    magic, packed_length, data_length = struct.unpack_from("<III", data, offset)
    if magic != ZIP_MAGIC:
        raise ValueError(f"invalid BIG section magic 0x{magic:08x}")
    packed_start = offset + 12
    packed_end = packed_start + packed_length
    if packed_end > len(data):
        raise ValueError("truncated BIG compressed section")
    decoded = zlib.decompress(data[packed_start:packed_end])
    if len(decoded) != data_length:
        raise ValueError("BIG section decoded length mismatch")
    return decoded, packed_end


@dataclass(frozen=True)
class BigEntry:
    archive: str
    virtual_path: str
    raw_path: bytes
    file_id: int
    index_ordinal: int
    offset: int
    length: int
    block_count: int
    _archive_data: bytes

    def read_bytes(self) -> bytes:
        position = self.offset
        table_bytes = self.block_count * 2
        if position < 0 or position + table_bytes > len(self._archive_data):
            raise ValueError(f"truncated BIG block table for {self.virtual_path}")
        sizes = struct.unpack_from(
            f"<{self.block_count}H", self._archive_data, position
        )
        position += table_bytes
        remaining = self.length
        result = bytearray()
        for packed_size in sizes:
            take = min(BLOCK_SIZE, remaining)
            disk_size = BLOCK_SIZE if packed_size == 0 else packed_size
            end = position + disk_size
            if end > len(self._archive_data):
                raise ValueError(f"truncated BIG payload for {self.virtual_path}")
            packed = self._archive_data[position:end]
            position = end
            decoded = packed if packed_size == 0 else zlib.decompress(packed)
            if len(decoded) < take:
                raise ValueError(f"short BIG block for {self.virtual_path}")
            result.extend(decoded[:take])
            remaining -= take
        if remaining != 0:
            raise ValueError(f"insufficient BIG blocks for {self.virtual_path}")
        return bytes(result)

    def read_prefix(self, size: int) -> bytes:
        """Decode only the first block, for fixed-size file headers."""
        if size > min(BLOCK_SIZE, self.length):
            raise ValueError(f"header larger than first block of {self.virtual_path}")
        if self.block_count < 1:
            raise ValueError(f"no BIG blocks for {self.virtual_path}")
        position = self.offset + self.block_count * 2
        (packed_size,) = struct.unpack_from("<H", self._archive_data, self.offset)
        disk_size = BLOCK_SIZE if packed_size == 0 else packed_size
        packed = self._archive_data[position : position + disk_size]
        decoded = packed if packed_size == 0 else zlib.decompress(packed)
        if len(decoded) < size:
            raise ValueError(f"short BIG header block for {self.virtual_path}")
        return decoded[:size]

    def payload_sha256(self) -> str:
        return sha256_bytes(self.read_bytes())


@dataclass(frozen=True)
class BigArchive:
    name: str
    path: Path
    sha256: str
    filename_list_sha256: str
    entries: tuple[BigEntry, ...]
    by_path: dict[str, BigEntry]


@dataclass(frozen=True)
class OverlayCollision:
    virtual_path: str
    shadowed_archive: str
    shadowed_file_id: int
    shadowed_sha256: str
    winner_archive: str
    winner_file_id: int
    winner_sha256: str
    content_changed: bool


@dataclass(frozen=True)
class ItemOverlay:
    by_path: dict[str, BigEntry]
    collisions: tuple[OverlayCollision, ...]


def read_big_archive(path: Path, archive_name: str | None = None) -> BigArchive:
    data = path.read_bytes()
    if len(data) < 16:
        raise ValueError(f"truncated BIG header: {path}")
    magic, file_count, index_offset, list_offset = struct.unpack_from("<IIII", data)
    if magic != BIG_MAGIC:
        raise ValueError(f"invalid BIG header magic: {path}")

    index, _ = _read_section(data, index_offset)
    if len(index) != file_count * 16:
        raise ValueError(f"invalid BIG index length: {path}")
    rows = [
        struct.unpack_from("<IIII", index, ordinal * 16)
        for ordinal in range(file_count)
    ]
    index_ids = [row[0] for row in rows]
    if index_ids != sorted(index_ids) or len(set(index_ids)) != file_count:
        raise ValueError(f"BIG FileIds are not uniquely sorted: {path}")

    _directory_list, next_offset = _read_section(data, list_offset)
    filename_list, _ = _read_section(data, next_offset)
    lines = [
        line for line in filename_list.replace(b"\r\n", b"\n").split(b"\n") if line
    ]
    raw_names = lines[1:]
    if len(raw_names) != file_count:
        raise ValueError(f"BIG filename count mismatch: {path}")
    try:
        names = [raw.decode("utf-8") for raw in raw_names]
    except UnicodeDecodeError as error:
        raise ValueError(f"item BIG filename list is not UTF-8: {path}") from error

    named_ids = [fnv1a_file_id(raw) for raw in raw_names]
    if len(set(named_ids)) != file_count or set(named_ids) != set(index_ids):
        raise ValueError(f"item BIG filename/FileId bijection failed: {path}")
    indexed = {row[0]: (ordinal, row) for ordinal, row in enumerate(rows)}
    name = archive_name or path.stem
    entries: list[BigEntry] = []
    by_path: dict[str, BigEntry] = {}
    for raw_path, decoded_path, file_id in zip(raw_names, names, named_ids):
        ordinal, (_file_id, offset, length, blocks) = indexed[file_id]
        virtual_path = normalize_virtual_path(decoded_path)
        if virtual_path in by_path:
            raise ValueError(f"duplicate normalized BIG path: {virtual_path}")
        entry = BigEntry(
            archive=name,
            virtual_path=virtual_path,
            raw_path=raw_path,
            file_id=file_id,
            index_ordinal=ordinal,
            offset=offset,
            length=length,
            block_count=blocks,
            _archive_data=data,
        )
        entries.append(entry)
        by_path[virtual_path] = entry
    return BigArchive(
        name=name,
        path=path,
        sha256=sha256_bytes(data),
        filename_list_sha256=sha256_bytes(filename_list),
        entries=tuple(entries),
        by_path=by_path,
    )


def build_overlay(archives_low_to_high: list[BigArchive]) -> ItemOverlay:
    selected: dict[str, BigEntry] = {}
    collisions: list[OverlayCollision] = []
    for archive in archives_low_to_high:
        for virtual_path in sorted(archive.by_path):
            winner = archive.by_path[virtual_path]
            shadowed = selected.get(virtual_path)
            if shadowed is not None:
                shadowed_sha = shadowed.payload_sha256()
                winner_sha = winner.payload_sha256()
                collisions.append(
                    OverlayCollision(
                        virtual_path=virtual_path,
                        shadowed_archive=shadowed.archive,
                        shadowed_file_id=shadowed.file_id,
                        shadowed_sha256=shadowed_sha,
                        winner_archive=winner.archive,
                        winner_file_id=winner.file_id,
                        winner_sha256=winner_sha,
                        content_changed=shadowed_sha != winner_sha,
                    )
                )
            selected[virtual_path] = winner
    return ItemOverlay(by_path=selected, collisions=tuple(collisions))


def item_archive_order(config_path: Path) -> list[str]:
    section = ""
    base: list[str] = []
    patches: list[str] = []
    for raw_line in config_path.read_bytes().replace(b"\r\n", b"\n").split(b"\n"):
        line = raw_line.strip()
        if not line or line.startswith((b";", b"#")):
            continue
        if line.startswith(b"[") and line.endswith(b"]"):
            section = line[1:-1].decode("ascii").casefold()
            continue
        if b"=" not in line or section not in {"file", "patch"}:
            continue
        value = line.split(b"=", 1)[1].strip().decode("ascii")
        stem = Path(value).stem.casefold()
        if stem == "item" and section == "file":
            base.append(stem)
        elif stem.startswith("item") and section == "patch":
            patches.append(stem)
    order = base + patches
    if order != ["item", "item2", "item3", "item4"]:
        raise ValueError(f"unexpected item archive order in {config_path}: {order}")
    return order
