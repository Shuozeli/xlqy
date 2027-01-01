"""Derive the equipment line declaration from the source item catalogue.

An equipment line is one (slot, profession, gender) series with exactly one
template per ten-level tier. A template's tier is its required level rounded
down to ten; the slot offsets (weapons/clothes 0, hats 2, bracers 4, shoes 6,
adornments/rings 8) all stay inside one band. The rule "same slot, profession
and gender; target level = source level + 10" reproduces every one of the 102
original `\\Task\\活动\\{60,70,80}级{凡,法,宝,仙,神}.txt` mappings, and the tool
asserts that it does.

Main lines (`<slot>/<profession>/<gender>/main`) are upgradable at 欧冶子. The
special items are their own lines and never upgrade: single-member lines for
the 60级「天」weapons, the 10级 wedding clothes, 荣誉之戒/蓝色极光 and 赐福香囊,
and separate-series lines for 君子/淑女钻戒 and 启缘/缘启戒指.

The cost table maps (from tier, class) to (gem, count): tiers 0..80 need
1,1,2,3,4,4,5,10,15 gems and the class picks the gem (凡 破碎 … 神 完美). 60/70/80
are the original scripts' counts. There is no 90 row: upgrades stop at the 90
band (user decision 2026-11-16).

    uv run tools/build_equipment_lines.py            # write the declaration
    uv run tools/build_equipment_lines.py --check    # fail if it is stale
"""
from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

GAME_ROOT = Path(__file__).resolve().parents[1]
REPOSITORY_ROOT = GAME_ROOT.parent
CATALOGUE = REPOSITORY_ROOT / "xlqy3/data/items/catalogue.json"
TASK_IR = GAME_ROOT / "data/tasks/scripts.fbs"
OUTPUT = GAME_ROOT / "data/items/equipment_lines.json"

FORMAT = "xlqy-equipment-lines"
SCHEMA_VERSION = 1

# (label, source m_Class, upgrade gem) in 欧冶子 table order.
CLASSES = [
    ("凡", 0, "破碎升级宝石"),
    ("法", 1, "普通升级宝石"),
    ("宝", 2, "精致升级宝石"),
    ("仙", 3, "无瑕升级宝石"),
    ("神", 4, "完美升级宝石"),
]
# from tier -> gem count. 60/70/80 are the original scripts; no 90 row.
TIERS = {0: 1, 10: 1, 20: 2, 30: 3, 40: 4, 50: 4, 60: 5, 70: 10, 80: 15}
SOURCE_TIERS = {60, 70, 80}
NOT_EQUIPMENT_KINDS = {"pet", "mount"}
PROFESSIONS = {0: "通用", 1: "释", 2: "儒", 3: "道"}
GENDERS = {0: "通用", 1: "男", 2: "女"}

# Separate series: line name -> members in tier order.
SERIES = {
    "君子钻戒": ["君子", "君子金戒", "君子钻戒", "君子无暇钻戒", "君子精致钻戒", "君子完美钻戒"],
    "淑女钻戒": ["淑女", "淑女金戒", "淑女钻戒", "淑女无暇钻戒", "淑女精致钻戒", "淑女完美钻戒"],
    "启缘之戒": ["启缘之戒", "启缘铜戒", "启缘银戒", "启缘金戒", "启缘钻戒"],
    "缘启之戒": ["缘启之戒", "缘启铜戒", "缘启银戒", "缘启金戒", "缘启钻戒"],
}
# Single-member lines (cannot upgrade) with the reason they leave the main line.
SINGLES = {
    **{name: "60级「天」武器变体（与主线武器同级，原版升级脚本也不收）" for name in
       ["天霜冥刃", "天融宝刀", "天炎钺杖", "天寒戈杖", "天斩龙剑", "天业火剑"]},
    **{name: "10级结婚礼服" for name in
       ["佳偶天成", "喜结良缘", "情真意切", "龙凤呈祥", "珠联璧合", "知音百年", "鸳鸯福禄", "连枝相依"]},
    "荣誉之戒": "30级男女通用特殊戒指",
    "蓝色极光": "30级男女通用特殊戒指",
    "赐福香囊": "0级男女通用饰品，没有10级的后继装备",
}
EXCLUDED = {**SINGLES, **{name: f"{series}系列" for series, names in SERIES.items() for name in names}}

# Data lint: these base stats never decrease from one main-line member to the
# next. The original catalogue has exactly these dips, which stay as data.
LINT_STATS = ["attack0", "attack1", "defend0", "defend1", "accuracy", "dodge",
              "life", "thew", "mana", "durability_max"]


class DeclarationError(ValueError):
    pass


def load_task_ir(path: Path) -> dict:
    if path.suffix == ".fbs":
        sys.path.insert(0, str(GAME_ROOT / "tools"))
        import script_ir  # noqa: E402
        return script_ir.load_scripts(path)
    return load_json(path)


