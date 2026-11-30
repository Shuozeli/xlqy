"""Equipment data parity audit: original ItemList.txt vs our item catalogue.

Diffs every equipment item (source kinds 0..7: hat, adornment, ring, bracer,
clothes, shoes, weapon, mount) between the selected original server item
table (`Usr/GameServer/Data/ItemList.txt`, read exactly as
`TMainForm::ReadItemList` in GameServer/Src/GameMain.cpp reads it) and the
runtime catalogue the server loads (`data/items/catalogue.fbs`, decoded with a
dependency-free FlatBuffers reader for `schema/protocol/catalogue_storage.fbs`).

Optionally (`--client-item-list`) it also diffs the original client copy
(`Shop/ItemList.txt`, which drives the original tooltips) against the server
copy, so tooltip-vs-server drift in the original is visible.

Usage:
    uv run python -I tools/parity_audit/equipment.py [--check] [--all-kinds]

`--check` exits non-zero when any mismatch is not covered by
KNOWN_DEVIATIONS (each entry documents why the deviation is intentional).
"""

from __future__ import annotations

import argparse
import struct
import sys
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DEFAULT_ITEM_LIST = REPO.parent / "Usr/GameServer/Data/ItemList.txt"
DEFAULT_CATALOGUE = REPO / "data/items/catalogue.fbs"

EQUIPMENT_KINDS = range(8)  # KmItem.h: ITEM_HAT .. ITEM_HORSE

# (field label, ItemList key, default) in `ReadItemList` order. `时间` keeps
# its source default of 10 and the `0 -> 1` clamp (GameMain.cpp ReadItemList).
SCALAR_KEYS: list[tuple[str, str, int]] = [
    ("price", "价格", 0),
    ("kind", "类型", 15),
    ("equip_id", "装备", 0),
    ("req.gender", "性别", 0),
    ("req.profession", "职业", 0),
    ("req.level", "等级", 0),
    ("req.numen", "元神", 0),
    ("req.strength", "力量", 0),
    ("req.celerity", "敏捷", 0),
    ("req.body", "体质", 0),
    ("req.soul", "精神", 0),
    ("attack[0]", "攻击", 0),
    ("defend[0]", "防御", 0),
    ("attack[1]", "法攻", 0),
    ("defend[1]", "法防", 0),
    ("attack[2]", "火攻", 0),
    ("defend[2]", "火防", 0),
    ("attack[3]", "电攻", 0),
    ("defend[3]", "电防", 0),
    ("attack[4]", "冰攻", 0),
    ("defend[4]", "冰防", 0),
    ("attack[5]", "毒攻", 0),
    ("defend[5]", "毒防", 0),
    ("accuracy", "命中", 0),
    ("dodge", "闪避", 0),
    ("life", "生命", 0),
    ("thew", "体力", 0),
    ("mana", "法力", 0),
    ("luck", "幸运", 0),
    ("gem_max", "镶嵌", 0),
    ("durability_max", "耐久", 0),
    ("hurt_max", "伤害", 0),
    ("unit_hurt", "单位伤害", 0),
    ("restore[0]", "回复生命", 0),
    ("restore[1]", "回复体力", 0),
    ("restore[2]", "回复法力", 0),
    ("fetch[0]", "摄取生命", 0),
    ("fetch[1]", "摄取体力", 0),
    ("fetch[2]", "摄取法力", 0),
    ("enhance[0]", "增加力量", 0),
    ("enhance[1]", "增加敏捷", 0),
    ("enhance[2]", "增加体质", 0),
    ("enhance[3]", "增加精神", 0),
    ("flag", "标志", 0),
    ("speed", "速度", 0),
    ("can_sale", "出售", 0),
]

# Mismatches that are intentional. Key: (item name or "*", field label).
# Value: the documented reason. Keep this list short and justified.
KNOWN_DEVIATIONS: dict[tuple[str, str], str] = {}


# --------------------------------------------------------------------------
# Original ItemList.txt (KmIniFile semantics)
# --------------------------------------------------------------------------


def source_int(text: str | None, default: int) -> int:
    """`KmIniFile::GetInt`: missing key -> default; otherwise C `atoi`."""
    if text is None:
        return default
    text = text.strip()
    sign, digits = 1, ""
    index = 0
    if index < len(text) and text[index] in "+-":
        sign = -1 if text[index] == "-" else 1
        index += 1
    while index < len(text) and text[index].isdigit():
        digits += text[index]
        index += 1
    return sign * int(digits) if digits else 0


