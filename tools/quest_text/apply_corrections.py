#!/usr/bin/env python3
"""Apply the reviewed corrections of wrong characters in the quest text.

The original game's quest and dialogue text has many wrong characters. The
generated data under `data/` keeps the original script text, so the
corrections live in `corrections.json` (whole original string -> whole
corrected string) and this script writes them into every generated file that
holds the string. Run it again after any of those files is regenerated:

    uv run python tools/quest_text/apply_corrections.py          # write
    uv run python tools/quest_text/apply_corrections.py --check  # CI: exit 1 if any is left

The reward sentences of `rewards.json` are written after them (`rewards.py`).

Only complete JSON strings and complete quoted script arguments are replaced,
so a name used as a lookup key never changes because it occurs in a sentence.
`raw` lines of quest definitions stay as the source has them; the game does not
show them. The English catalogs are keyed by the Chinese text; their keys and SHA-256
values follow. A translation changes only where it repeated the mistake (`en_from`
to `en_to`). The recorded hashes of the
changed data files are refreshed and the main-story E2E catalogue is rebuilt.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rewards  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
TABLE = Path(__file__).with_name("corrections.json")
DIRS = ("data/tasks", "data/dialogues", "data/i18n")
OBJECTIVES = ROOT / "data/tasks/task_objectives.json"
PRESENTATION = ROOT / "data/tasks/task_presentation.json"
TASK_IR = ROOT / "data/tasks/task_ir.json"
CATALOGUE = ROOT / "data/tasks/main_story_e2e_catalogue.json"
GRAPH = ROOT / "data/tasks/main_story_acquisition_graph.json"
CJK = re.compile("[一-鿿]")


def load_translations(path: Path = TABLE) -> dict[str, str]:
    """English lines that repeated the Chinese mistake: old target -> new."""
    rows = json.loads(path.read_text(encoding="utf-8"))["corrections"]
    return {row["en_from"]: row["en_to"] for row in rows if "en_to" in row}


def load_table(path: Path = TABLE) -> dict[str, str]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if data.get("schema_version") != 1:
        raise SystemExit(f"{path}: unknown schema_version")
    table: dict[str, str] = {}
    for row in data["corrections"]:
        old, new = row["from"], row["to"]
        if old == new or old in table or not CJK.search(old):
            raise SystemExit(f"{path}: bad or repeated entry {old!r}")
        table[old] = new
    for old, new in table.items():
        if new in table:
            raise SystemExit(f"{path}: the correction of {old!r} is itself corrected")
    return table


def literal(text: str) -> str:
    return json.dumps(text, ensure_ascii=False)


def replacements(table: dict[str, str]) -> dict[str, str]:
    """Every spelling of a corrected string inside a JSON file."""
    out: dict[str, str] = {}
    for old, new in table.items():
        # As a JSON value or key.
        out[literal(old)] = literal(new)
        # As a quoted argument inside a JSON string (a raw script line).
        out[literal(f'"{old}"')[1:-1]] = literal(f'"{new}"')[1:-1]
        out[hashlib.sha256(old.encode()).hexdigest()] = hashlib.sha256(new.encode()).hexdigest()
    return out


def drop_duplicate_entries(text: str) -> str:
    """Two sources can become equal; a catalog allows each key once."""
    data = json.loads(text)
    for field in ("entries", "units"):
        rows = data.get(field) if isinstance(data, dict) else None
        if not isinstance(rows, list) or not rows or "key" not in rows[0]:
            continue
        seen: set[str] = set()
        kept = [r for r in rows if not (r["key"] in seen or seen.add(r["key"]))]
        if len(kept) != len(rows):
            data[field] = kept
            return json.dumps(data, ensure_ascii=False, indent=1) + "\n"
    return text


def file_sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def replace_hash(holder: Path, source: Path, old: str) -> None:
    new = file_sha256(source)
    if new == old:
        return
    text = holder.read_bytes().decode("utf-8")
    if old not in text:
        raise SystemExit(f"{holder.name}: does not record the hash of {source.name}")
    holder.write_bytes(text.replace(old, new).encode("utf-8"))


def refresh_hashes(old: dict[Path, str]) -> None:
    replace_hash(PRESENTATION, OBJECTIVES, old[OBJECTIVES])
    subprocess.run([sys.executable, ROOT / "tools/build_main_story_e2e_catalogue.py"], check=True)
    # Its builder needs the original item list, which is not in the repository;
    # its own sentences are corrected above like any other file's.
    replace_hash(GRAPH, TASK_IR, old[TASK_IR])
    replace_hash(GRAPH, CATALOGUE, old[CATALOGUE])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--check", action="store_true", help="report, write nothing")
    args = parser.parse_args()
    swap = replacements(load_table())
    swap.update({literal(old): literal(new) for old, new in load_translations().items()})
    # A quoted string or a hash, then a dictionary lookup: one pass per file.
    token = re.compile(r'\\"(?:[^"\\]|\\\\(?!")|\\[^"\\])*\\"|"(?:[^"\\]|\\.)*"|\b[0-9a-f]{64}\b')

    def fix(match: re.Match[str]) -> str:
        text = match.group()
        if text in swap:
            return swap[text]
        if text[0] == '"' and '\\"' in text:
            return '"' + token.sub(fix, text[1:-1]) + '"'
        if text[0] == '"' and len(text) == 66:
            return '"' + swap.get(text[1:-1], text[1:-1]) + '"'
        return text

    old = {path: file_sha256(path) for path in (OBJECTIVES, TASK_IR, CATALOGUE)}
    left = 0
    for folder in DIRS:
        for path in sorted((ROOT / folder).rglob("*.json")):
            before = path.read_bytes().decode("utf-8")
            after = token.sub(fix, before)
            if after == before:
                continue
            left += 1
            print(path.relative_to(ROOT))
            if not args.check:
                if "/i18n/en/" in path.as_posix():
                    after = drop_duplicate_entries(after)
                json.loads(after)
                path.write_bytes(after.encode("utf-8"))
    for path, text in rewards.changed_files().items():
        left += 1
        print(path.relative_to(ROOT))
        if not args.check:
            path.write_bytes(text.encode("utf-8"))
    if left and not args.check:
        refresh_hashes(old)
    print(f"{left} files {'need corrections' if args.check else 'corrected'}")
    return 1 if args.check and left else 0


if __name__ == "__main__":
    sys.exit(main())