def load_json(path: Path):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise DeclarationError(f"{path}: duplicate key {key!r}")
            result[key] = value
        return result

    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def equipment(catalogue: dict) -> dict[str, dict]:
    items = {}
    for item in catalogue["items"]:
        kind = item["kind"]
        if not kind["equipment"] or kind["name"] in NOT_EQUIPMENT_KINDS:
            continue
        if item["name"] in items:
            raise DeclarationError(f"duplicate equipment name {item['name']}")
        items[item["name"]] = item
    return items


def group_key(item: dict) -> tuple[int, int, int]:
    requirements = item["requirements"]
    return item["kind"]["equip_slot"], requirements["profession"], requirements["gender"]


def tier_of(item: dict) -> int:
    return item["requirements"]["level"] // 10 * 10


def line_prefix(item: dict) -> str:
    requirements = item["requirements"]
    return "/".join([item["kind"]["name"], PROFESSIONS[requirements["profession"]],
                     GENDERS[requirements["gender"]]])


def main_lines(items: dict[str, dict]) -> list[list[dict]]:
    """Every (slot, profession, gender) group of non-excluded items, one per tier."""
    unknown = sorted(set(EXCLUDED) - set(items))
    if unknown:
        raise DeclarationError(f"excluded items are not equipment: {unknown}")
    groups: dict[tuple, dict[int, list[dict]]] = defaultdict(lambda: defaultdict(list))
    for item in items.values():
        if item["name"] not in EXCLUDED:
            groups[group_key(item)][tier_of(item)].append(item)
    lines = []
    for key, by_tier in groups.items():
        tiers = sorted(by_tier)
        for tier in tiers:
            if len(by_tier[tier]) != 1:
                names = [item["name"] for item in by_tier[tier]]
                raise DeclarationError(f"ambiguous main line {key} at tier {tier}: {names}")
        if tiers != list(range(0, tiers[-1] + 10, 10)) or tiers[-1] < 90:
            raise DeclarationError(f"main line {key} must cover tiers 0 … 90 consecutively, got {tiers}")
        members = [by_tier[tier][0] for tier in tiers]
        for source, target in zip(members, members[1:]):
            if tier_of(source) in TIERS and \
                    target["requirements"]["level"] != source["requirements"]["level"] + 10:
                raise DeclarationError(f"{source['name']}→{target['name']} is not exactly ten levels")
        lines.append(members)
    return sorted(lines, key=lambda members: members[0]["source_order"])


def derive(items: dict[str, dict]) -> dict[int, list[tuple[str, str]]]:
    """from tier -> [(from, to)] upgrade pairs in catalogue source order of `from`."""
    pairs: dict[int, list[tuple[int, str, str]]] = {tier: [] for tier in TIERS}
    for members in main_lines(items):
        for source, target in zip(members, members[1:]):
            if tier_of(source) in TIERS:
                pairs[tier_of(source)].append((source["source_order"], source["name"], target["name"]))
    return {tier: [(source, target) for _, source, target in sorted(rows)] for tier, rows in pairs.items()}


def source_tier(task_ir: dict, tier: int) -> list[tuple[str, str]]:
    """The (CompString, SetItemName) pairs of the five original class scripts."""
    scripts = {script["id"]: script for script in task_ir["server_scripts"]}
    expected = None
    for label, _, gem in CLASSES:
        script = scripts.get(f"task\\活动\\{tier}级{label}.txt")
        if script is None:
            raise DeclarationError(f"missing original script {tier}级{label}")
        pairs, pending = [], None
        for instruction in script["instructions"]:
            name = instruction.get("host_name")
            arguments = [argument.get("value") for argument in instruction.get("arguments", [])]
            if name == "CompString":
                pending = arguments[1]
            elif name == "SetItemName":
                pairs.append((pending, arguments[0]))
                pending = None
            elif name in ("GetItem", "TakeItem") and arguments[:2] != [gem, TIERS[tier]]:
                raise DeclarationError(f"{tier}级{label} uses {arguments[:2]}, expected {gem}×{TIERS[tier]}")
        if expected is None:
            expected = pairs
        elif pairs != expected:
            raise DeclarationError(f"{tier}级{label} mapping differs from {tier}级{CLASSES[0][0]}")
    return expected


def assert_reproduces_source(items: dict[str, dict], task_ir: dict) -> int:
    """The line rule must equal the original 60/70/80 scripts; returns the count."""
    derived = derive(items)
    total = 0
    for tier in sorted(SOURCE_TIERS):
        original = source_tier(task_ir, tier)
        if sorted(original) != sorted(derived[tier]):
            missing = sorted(set(original) - set(derived[tier]))
            extra = sorted(set(derived[tier]) - set(original))
            raise DeclarationError(f"rule does not reproduce {tier}级: missing {missing}, extra {extra}")
        total += len(original)
    return total