def parse_ini_sections(text: str) -> list[tuple[str, int, dict[str, str]]]:
    """Return (section, 1-based header line, first-wins key map) in order."""
    sections: list[tuple[str, int, dict[str, str]]] = []
    current: dict[str, str] | None = None
    for number, raw in enumerate(text.splitlines(), start=1):
        line = raw.strip().lstrip("﻿")
        if not line or line.startswith(";"):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = {}
            sections.append((line[1:-1], number, current))
            continue
        if current is None or "=" not in line:
            continue
        key, value = line.split("=", 1)
        current.setdefault(key.strip(), value.strip())
    return sections


@dataclass
class SourceItem:
    name: str
    line: int
    values: dict[str, int]


def source_items(text: str) -> dict[str, SourceItem]:
    """First section with a name wins (`ReadItemList` skips duplicates and
    `GetInt(name, ...)` resolves to the first section of that name)."""
    items: dict[str, SourceItem] = {}
    for name, line, keys in parse_ini_sections(text):
        if name in items:
            continue
        values = {
            label: source_int(keys.get(key), default)
            for label, key, default in SCALAR_KEYS
        }
        duration = source_int(keys.get("时间"), 10)
        values["duration"] = duration if duration != 0 else 1
        items[name] = SourceItem(name, line, values)
    return items


def read_text(path: Path) -> str:
    data = path.read_bytes()
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("gbk")


# --------------------------------------------------------------------------
# Minimal FlatBuffers reader for catalogue_storage.fbs
# --------------------------------------------------------------------------


class Table:
    def __init__(self, buf: bytes, pos: int):
        self.buf = buf
        self.pos = pos
        vtable = pos - struct.unpack_from("<i", buf, pos)[0]
        self.vtable = vtable
        self.vtable_size = struct.unpack_from("<H", buf, vtable)[0]

    def _field(self, index: int) -> int:
        slot = 4 + 2 * index
        if slot >= self.vtable_size:
            return 0
        offset = struct.unpack_from("<H", self.buf, self.vtable + slot)[0]
        return self.pos + offset if offset else 0

    def scalar(self, index: int, fmt: str, default=0):
        at = self._field(index)
        return struct.unpack_from("<" + fmt, self.buf, at)[0] if at else default

    def _indirect(self, at: int) -> int:
        return at + struct.unpack_from("<I", self.buf, at)[0]

    def string(self, index: int) -> str | None:
        at = self._field(index)
        if not at:
            return None
        start = self._indirect(at)
        length = struct.unpack_from("<I", self.buf, start)[0]
        return self.buf[start + 4 : start + 4 + length].decode("utf-8")

    def table(self, index: int) -> Table | None:
        at = self._field(index)
        return Table(self.buf, self._indirect(at)) if at else None

    def _vector(self, index: int) -> tuple[int, int]:
        at = self._field(index)
        if not at:
            return 0, 0
        start = self._indirect(at)
        return start + 4, struct.unpack_from("<I", self.buf, start)[0]

    def int_vector(self, index: int) -> list[int]:
        start, length = self._vector(index)
        return (
            list(struct.unpack_from(f"<{length}i", self.buf, start)) if length else []
        )

    def table_vector(self, index: int) -> list[Table]:
        start, length = self._vector(index)
        return [Table(self.buf, self._indirect(start + 4 * i)) for i in range(length)]


