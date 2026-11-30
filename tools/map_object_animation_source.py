#!/usr/bin/env python3
"""Offline declaration of source map-object animation for the map compiler.

The original client keeps every `.obj` row of a map in one `KmObjList`
(`blade2/src/KmObjList.cpp` `Load`): `图像` names a multi-frame `.img`,
`间隔` is `KmObj::m_Interval`, and `类型` 101 is a ground (`STATE_TILE`)
object.  `KmObjList::Activate` advances objects whose `.img` has more than one
frame.  This tool reads those rows and `.img` frame counts from the original BIG
archives (later `xlqy2.ini` entries, `[Patch]` after `[File]`, win) and writes
an offline JSON build input for:

    xlqy-map-compiler --enrich-animation <assets> <declaration.json>

The declaration is never served; production maps remain FlatBuffers.
"""

from __future__ import annotations

import argparse
import json
import re
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from item_icon_source import BigEntry, read_big_archive  # noqa: E402

FORMAT = "xlqy-map-object-animation-source"
VERSION = 1
# Archives use "IMG\0"; the engine header comment names "SPR\0".
IMG_MAGICS = (b"IMG\0", b"SPR\0")
IMG_HEADER = 16  # Id[4] Width Height CenterX CenterY Frames Colors (WORDs)


def archive_order(ini: bytes) -> list[str]:
    """`xlqy2.ini` `[File]` then `[Patch]` archives, each by numeric key."""
    sections: dict[str, list[tuple[int, str]]] = {"file": [], "patch": []}
    section = ""
    for raw in ini.replace(b"\r\n", b"\n").split(b"\n"):
        line = raw.strip()
        if line.startswith(b"[") and line.endswith(b"]"):
            section = line[1:-1].decode("ascii", "replace").casefold()
            continue
        if section not in sections or b"=" not in line:
            continue
        key, value = (part.strip() for part in line.split(b"=", 1))
        if not key.isdigit():
            continue
        name = value.decode("ascii")
        if not name.casefold().endswith(".big"):
            continue  # `[Patch]` also lists patched executables.
        sections[section].append((int(key), name[:-4]))
    order = [name for _, name in sorted(sections["file"])]
    order += [name for _, name in sorted(sections["patch"])]
    if not order or len(set(order)) != len(order):
        raise ValueError(f"invalid archive order {order}")
    return order


def parse_obj(text: str) -> list[dict[str, str]]:
    """INI sections `[0]`, `[1]`, ... in the order `KmObjList::Load` reads."""
    sections: dict[int, dict[str, str]] = {}
    current: dict[str, str] | None = None
    for line in text.splitlines():
        line = line.strip()
        header = re.fullmatch(r"\[(\d+)\]", line)
        if header:
            current = sections.setdefault(int(header.group(1)), {})
            continue
        if current is not None and "=" in line:
            key, value = line.split("=", 1)
            current[key.strip()] = value.strip()
    rows = []
    # `Load` stops at the first missing section number.
    index = 0
    while index in sections:
        rows.append(sections[index])
        index += 1
    return rows


def source_int(row: dict[str, str], key: str) -> int:
    """`KmIniFile::GetInt(section, key, 0)`."""
    value = row.get(key, "")
    return int(value) if re.fullmatch(r"-?\d+", value) else 0


def sprite_of(image: str) -> str | None:
    """`\\image\\a\\b.img` -> exported `/png/source/image/a/b_f000.png`."""
    path = image.replace("\\", "/").strip("/")
    if not path.casefold().endswith(".img"):
        return None
    return f"/png/source/{path[:-4]}_f000.png"


def img_frames(header: bytes) -> int:
    if len(header) < IMG_HEADER or header[:4] not in IMG_MAGICS:
        raise ValueError("invalid .img header")
    return struct.unpack_from("<H", header, 12)[0]


def asset_file(assets: Path, sprite: str) -> Path:
    """Same layout as the client's `static_image_url`."""
    relative = sprite.lstrip("/")
    for prefix, directory in (("png/source/image/", "img"), ("png/source/tile/", "tiles")):
        if relative.startswith(prefix):
            return assets / directory / relative[len(prefix) :]
    return assets / relative


def frame_sprite(sprite: str, frame: int) -> str:
    return f"{sprite[: -len('_f000.png')]}_f{frame:03d}.png"


def export_frames(
    assets: Path,
    sprite: str,
    frames: int,
    entry: BigEntry,
    report: dict[str, list[str]],
    write: bool,
) -> None:
    """Write missing `_fNNN.png` frames decoded exactly like existing ones.

    Existing files are never rewritten (some art is regenerated). A sprite
    whose exported frame 0 is not the raw source decode is left untouched so
    the map compiler fails closed instead of mixing art sources.
    """
    from item_icon_image import decode_frame

    missing = [n for n in range(frames) if not asset_file(assets, frame_sprite(sprite, n)).is_file()]
    if not missing:
        return
    data = entry.read_bytes()
    first = asset_file(assets, frame_sprite(sprite, 0))
    if first.is_file():
        from PIL import Image

        with Image.open(first) as existing:
            if existing.convert("RGBA").tobytes() != decode_frame(data, 0).image.tobytes():
                report["frame_zero_mismatch"].append(sprite)
                return
    if not write:
        report["missing"].append(sprite)
        return
    for frame in missing:
        destination = asset_file(assets, frame_sprite(sprite, frame))
        destination.parent.mkdir(parents=True, exist_ok=True)
        temporary = destination.with_suffix(".png.tmp")
        decode_frame(data, frame).image.save(temporary, "PNG")
        temporary.replace(destination)
        report["exported"].append(frame_sprite(sprite, frame))