def stat(item: dict, name: str) -> int:
    stats = item["stats"]
    if name[:-1] in ("attack", "defend"):
        return stats[name[:-1]][int(name[-1])]
    return stats[name]


def lint_dips(lines: list[list[dict]]) -> list[dict]:
    """Every base stat that decreases from one main-line member to the next."""
    dips = []
    for members in lines:
        for source, target in zip(members, members[1:]):
            for name in LINT_STATS:
                if stat(target, name) < stat(source, name):
                    dips.append({"from": source["name"], "to": target["name"], "stat": name})
    return dips


def member(item: dict) -> dict:
    return {"item": item["id"], "name": item["name"], "tier": tier_of(item)}


def line(line_id: str, members: list[dict], upgradable: bool, reason: str | None = None) -> dict:
    first = members[0]
    for item in members:
        if group_key(item) != group_key(first) or item["kind"]["name"] != first["kind"]["name"]:
            raise DeclarationError(f"line {line_id} mixes slot/profession/gender at {item['name']}")
    tiers = [tier_of(item) for item in members]
    if tiers != list(range(tiers[0], tiers[0] + 10 * len(tiers), 10)):
        raise DeclarationError(f"line {line_id} has non-consecutive tiers {tiers}")
    entry = {
        "id": line_id,
        "slot": first["kind"]["name"],
        "profession": first["requirements"]["profession"],
        "gender": first["requirements"]["gender"],
        "upgradable": upgradable,
        "members": [member(item) for item in members],
    }
    if reason is not None:
        entry["reason"] = reason
    return entry


def build(catalogue: dict, task_ir: dict) -> dict:
    items = equipment(catalogue)
    reproduced = assert_reproduces_source(items, task_ir)
    if reproduced != 102:
        raise DeclarationError(f"expected the 102 original mappings, reproduced {reproduced}")
    mains = main_lines(items)
    lines = [line(f"{line_prefix(members[0])}/main", members, True) for members in mains]
    for series, names in SERIES.items():
        members = [items[name] for name in names]
        lines.append(line(f"{line_prefix(members[0])}/{series}", members, False, f"{series}系列"))
    for name, reason in SINGLES.items():
        lines.append(line(f"{line_prefix(items[name])}/{name}", [items[name]], False, reason))
    ids = [entry["id"] for entry in lines]
    if len(ids) != len(set(ids)):
        raise DeclarationError("duplicate line id")
    named = [member["name"] for entry in lines for member in entry["members"]]
    if sorted(named) != sorted(items):
        raise DeclarationError("every equipment template must be in exactly one line")
    return {
        "format": FORMAT,
        "schema_version": SCHEMA_VERSION,
        "provenance": {
            "generator": "tools/build_equipment_lines.py",
            "catalogue": "xlqy3/data/items/catalogue.json",
            "source_scripts": "Usr/GameServer/Task/活动/{60,70,80}级{凡,法,宝,仙,神}.txt",
            "rule": "same equip slot, profession and gender; one template per ten-level tier; "
                    "target level = source level + 10 (reproduces all 102 original mappings)",
            "decision": "user decision 2026-11-16: tiers 0→10 … 50→60 are an intentional divergence; "
                        "upgrades stop at the 90 band",
        },
        "classes": [{"label": label, "item_class": item_class, "gem": gem}
                    for label, item_class, gem in CLASSES],
        "costs": [{"tier": tier, "class": label, "gem": gem, "count": count}
                  for tier, count in TIERS.items() for label, _, gem in CLASSES],
        "lint_exceptions": lint_dips(mains),
        "lines": lines,
    }


def render(declaration: dict) -> str:
    return json.dumps(declaration, ensure_ascii=False, indent=1) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--catalogue", type=Path, default=CATALOGUE)
    parser.add_argument("--task-ir", type=Path, default=TASK_IR)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--check", action="store_true", help="fail if the declaration is stale")
    args = parser.parse_args(argv)
    text = render(build(load_json(args.catalogue), load_task_ir(args.task_ir)))
    if args.check:
        if not args.output.exists() or args.output.read_text(encoding="utf-8") != text:
            print(f"{args.output} is stale; rerun tools/build_equipment_lines.py", file=sys.stderr)
            return 1
        return 0
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8")
    declaration = json.loads(text)
    upgradable = [entry for entry in declaration["lines"] if entry["upgradable"]]
    print(f"{len(declaration['lines'])} lines ({len(upgradable)} upgradable), "
          f"{len(declaration['costs'])} cost rows, {len(declaration['lint_exceptions'])} lint exceptions")
    return 0


if __name__ == "__main__":
    sys.exit(main())
