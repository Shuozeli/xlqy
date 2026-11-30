#!/usr/bin/env python3
"""Rebuild source-proven XLQY single-player expression sprite sheets.

The selected client resolves ActionMenu rows through char.big and renders one
whole-body IMG plus its gender shadow from hero3/hero9.  This tool keeps that
identity chain intact instead of inferring action ids from filenames.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import struct
import sys
from dataclasses import dataclass
from pathlib import Path

from item_icon_source import BigArchive, BigEntry, read_big_archive
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ACTION_LABELS = {
    20: "抱拳",
    21: "跪拜",
    22: "睡觉",
    23: "吹笛子",
    24: "吹萧",
    25: "弹琴",
    26: "坐椅子",
    27: "打伞",
    28: "提灯笼",
}
VARIANTS = {
    "warrior-male": ("武士", "男"),
    "warrior-female": ("武士", "女"),
    "mage-male": ("法师", "男"),
    "mage-female": ("法师", "女"),
    "taoist-male": ("道士", "男"),
    "taoist-female": ("道士", "女"),
}
EXPECTED_ARCHIVES = {
    "char": "3ba31261b71ebfbc97f561a774b9e312073312fb40d3290b794cd71e18b41ba6",
    "hero3": "c0bc46e82a1f0fd379de387b2d3bc5acf821cd0fd31e2e799cf867aa331d8a03",
    "hero9": "4bb8f5c3073ffc3f503021b5200093fa5a14aa405f7e649f6b3cd6c5f8b34784",
}
INI_PATHS = {
    profession: f"/char/主角/动作/{profession}/动作.ini"
    for profession in ("武士", "法师", "道士")
}
HEADER = struct.Struct("<4sHHHHHH8H")
OFFSET = struct.Struct("<II")
FRAME_HEADER = struct.Struct("<HHHH")


@dataclass(frozen=True)
class DecodedImg:
    width: int
    height: int
    center_x: int
    center_y: int
    frames: tuple[Image.Image, ...]
    geometry: tuple[tuple[int, int, int, int], ...]


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def parse_action_ini(raw: bytes) -> tuple[dict[str, int], dict[str, int]]:
    """Read the first two ActionMenu tables without trusting mojibake labels."""
    sections: list[dict[str, int]] = []
    current: dict[str, int] | None = None
    for raw_line in raw.replace(b"\r\n", b"\n").split(b"\n"):
        line = raw_line.strip()
        if line.startswith(b"[") and line.endswith(b"]"):
            current = {}
            sections.append(current)
        elif current is not None and b"=" in line:
            key, value = line.split(b"=", 1)
            if key.isdigit() and value.isdigit():
                current[key.decode("ascii")] = int(value)
        if len(sections) > 2:
            break
    if len(sections) < 2:
        raise ValueError("动作.ini does not contain two leading action tables")
    single, double = sections[:2]
    if single != {str(index): 20 + index for index in range(9)}:
        raise ValueError(f"unexpected 单人 table: {single}")
    if double != {str(index): 10 + index for index in range(10)}:
        raise ValueError(f"unexpected 双人 table: {double}")
    return single, double


def _rgb565(value: int) -> tuple[int, int, int]:
    return (
        ((value >> 11) & 0x1F) * 255 // 31,
        ((value >> 5) & 0x3F) * 255 // 63,
        (value & 0x1F) * 255 // 31,
    )


def decode_img(raw: bytes) -> DecodedImg:
    if len(raw) < HEADER.size:
        raise ValueError("truncated IMG header")
    fields = HEADER.unpack_from(raw)
    magic = fields[0]
    width, height = fields[1], fields[2]
    center_x, center_y = fields[3], fields[4]
    frame_count, color_count = fields[5], fields[6]
    if magic not in (b"SPR\0", b"IMG\0") or not width or not height or not frame_count:
        raise ValueError("invalid IMG header")
    position = HEADER.size
    palette: list[tuple[int, int, int]] = []
    if color_count:
        palette_end = position + color_count * 3
        if palette_end > len(raw):
            raise ValueError("truncated IMG palette")
        palette = [
            tuple(raw[index : index + 3]) for index in range(position, palette_end, 3)
        ]  # type: ignore[list-item]
        position = palette_end
    table_end = position + frame_count * OFFSET.size
    if table_end > len(raw):
        raise ValueError("truncated IMG offset table")
    offsets = [
        OFFSET.unpack_from(raw, position + index * OFFSET.size)
        for index in range(frame_count)
    ]
    decoded: list[Image.Image] = []
    geometry: list[tuple[int, int, int, int]] = []
    for frame_offset, frame_length in offsets:
        frame_start = table_end + frame_offset
        frame_end = frame_start + frame_length
        if frame_start + FRAME_HEADER.size > len(raw) or frame_end > len(raw):
            raise ValueError("truncated IMG frame")
        frame_width, frame_height, offset_x, offset_y = FRAME_HEADER.unpack_from(
            raw, frame_start
        )
        if offset_x + frame_width > width or offset_y + frame_height > height:
            raise ValueError("IMG frame lies outside its canvas")
        image = Image.new("RGBA", (width, height), (0, 0, 0, 0))
        pixels = image.load()
        cursor = frame_start + FRAME_HEADER.size
        for row in range(frame_height):
            column = 0
            while column < frame_width:
                if cursor + 2 > frame_end:
                    raise ValueError("truncated IMG RLE run")
                count, alpha = raw[cursor], raw[cursor + 1]
                cursor += 2
                if count == 0 or column + count > frame_width:
                    raise ValueError("invalid IMG RLE run")
                if alpha == 0:
                    column += count
                    continue
                bytes_per_pixel = 2 if color_count == 0 else 1
                if cursor + count * bytes_per_pixel > frame_end:
                    raise ValueError("truncated IMG RLE pixels")
                for _ in range(count):
                    if color_count == 0:
                        color = _rgb565(struct.unpack_from("<H", raw, cursor)[0])
                        cursor += 2
                    else:
                        palette_index = raw[cursor]
                        cursor += 1
                        if palette_index >= len(palette):
                            raise ValueError("IMG palette index out of bounds")
                        color = palette[palette_index]
                    pixels[offset_x + column, offset_y + row] = (*color, alpha)
                    column += 1
        decoded.append(image)
        geometry.append((frame_width, frame_height, offset_x, offset_y))
    return DecodedImg(
        width, height, center_x, center_y, tuple(decoded), tuple(geometry)
    )


def sheet_png(decoded: DecodedImg) -> tuple[bytes, int, int]:
    cell_width = max(frame[0] for frame in decoded.geometry)
    cell_height = max(frame[1] for frame in decoded.geometry)
    sheet = Image.new(
        "RGBA", (cell_width, cell_height * len(decoded.frames)), (0, 0, 0, 0)
    )
    for index, (image, (width, height, offset_x, offset_y)) in enumerate(
        zip(decoded.frames, decoded.geometry)
    ):
        sheet.alpha_composite(
            image.crop((offset_x, offset_y, offset_x + width, offset_y + height)),
            (0, index * cell_height),
        )
    output = io.BytesIO()
    sheet.save(output, format="PNG", compress_level=9)
    return output.getvalue(), cell_width, cell_height


def find_entry(archives: tuple[BigArchive, ...], virtual_path: str) -> BigEntry:
    for archive in reversed(archives):
        if entry := archive.by_path.get(virtual_path.casefold()):
            return entry
    raise ValueError(f"missing source entry {virtual_path}")


def layer(
    entry: BigEntry, output_path: Path, public_path: str, check: bool
) -> dict[str, object]:
    raw = entry.read_bytes()
    decoded = decode_img(raw)
    if len(decoded.frames) != 8 or (decoded.width, decoded.height) != (320, 240):
        raise ValueError(f"unexpected source geometry for {entry.virtual_path}")
    png, cell_width, cell_height = sheet_png(decoded)
    if check:
        if not output_path.is_file() or output_path.read_bytes() != png:
            raise ValueError(f"generated sheet drift: {output_path}")
    else:
        output_path.parent.mkdir(parents=True, exist_ok=True)
        output_path.write_bytes(png)
    return {
        "sheet": public_path,
        "sheet_sha256": sha256(png),
        "frames_per_direction": 1,
        "sheet_width": cell_width,
        "sheet_height": cell_height * 8,
        "cell_width": cell_width,
        "cell_height": cell_height,
        "canvas_width": decoded.width,
        "canvas_height": decoded.height,
        "center_x": decoded.center_x,
        "center_y": decoded.center_y,
        "source": f"big://{entry.archive}{entry.virtual_path}",
        "source_archive_sha256": EXPECTED_ARCHIVES[entry.archive],
        "source_bytes": len(raw),
        "source_sha256": sha256(raw),
        "source_frame_count": len(decoded.frames),
        "ignored_tail_frames": 0,
        "frames": [list(frame) for frame in decoded.geometry],
    }


def load_archives(source_root: Path) -> tuple[BigArchive, BigArchive, BigArchive]:
    archives = tuple(
        read_big_archive(source_root / f"{name}.big", name)
        for name in ("char", "hero3", "hero9")
    )
    for archive in archives:
        if archive.sha256 != EXPECTED_ARCHIVES[archive.name]:
            raise ValueError(f"unexpected {archive.name}.big sha256 {archive.sha256}")
    return archives  # type: ignore[return-value]


def source_contract(char: BigArchive) -> dict[str, object]:
    professions: dict[str, object] = {}
    for profession, source_path in INI_PATHS.items():
        entry = char.by_path[source_path.casefold()]
        single, double = parse_action_ini(entry.read_bytes())
        professions[profession] = {
            "source_path": f"big://char{entry.virtual_path}",
            "source_sha256": entry.payload_sha256(),
            "tables": {"单人": single, "双人": double},
        }
    return {
        "schema_version": 2,
        "source_archive": "char.big",
        "source_archive_sha256": char.sha256,
        "source_client": "GameClient/Src/ActionMenu.cpp:86-99",
        "profession_variants_available": ["武士", "法师", "道士"],
        "professions": professions,
    }


def rebuild(source_root: Path, check: bool) -> None:
    char, hero3, hero9 = load_archives(source_root)
    manifest_path = ROOT / "assets/player/manifest.json"
    manifest = json.loads(manifest_path.read_text())
    source_archives = (hero3, hero9)
    for variant, (profession, gender) in VARIANTS.items():
        actions = manifest["variants"][variant]["actions"]
        for action_id, label in ACTION_LABELS.items():
            equipment: dict[str, object] = {}
            for cloth in range(1, 12):
                source = find_entry(
                    source_archives,
                    f"/hero/生活/{profession}/{gender}/{cloth:03}/{action_id:03}.img",
                )
                filename = f"emote-{action_id}-clothes-{cloth:03}.png"
                equipment[str(cloth)] = layer(
                    source,
                    ROOT / "assets/player" / variant / filename,
                    f"/static/player/{variant}/{filename}",
                    check,
                )
            shadow_source = find_entry(
                source_archives, f"/hero/生活/影子/{gender}/{action_id:03}.img"
            )
            shadow_name = f"emote-{action_id}-shadow.png"
            shadow = layer(
                shadow_source,
                ROOT / "assets/player" / variant / shadow_name,
                f"/static/player/{variant}/{shadow_name}",
                check,
            )
            actions[label] = {
                "source_action_id": action_id,
                "source_behavior": "persistent-until-cancelled",
                "frame_count": 8,
                "frames_per_direction": 1,
                "interval": 2,
                "frame_ms": 160,
                "layer_orders": [["shadow", "clothes"] for _ in range(8)],
                "layers": {"shadow": shadow, "clothes": equipment["1"]},
                "equipment_layers": {"clothes": equipment},
            }
    expected_contract = source_contract(char)
    appearance_path = ROOT / "assets/data/appearance-actions.json"
    if check:
        current = json.loads(manifest_path.read_text())
        for variant in VARIANTS:
            for label in ACTION_LABELS.values():
                if (
                    current["variants"][variant]["actions"].get(label)
                    != manifest["variants"][variant]["actions"][label]
                ):
                    raise ValueError(f"player manifest drift: {variant}/{label}")
        if json.loads(appearance_path.read_text()) != expected_contract:
            raise ValueError("appearance action source contract drift")
    else:
        manifest_path.write_text(
            json.dumps(manifest, ensure_ascii=False, indent=2) + "\n"
        )
        appearance_path.write_text(
            json.dumps(expected_contract, ensure_ascii=False, indent=2) + "\n"
        )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rebuild(args.source_root, args.check)
    print(
        "player appearance source assets verified"
        if args.check
        else "player appearance source assets rebuilt"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