def object_rows(rows: list[dict[str, str]]) -> list[list[object]]:
    result = []
    for row in rows:
        sprite = sprite_of(row.get("图像", ""))
        if sprite is None:
            continue
        result.append(
            [
                sprite,
                source_int(row, "X"),
                source_int(row, "Y"),
                min(source_int(row, "类型"), 101),
                source_int(row, "间隔"),
            ]
        )
    return result


def shadowed_rows(winner: list[list[object]], lower: list[list[list[object]]]) -> list[list[object]]:
    """Rows only lower-priority copies of a `.obj` declare (multiset difference)."""
    remaining: dict[tuple, int] = {}
    for row in winner:
        remaining[tuple(row)] = remaining.get(tuple(row), 0) + 1
    result = []
    for rows in lower:
        seen = dict(remaining)
        for row in rows:
            key = tuple(row)
            if seen.get(key, 0) > 0:
                seen[key] -= 1
            else:
                result.append(row)
    return result


def build(
    root: Path, assets: Path, report: dict[str, list[str]], write: bool = False
) -> dict[str, object]:
    order = archive_order((root / "xlqy2.ini").read_bytes())
    archives = []
    # Every copy of each `.obj`, lowest priority first (`KmBigList::Find`
    # searches `[Patch]` before `[File]`, and each list newest-first).
    obj_entries: dict[str, list[BigEntry]] = {}
    for name in order:
        if not name.casefold().startswith("map"):
            continue
        archive = read_big_archive(root / f"{name}.big", name)
        archives.append({"name": name, "sha256": archive.sha256})
        for path, entry in archive.by_path.items():
            if path.endswith(".obj"):
                obj_entries.setdefault(path, []).append(entry)

    maps: dict[str, dict[str, object]] = {}
    wanted: dict[str, str] = {}
    for path in sorted(obj_entries):
        stem = path.rsplit("/", 1)[-1][:-4]
        if stem in maps:
            raise ValueError(f"two .obj files declare map {stem}")
        copies = [
            object_rows(parse_obj(entry.read_bytes().decode("utf-8")))
            for entry in obj_entries[path]
        ]
        rows = copies[-1]
        shadowed = shadowed_rows(rows, copies[:-1])
        maps[stem] = {
            "source": f"{obj_entries[path][-1].archive}:{path}",
            "objects": rows,
            "shadowed_objects": shadowed,
        }
        for sprite, *_ in rows + shadowed:
            image = "/" + sprite[len("/png/source/") : -len("_f000.png")] + ".img"
            wanted[image.casefold()] = sprite

    images: dict[str, int] = {}
    winners: dict[str, str] = {}  # .img path -> archive whose copy wins
    image_archives = [
        name
        for name in order
        if not name.casefold().startswith("map") and (root / f"{name}.big").is_file()
    ]
    for name in image_archives:
        archive = read_big_archive(root / f"{name}.big", name)
        found = [key for key in wanted if key in archive.by_path]
        if found:
            archives.append({"name": name, "sha256": archive.sha256})
        for key in found:
            images[wanted[key]] = img_frames(archive.by_path[key].read_prefix(IMG_HEADER))
            winners[key] = name
        del archive
    # Second pass: decode only the winning copy of each animated image.
    for name in image_archives:
        keys = [k for k, w in winners.items() if w == name and images[wanted[k]] > 1]
        if not keys:
            continue
        archive = read_big_archive(root / f"{name}.big", name)
        for key in keys:
            sprite = wanted[key]
            export_frames(
                assets, sprite, images[sprite], archive.by_path[key], report, write
            )
        del archive
    return {
        "format": FORMAT,
        "schema_version": VERSION,
        "archives": archives,
        "images": dict(sorted(images.items())),
        # Shipped frame 0 is not the source decode (replaced art): exporting
        # source frames 1..N next to it would mix art, so these stay static.
        "static_sprites": sorted(set(report["frame_zero_mismatch"])),
        "maps": dict(sorted(maps.items())),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("source_root", type=Path, help="original client directory")
    parser.add_argument("output", type=Path, help="offline declaration JSON")
    parser.add_argument("assets", type=Path, help="xlqy-game assets directory")
    parser.add_argument(
        "--export-frames",
        action="store_true",
        help="write missing animated object frames into the assets tree",
    )
    args = parser.parse_args()
    report: dict[str, list[str]] = {"exported": [], "frame_zero_mismatch": [], "missing": []}
    declaration = build(args.source_root, args.assets, report, args.export_frames)
    print(f"exported {len(report['exported'])} frame PNGs")
    for sprite in report["missing"]:
        print(f"missing frames (rerun with --export-frames): {sprite}")
    for sprite in report["frame_zero_mismatch"]:
        print(f"frame 0 is not the source decode, kept static: {sprite}")
    args.output.write_text(
        json.dumps(declaration, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    animated = sum(1 for frames in declaration["images"].values() if frames > 1)
    print(
        f"{len(declaration['maps'])} maps, {len(declaration['images'])} images "
        f"({animated} animated) -> {args.output}"
    )


if __name__ == "__main__":
    main()
