#!/usr/bin/env python3
"""Project the selected Windows corpse-peeling tables into typed game data.

Input: the original server files beside the checkout (`../Usr/GameServer`, not
part of the public repository). Output: `data/gathering/peeling.json`.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SOURCE_ROOT = ROOT.parent / "Usr" / "GameServer"
PEEL_ITEMS = SOURCE_ROOT / "Data" / "PeelItem.txt"
PEEL_SKILL = SOURCE_ROOT / "Skill" / "生活" / "剥取.txt"
OUTPUT = ROOT / "data" / "gathering" / "peeling.json"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_record(path: Path) -> dict:
    return {
        "path": str(path.relative_to(ROOT.parent)),
        "sha256": sha256(path),
        "bytes": path.stat().st_size,
        "decoded_as": "utf-8-sig",
    }


def parse_tables(path: Path) -> list[dict]:
    tables: list[dict] = []
    current: dict | None = None
    for source_line, raw in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith((";", "#")):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = {"name": line[1:-1], "entries": [], "required_level": 0}
            tables.append(current)
            continue
        if current is None or "=" not in line:
            raise ValueError(f"malformed PeelItem row {source_line}: {raw!r}")
        name, raw_value = (part.strip() for part in line.split("=", 1))
        value = int(raw_value)
        is_level = name == "等级"
        current["entries"].append({
            "name": name,
            "value": value,
            "is_level": is_level,
            "source_line": source_line,
        })
        if is_level:
            current["required_level"] = value
    return tables


def main() -> None:
    tables = parse_tables(PEEL_ITEMS)
    entry_count = sum(len(table["entries"]) for table in tables)
    payload = {
        "schema_version": 1,
        "contract": {
            "format": "xlqy3-source-peeling",
            "authority": "server",
            "interaction": "a dead source monster inside the original 128x64 rectangle",
            "reward_order": "ordered GmRandom(1,10000) walk; rotate the successful key to the tail",
            "completion": "successful peeling immediately resets the source monster position",
        },
        "summary": {
            "table_count": len(tables),
            "entry_count": entry_count,
        },
        "category": {
            "id": "peel",
            "interaction": "Item",
            "source_action": 3,
            "entity_state": "Gather",
            "skill_id": "生活/剥取",
            "skill_display_name": "剥取",
            "server_command": "剥取",
            "ready_seconds": 5,
            "source": source_record(PEEL_ITEMS),
            "skill_source": source_record(PEEL_SKILL),
            "tables": tables,
        },
    }
    OUTPUT.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUTPUT}: {len(tables)} tables, {entry_count} rows")


if __name__ == "__main__":
    main()
