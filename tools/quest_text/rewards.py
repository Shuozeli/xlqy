"""Reward sentences that say what the scripts pay (`rewards.json`).

The original sentences of these quests were wrong, vague (「一定经验」) or
missing. Each row names a quest and what it pays; the sentence is built from it
in Chinese and English and written over the original one. `paid.py` reads the
payment from the scripts, and `tools/tests/test_quest_rewards.py` holds the two
against each other.

    exp        one number, or four: up to the first ascension, 2nd, 3rd, 4th
    items      {"item", "count"} of the glossary, or {"zh", "en"}
    choice     the last line, for a quest that lets the player choose
    ends_with  the quest whose end pays for this one, too
    nothing    the quest pays nothing; the sentence goes away
    steps      only these steps; else every step that had a sentence, or all
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TABLE = Path(__file__).with_name("rewards.json")
TASK_FILES = ("task_objectives", "task_presentation")
ENGLISH = ROOT / "data/i18n/en/tasks.text.json"
GLOSSARY = ROOT / "data/i18n/en/glossary.json"
COLOUR = "<color=10,250,200>{}</color>"
AMOUNTS = (("gold", "仙币", "Immortal Coins"), ("exp", "经验", "EXP"), ("fame", "声望", "Reputation"),
           ("numen", "元神", "Yuan Shen"), ("favor", "好感", "Favor"))
ASCENSIONS = ("（未飞升和一飞/二飞/三飞/四飞）", " (up to 1st/2nd/3rd/4th Ascension)")


def rows() -> list[dict]:
    table = json.loads(TABLE.read_text(encoding="utf-8"))
    if table["schema_version"] != 1:
        raise SystemExit(f"{TABLE}: unknown schema_version")
    return table["rewards"]


def sentence(row: dict, names: dict[str, str]) -> tuple[str, str]:
    """The Chinese and the English sentence of one row."""
    if row.get("nothing"):
        return "", ""
    if "ends_with" in row:
        quest = row["ends_with"]
        return (COLOUR.format(f'完成"{quest}"得到最终奖励'),
                COLOUR.format(f'Get the final reward after completing "{names[quest]}"'))
    chinese, english = [], []
    for key, zh, en in AMOUNTS:
        amount = row.get(key)
        if not amount or key == "gold" and "choice" in row:
            continue
        ladder = isinstance(amount, list)
        number = "/".join(map(str, amount)) if ladder else str(amount)
        chinese.append(f"{zh}：{number}" + (ASCENSIONS[0] if ladder else ""))
        english.append(f"{en}: {number}" + (ASCENSIONS[1] if ladder else ""))
    items = [(entry["zh"], entry["en"]) if "zh" in entry
             else (f"{entry['item']}{entry['count']}个", f"{names[entry['item']]} x{entry['count']}")
             for entry in row.get("items", [])]
    if items:
        chinese.append("物品：" + "，".join(zh for zh, _ in items))
        english.append("Items: " + ", ".join(en for _, en in items))
    if "choice" in row:
        chinese.append(row["choice"]["zh"])
        english.append(row["choice"]["en"])
    return COLOUR.format("<BR>".join(chinese)), COLOUR.format("<BR>".join(english))


def by_step(tasks: list[dict]) -> dict[str, dict[int, str]]:
    """Quest -> step -> sentence."""
    names = glossary()
    wanted: dict[str, dict[int, str]] = {}
    known = {task["id"].strip(): task["steps"] for task in tasks}
    for row in rows():
        own = known[row["quest"]]
        numbers = row.get("steps") or [s["index"] for s in own if s["reward_text"]] or [s["index"] for s in own]
        text = sentence(row, names)[0]
        wanted.setdefault(row["quest"], {}).update(dict.fromkeys(numbers, text))
    return wanted


def glossary() -> dict[str, str]:
    entries = json.loads(GLOSSARY.read_text(encoding="utf-8"))["entries"]
    return {entry["source"]: entry["target"] for entry in entries}


def dump(data: dict) -> str:
    return json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n"


def changed_files() -> dict[Path, str]:
    """Every generated file the table changes, with its new content."""
    changed = {}
    for name in TASK_FILES:
        path = ROOT / f"data/tasks/{name}.json"
        before = path.read_text(encoding="utf-8")
        data = json.loads(before)
        wanted = by_step(data["tasks"])
        for task in data["tasks"]:
            for step in task["steps"]:
                step["reward_text"] = wanted.get(task["id"].strip(), {}).get(step["index"], step["reward_text"])
        if (after := dump(data)) != before:
            changed[path] = after

    path = ROOT / "data/tasks/task_ir.json"
    before = path.read_text(encoding="utf-8")
    data = json.loads(before)
    for definition in data["task_definitions"]:
        for section in definition["sections"]:
            for entry in section["entries"]:
                text = wanted.get(definition["id"].strip(), {}).get(int(section["name"])) \
                    if section["name"].isdigit() else None
                if entry["key"] == "奖励" and text is not None:
                    entry["value"] = text
    if (after := dump(data)) != before:
        changed[path] = after

    before = ENGLISH.read_text(encoding="utf-8")
    catalogue = json.loads(before)
    entries = {entry["key"]: entry for entry in catalogue["entries"]}
    names = glossary()
    for row in rows():
        chinese, english = sentence(row, names)
        if chinese:
            entries[chinese] = {
                "key": chinese, "source": chinese,
                "source_sha256": hashlib.sha256(chinese.encode()).hexdigest(),
                "target": english, "status": "machine", "checks": [],
            }
    catalogue["entries"] = list(entries.values())
    if (after := json.dumps(catalogue, ensure_ascii=False, indent=1) + "\n") != before:
        changed[ENGLISH] = after
    return changed