def catalogue_items(data: bytes) -> dict[str, dict[str, int]]:
    """Decode the size-prefixed `ItemCatalogueStorage` root into flat fields
    using the same labels as SCALAR_KEYS."""
    root = Table(data, 4 + struct.unpack_from("<I", data, 4)[0])
    items: dict[str, dict[str, int]] = {}
    for item in root.table_vector(12):
        name = item.string(1) or ""
        kind = item.table(4)
        req = item.table(6)
        economy = item.table(7)
        stats = item.table(8)
        behavior = item.table(9)
        values: dict[str, int] = {
            "kind": kind.scalar(0, "B") if kind else -1,
            "equip_id": item.scalar(5, "i"),
            "price": economy.scalar(0, "i") if economy else 0,
            "can_sale": int(bool(economy.scalar(1, "?"))) if economy else 0,
        }
        for i, label in enumerate(
            [
                "gender",
                "profession",
                "level",
                "numen",
                "strength",
                "celerity",
                "body",
                "soul",
            ]
        ):
            values[f"req.{label}"] = req.scalar(i, "i") if req else 0
        if stats:
            for vector_index, prefix, width in (
                (0, "attack", 6),
                (1, "defend", 6),
                (8, "restore", 3),
                (9, "fetch", 3),
                (10, "enhance", 4),
            ):
                vector = stats.int_vector(vector_index)
                for i in range(width):
                    values[f"{prefix}[{i}]"] = vector[i] if i < len(vector) else 0
            for i, label in (
                (2, "accuracy"),
                (3, "dodge"),
                (4, "life"),
                (5, "thew"),
                (6, "mana"),
                (7, "luck"),
                (11, "durability_max"),
                (12, "gem_max"),
                (13, "speed"),
                (15, "hurt_max"),
                (16, "unit_hurt"),
            ):
                values[label] = stats.scalar(i, "i")
        if behavior:
            values["duration"] = behavior.scalar(5, "i")
            values["flag"] = behavior.scalar(7, "B")
        items[name] = values
    return items


# --------------------------------------------------------------------------
# Diff
# --------------------------------------------------------------------------


@dataclass(frozen=True)
class Mismatch:
    name: str
    line: int
    field: str
    original: object
    ours: object

    def known_reason(self) -> str | None:
        return KNOWN_DEVIATIONS.get((self.name, self.field)) or KNOWN_DEVIATIONS.get(
            ("*", self.field)
        )


def diff_items(
    source: dict[str, SourceItem],
    ours: dict[str, dict[str, int]],
    kinds: range | None = EQUIPMENT_KINDS,
) -> list[Mismatch]:
    mismatches: list[Mismatch] = []
    for name, item in source.items():
        if kinds is not None and item.values["kind"] not in kinds:
            continue
        theirs = ours.get(name)
        if theirs is None:
            mismatches.append(
                Mismatch(name, item.line, "<missing>", "present", "absent")
            )
            continue
        for field, value in item.values.items():
            if field not in theirs:
                continue
            if theirs[field] != value:
                mismatches.append(
                    Mismatch(name, item.line, field, value, theirs[field])
                )
    for name, values in ours.items():
        if name not in source and (kinds is None or values.get("kind") in kinds):
            mismatches.append(Mismatch(name, 0, "<extra>", "absent", "present"))
    return mismatches


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--item-list", type=Path, default=DEFAULT_ITEM_LIST)
    parser.add_argument("--catalogue", type=Path, default=DEFAULT_CATALOGUE)
    parser.add_argument(
        "--client-item-list",
        type=Path,
        help="also diff the original client Shop/ItemList.txt against the server copy",
    )
    parser.add_argument("--all-kinds", action="store_true", help="diff every item kind")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)

    kinds = None if args.all_kinds else EQUIPMENT_KINDS
    source = source_items(read_text(args.item_list))
    ours = catalogue_items(args.catalogue.read_bytes())
    mismatches = diff_items(source, ours, kinds)
    in_scope = sum(
        1 for item in source.values() if kinds is None or item.values["kind"] in kinds
    )

    unexpected = 0
    for mismatch in mismatches:
        reason = mismatch.known_reason()
        tag = f"KNOWN ({reason})" if reason else "MISMATCH"
        unexpected += reason is None
        print(
            f"{tag}: [{mismatch.name}] ItemList.txt:{mismatch.line} {mismatch.field}: "
            f"original={mismatch.original} ours={mismatch.ours}"
        )
    print(
        f"server ItemList vs catalogue: {in_scope} items compared, "
        f"{len(mismatches)} mismatches, {unexpected} unexpected"
    )

    if args.client_item_list:
        client = source_items(read_text(args.client_item_list))
        client_flat = {name: item.values for name, item in client.items()}
        drift = diff_items(source, client_flat, kinds)
        for mismatch in drift:
            print(
                f"CLIENT-DRIFT: [{mismatch.name}] {mismatch.field}: "
                f"server={mismatch.original} client={mismatch.ours}"
            )
        print(
            f"server vs original client ItemList: {len(drift)} differences (informational)"
        )

    return 1 if args.check and unexpected else 0


if __name__ == "__main__":
    sys.exit(main())
