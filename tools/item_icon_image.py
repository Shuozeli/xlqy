#!/usr/bin/env python3
"""Decode frames from XLQY IMG bytes for deterministic PNG output."""

from __future__ import annotations

import hashlib
import struct
from dataclasses import dataclass

from PIL import Image


HEADER = struct.Struct("<4sHHHHHH8H")
OFFSET = struct.Struct("<II")
FRAME_HEADER = struct.Struct("<HHHH")


def _rgb565(value: int) -> tuple[int, int, int]:
    return (
        ((value >> 11) & 0x1F) * 255 // 31,
        ((value >> 5) & 0x3F) * 255 // 63,
        (value & 0x1F) * 255 // 31,
    )


@dataclass(frozen=True)
class DecodedIcon:
    image: Image.Image
    pixel_sha256: str

    @property
    def width(self) -> int:
        return self.image.width

    @property
    def height(self) -> int:
        return self.image.height


def _pixel_sha256(image: Image.Image) -> str:
    rgba = image.convert("RGBA")
    digest = hashlib.sha256()
    digest.update(struct.pack(">II", rgba.width, rgba.height))
    digest.update(rgba.tobytes())
    return digest.hexdigest()


def decode_frame_zero(data: bytes) -> DecodedIcon:
    return decode_frame(data, 0)


def decode_frame(data: bytes, index: int) -> DecodedIcon:
    """Decode frame `index` onto the full IMG canvas."""
    if len(data) < HEADER.size:
        raise ValueError("truncated IMG header")
    fields = HEADER.unpack_from(data)
    magic = fields[0]
    width, height, frame_count, color_count = fields[1], fields[2], fields[5], fields[6]
    if magic not in (b"SPR\0", b"IMG\0"):
        raise ValueError(f"invalid IMG magic: {magic!r}")
    if width == 0 or height == 0 or frame_count == 0:
        raise ValueError("IMG has an empty canvas or no frames")

    position = HEADER.size
    palette: list[tuple[int, int, int]] = []
    if color_count:
        palette_end = position + color_count * 3
        if palette_end > len(data):
            raise ValueError("truncated IMG palette")
        palette = [
            tuple(data[index : index + 3])  # type: ignore[arg-type]
            for index in range(position, palette_end, 3)
        ]
        position = palette_end

    offset_table_end = position + frame_count * OFFSET.size
    if offset_table_end > len(data):
        raise ValueError("truncated IMG frame-offset table")
    if not 0 <= index < frame_count:
        raise ValueError(f"IMG frame {index} outside {frame_count} frames")
    frame_offset, frame_length = OFFSET.unpack_from(
        data, position + index * OFFSET.size
    )
    image_base = offset_table_end
    frame_start = image_base + frame_offset
    frame_end = frame_start + frame_length
    if frame_start + FRAME_HEADER.size > len(data) or frame_end > len(data):
        raise ValueError("truncated IMG frame")
    frame_width, frame_height, offset_x, offset_y = FRAME_HEADER.unpack_from(
        data, frame_start
    )
    if offset_x + frame_width > width or offset_y + frame_height > height:
        raise ValueError("IMG frame lies outside its canvas")

    image = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    pixels = image.load()
    position = frame_start + FRAME_HEADER.size
    is_16bit = color_count == 0
    for row in range(frame_height):
        column = 0
        while column < frame_width:
            if position + 2 > frame_end:
                raise ValueError("truncated IMG RLE run")
            count, alpha = data[position], data[position + 1]
            position += 2
            if count == 0 or column + count > frame_width:
                raise ValueError("invalid IMG RLE run length")
            if alpha == 0:
                column += count
                continue
            bytes_per_pixel = 2 if is_16bit else 1
            run_end = position + count * bytes_per_pixel
            if run_end > frame_end:
                raise ValueError("truncated IMG RLE pixels")
            for _ in range(count):
                if is_16bit:
                    color = _rgb565(struct.unpack_from("<H", data, position)[0])
                    position += 2
                else:
                    palette_index = data[position]
                    position += 1
                    if palette_index >= len(palette):
                        raise ValueError(
                            f"IMG palette index {palette_index} exceeds "
                            f"{len(palette)} entries"
                        )
                    color = palette[palette_index]
                # As the engine draws it: every blade routine copies a run
                # with alpha >= 0xC0 unblended (GmDrawImageAlpha.cpp), and
                # 16-bit images draw any non-zero alpha solid (KmDrawImg16).
                shown = 255 if is_16bit or alpha >= 0xC0 else alpha
                pixels[offset_x + column, offset_y + row] = (*color, shown)
                column += 1
    return DecodedIcon(image=image, pixel_sha256=_pixel_sha256(image))
