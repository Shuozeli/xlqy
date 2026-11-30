#!/usr/bin/env python3
"""Rebuild the selected Windows client's static map-trap declaration.

The client loads map2/map3/map4/map5 as base BIGs and map1 as a patch. Each
later base archive is searched first, but every patch beats every base. The
later 2012 patch has no map definitions. These exact source hashes keep the
selection reviewable when a different client distribution is supplied.

This output is an offline declaration. It is never a network response.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path
from typing import Any

from item_icon_source import BigArchive, BigEntry, read_big_archive


GAME_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUTPUT = GAME_ROOT / "data/maps/client_traps/catalogue.json"
OBSTACLE_CATALOGUE = GAME_ROOT / "data/maps/obstacles/catalogue.json"

# Low to high lookup priority, as specified by xlqy2.ini and KmBigList.
MAP_ARCHIVES = (
    ("map2.big", "68ea9e9e66915639143608fc3153c0a15b9ea7ef9d9e5eda7daa175a8998796f"),
    ("map3.big", "f3e6d705659cf2fb5a466b5c05995d3c854b32b8c524e9464208fe5af6b0a986"),
    ("map4.big", "584e8fe73187014b9ca04e84c83a019bcef321d4a28c8559d1ebf98112692b75"),
    ("map5.big", "445074bb2e02805f55eace9457e78af6d3a0bbe41c3c98c6ebd9732042f0eb0e"),
    ("map1.big", "3d8cc570d823f6b7b05132742720c6cc8ab70f626e810061a5674e58c9ddfcf6"),
)
LATER_MAPLESS_PATCH = (
    "2012.big",
    "f31bb68a4f3ba95614ea33da0f976a8f6b85a06b68393f76a3dc84535b68fca3",
)
SOURCE_INI_SHA256 = "fe4915a5322f9ff9affa2ffd7e0ea282c663dec5c41e728676357181cddc2c0a"
EXPECTED_COUNTS = {
    "maps": 92,
    "maps_with_traps": 86,
    "declared_traps": 227,
    "defined_traps": 210,
    "missing_sections": 17,
}
SECTION_RE = re.compile(r"^\[([^\]]+)\]$")
INTEGER_RE = re.compile(r"^[+-]?\d+$")


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def parse_ini(raw: bytes, label: str) -> dict[str, dict[str, str]]:
    """Read only the section/key syntax used by the selected KmIniFile data."""
    sections: dict[str, dict[str, str]] = {}
    current: dict[str, str] | None = None
    for line in raw.decode("gbk").splitlines():
        section = SECTION_RE.fullmatch(line)
        if section:
            name = section.group(1)
            if name in sections:
                raise ValueError(f"{label}: duplicate section [{name}]")
            current = sections[name] = {}
        elif current is not None and "=" in line:
            key, value = line.split("=", 1)
            # Empty values act as absent keys in the original InitList.
            if value:
                if key in current:
                    raise ValueError(f"{label}: duplicate key {key}")
                current[key] = value
    return sections


def source_integer(section: dict[str, str], key: str, label: str) -> int:
    """KmIniFile::GetInteger uses zero when a TrapN key is absent."""
    value = section.get(key)
    if value is None:
        return 0
    if not INTEGER_RE.fullmatch(value):
        raise ValueError(f"{label}: invalid integer {key}={value!r}")
    return int(value)


def parse_map(raw: bytes, label: str) -> dict[str, Any]:
    sections = parse_ini(raw, label)
    init = sections.get("Init")
    if init is None:
        raise ValueError(f"{label}: missing [Init]")
    width = source_integer(init, "Width", label)
    height = source_integer(init, "Height", label)
    count = source_integer(init, "Trap", label)
    if width <= 0 or height <= 0 or count < 0:
        raise ValueError(f"{label}: invalid map dimensions or trap count")

    traps = []
    for index in range(count):
        section_name = f"Trap{index}"
        section = sections.get(section_name, {})
        quad = [
            [
                source_integer(section, f"X{vertex}", label),
                source_integer(section, f"Y{vertex}", label),
            ]
            for vertex in range(1, 5)
        ]
        traps.append(
            {
                "source_index": index,
                "section_present": section_name in sections,
                "quad": quad,
                "script": section.get("File", ""),
            }
        )
    return {"width_px": width, "height_px": height, "traps": traps}


def select_map_entries(archives: list[BigArchive]) -> dict[str, BigEntry]:
    selected: dict[str, BigEntry] = {}
    for archive in archives:
        for entry in archive.entries:
            if entry.virtual_path.startswith("/map/") and entry.virtual_path.endswith(".map"):
                selected[entry.virtual_path] = entry
    return selected


def obstacle_records(path: Path) -> dict[str, dict[str, Any]]:
    catalogue = json.loads(path.read_text(encoding="utf-8"))
    if catalogue.get("version") != 2:
        raise ValueError("expected version 2 obstacle catalogue")
    records = {record["name"]: record for record in catalogue["maps"]}
    if len(records) != len(catalogue["maps"]):
        raise ValueError("duplicate obstacle map names")
    return records


def checked_archive(source_dir: Path, name: str, expected_hash: str) -> BigArchive:
    archive = read_big_archive(source_dir / name, Path(name).stem)
    if archive.sha256 != expected_hash:
        raise ValueError(f"{name}: unexpected SHA-256 {archive.sha256}")
    return archive


def build_catalogue(source_dir: Path, obstacle_path: Path = OBSTACLE_CATALOGUE) -> dict[str, Any]:
    ini = (source_dir / "xlqy2.ini").read_bytes()
    if sha256(ini) != SOURCE_INI_SHA256:
        raise ValueError("xlqy2.ini: unexpected SHA-256")

    archives = [checked_archive(source_dir, name, digest) for name, digest in MAP_ARCHIVES]
    later = checked_archive(source_dir, *LATER_MAPLESS_PATCH)
    if any(entry.virtual_path.endswith(".map") for entry in later.entries):
        raise ValueError("later 2012.big patch unexpectedly contains a .map")

    selected = select_map_entries(archives)
    obstacles = obstacle_records(obstacle_path)
    maps: list[dict[str, Any]] = []
    names: set[str] = set()
    for virtual_path, entry in selected.items():
        name = Path(virtual_path).stem
        if name in names:
            raise ValueError(f"duplicate selected map name {name}")
        names.add(name)
        body = entry.read_bytes()
        parsed = parse_map(body, virtual_path)
        obstacle = obstacles.get(name)
        if obstacle is None:
            raise ValueError(f"selected map lacks obstacle grid: {name}")
        if (parsed["width_px"], parsed["height_px"]) != (
            obstacle["width_px"],
            obstacle["height_px"],
        ):
            raise ValueError(f"{name}: client map and obstacle dimensions differ")
        maps.append(
            {
                "name": name,
                "id": obstacle["id"],
                "source_archive": f"{entry.archive}.big",
                "source_path": virtual_path,
                "source_sha256": sha256(body),
                "width_px": parsed["width_px"],
                "height_px": parsed["height_px"],
                "declared_trap_count": len(parsed["traps"]),
                "traps": parsed["traps"],
            }
        )
    if names != obstacles.keys():
        raise ValueError(f"client/obstacle map name mismatch: {names ^ obstacles.keys()}")

    maps.sort(key=lambda record: record["name"])
    traps = [trap for record in maps for trap in record["traps"]]
    counts = {
        "maps": len(maps),
        "maps_with_traps": sum(bool(record["traps"]) for record in maps),
        "declared_traps": len(traps),
        "defined_traps": sum(trap["section_present"] for trap in traps),
        "missing_sections": sum(not trap["section_present"] for trap in traps),
    }
    if counts != EXPECTED_COUNTS:
        raise ValueError(f"source trap count drift: {counts}")

    return {
        "version": 1,
        "source_semantics": {
            "client_lookup": "map1 patch precedes map5/map4/map3/map2 base archives",
            "point_test": "KmQuad::Compare==1",
            "missing_trap_section": "all four vertices default to [0,0]; script defaults to empty",
        },
        "source_ini_sha256": SOURCE_INI_SHA256,
        "archive_precedence_low_to_high": [
            {"file": name, "sha256": digest} for name, digest in MAP_ARCHIVES
        ],
        "later_mapless_patch": {"file": LATER_MAPLESS_PATCH[0], "sha256": LATER_MAPLESS_PATCH[1]},
        "counts": counts,
        "maps": maps,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", required=True, type=Path, help="directory containing xlqy2.ini and the BIG archives")
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--check", action="store_true", help="compare against the checked-in catalogue without writing")
    args = parser.parse_args()

    payload = (json.dumps(build_catalogue(args.source_dir), ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if args.check:
        if not args.output.is_file() or args.output.read_bytes() != payload:
            raise SystemExit(f"client trap catalogue is stale: {args.output}")
        print(f"client trap catalogue current: {args.output}")
    else:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_bytes(payload)
        print(f"wrote client trap catalogue: {args.output}")


if __name__ == "__main__":
    main()
