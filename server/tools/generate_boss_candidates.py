#!/usr/bin/env python3
"""Generate a high-recall, evidence-ranked XLQY BOSS candidate audit.

This is an offline extraction tool. It never writes production network data and
never confirms BossKind. Its output is a review queue keyed by stable template
id; false positives are acceptable, silent false negatives are not.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
from collections import defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
DEFAULT_TSV = ROOT / "data/monsters/boss_candidates.tsv"
DEFAULT_REPORT = ROOT / "docs/boss-candidate-audit.md"

GRADE_NAMES = {
    0: "white",
    1: "green",
    2: "blue",
    3: "purple",
    4: "gold",
    5: "gold",
}
BOSS_PATH = re.compile(r"(?:^|[/\\])boss(?:[/\\]|$)", re.IGNORECASE)
FIGHT_TEXT = re.compile(r"打败|击败|杀死|消灭|战胜|除掉|诛杀")

# These names exposed the false-negative bug in the first 25-row extraction.
REQUIRED_REGRESSION_CANDIDATES = {
    "万年树妖",
    "九幽魔君",
    "幽冥鬼王",
    "五行妖王",
    "异域修罗",
    "战魔元帅",
    "泰山山神",
    "滇池守护神",
    "九尾狐祖",
    "邪灵瘟王",
    "太湖龙王",
    "尸鬼魔人",
    "赤魔侯",
}


def load_json(path: Path):
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def normalize_source_path(value: str) -> str:
    return value.replace("/", "\\").lower()


def instruction_names(script: dict) -> set[str]:
    return {
        instruction.get("name", "")
        for instruction in script.get("instructions", [])
        if instruction.get("name")
    }


def argument_name(argument: dict | None) -> str:
    if not argument:
        return ""
    if argument.get("kind") in {"string", "variable"}:
        return str(argument.get("value") or argument.get("name") or "").strip()
    return ""


def host_target(instruction: dict) -> str:
    host = instruction.get("host_name", "")
    arguments = instruction.get("arguments", [])
    index = 1 if host in {"AddMapNpc", "AddMapNpcPos"} else 0
    return argument_name(arguments[index] if len(arguments) > index else None)


def placement_index(*catalogues: dict) -> tuple[dict[str, set[str]], dict[str, int]]:
    maps: dict[str, set[str]] = defaultdict(set)
    counts: dict[str, int] = defaultdict(int)
    for catalogue in catalogues:
        for map_name, entries in catalogue.items():
            for entry in entries:
                template_id = entry.get("template_id", "")
                if not template_id:
                    continue
                maps[template_id].add(map_name)
                counts[template_id] += 1
    return maps, counts


def collect_death_script_evidence(catalogue: dict):
    by_path: dict[str, dict] = {}
    by_name: dict[str, list[dict]] = defaultdict(list)
    spawned_names: dict[str, set[str]] = defaultdict(set)
    for script in catalogue.get("scripts", []):
        path = script.get("requested_path", "")
        by_path[normalize_source_path(path)] = script
        for name in script.get("referenced_by", []):
            by_name[name].append(script)
        for instruction in script.get("instructions", []):
            if instruction.get("name") not in {"AddNpc", "AddMapNpc"}:
                continue
            arguments = instruction.get("args", [])
            index = 1 if instruction.get("name") == "AddMapNpc" else 0
            target = argument_name(arguments[index] if len(arguments) > index else None)
            if target:
                spawned_names[target].add(path)
    return by_path, by_name, spawned_names


def collect_task_ir_evidence(catalogue: dict):
    attacks: dict[str, set[str]] = defaultdict(set)
    spawns: dict[str, set[str]] = defaultdict(set)
    for collection_name in ("client_scripts", "server_scripts"):
        for script in catalogue.get(collection_name, []):
            source = script.get("virtual_path") or script.get("id") or collection_name
            for instruction in script.get("instructions", []):
                if instruction.get("op") != "host_call":
                    continue
                host = instruction.get("host_name", "")
                target = host_target(instruction)
                if not target:
                    continue
                if host == "NpcAttack":
                    attacks[target].add(source)
                elif host in {"AddNpc", "AddMapNpc", "AddMapNpcPos", "AddPosNpc"}:
                    spawns[target].add(source)
    return attacks, spawns


def collect_quest_fight_evidence(quests: dict, enemy_names: set[str]):
    evidence: dict[str, set[str]] = defaultdict(set)
    for quest in quests.get("tasks", []):
        quest_name = quest.get("id") or "unknown quest"
        for step in quest.get("steps", []):
            text = " ".join(
                str(step.get(field) or "")
                for field in ("requirement_text", "description")
            )
            if not FIGHT_TEXT.search(text):
                continue
            for name in enemy_names:
                if name and name in text:
                    evidence[name].add(quest_name.strip())
    return evidence


def classify_priority(evidence: set[str], script_commands: set[str], death_script: str) -> tuple[str, int]:
    score = 0
    weights = {
        "death_script_literal_boss": 100,
        "asset_boss_path": 90,
        "task_ir_npc_attack": 80,
        "task_ir_spawn": 65,
        "death_script_spawn": 65,
        "quest_fight_text": 55,
        "dedicated_death_script": 50,
        "world_announcement": 20,
        "team_reward": 15,
        "fame_reward": 15,
        "progression_effect": 15,
        "gold_grade_review_only": 10,
    }
    for item in evidence:
        score += weights.get(item, 0)
    if "宝洞" in death_script:
        score += 20
    if "AddNpc" in script_commands or "AddMapNpc" in script_commands:
        score += 10
    if {"death_script_literal_boss", "asset_boss_path"} & evidence:
        return "P0-explicit-source", score
    strong_gameplay = (
        "task_ir_npc_attack" in evidence
        or "death_script_spawn" in evidence
        or "fame_reward" in evidence
        or (
            "dedicated_death_script" in evidence
            and (
                "gold_grade_review_only" in evidence
                or "task_ir_spawn" in evidence
                or "宝洞" in death_script
            )
        )
    )
    if strong_gameplay:
        return "P1-gameplay-evidence", score
    return "P2-review-superset", score


def build_candidates() -> list[dict]:
    templates = load_json(ROOT / "data/monsters/templates.json")
    deaths = load_json(ROOT / "data/monsters/source_death_scripts.json")
    import sys as _sys
    _sys.path.insert(0, str(ROOT / "tools"))
    import script_ir  # noqa: E402
    task_ir = script_ir.load_scripts(ROOT / "data/tasks/scripts.fbs")
    quests = load_json(ROOT / "data/tasks/task_presentation.json")
    fixed = load_json(ROOT / "data/monsters/by_map.json")
    populations = load_json(ROOT / "data/monsters/population_by_map.json")

    maps, placement_counts = placement_index(fixed, populations)
    death_by_path, death_by_name, death_spawns = collect_death_script_evidence(deaths)
    task_attacks, task_spawns = collect_task_ir_evidence(task_ir)
    enemy_names = {
        template.get("name", "")
        for template in templates
        if template.get("entity_kind") == "Enemy"
    }
    quest_fights = collect_quest_fight_evidence(quests, enemy_names)

    candidates = []
    for template in templates:
        name = template.get("name", "")
        # Original task scripts can turn a dialogue NPC into a combat actor via
        # NpcAttack. Those templates remain FriendlyNpc in the static catalogue
        # and must not be discarded before the evidence join.
        if template.get("entity_kind") != "Enemy" and name not in task_attacks:
            continue
        template_id = template.get("template_id", "")
        death_script = template.get("death_script", "")
        scripts = list(death_by_name.get(name, []))
        direct = death_by_path.get(normalize_source_path(death_script)) if death_script else None
        if direct and direct not in scripts:
            scripts.append(direct)

        evidence: set[str] = set()
        details: list[str] = []
        commands: set[str] = set()
        if BOSS_PATH.search(template.get("chr_file", "")):
            evidence.add("asset_boss_path")
            details.append("角色素材包含独立 /BOSS/ 目录段")
        if template.get("source_class") in {4, 5}:
            evidence.add("gold_grade_review_only")
            details.append("金色品阶，仅用于扩大审核集合")
        if death_script:
            evidence.add("dedicated_death_script")
            details.append(f"专用死亡脚本 {death_script}")
        for script in scripts:
            names = instruction_names(script)
            commands.update(names)
            raw = "\n".join(
                str(instruction.get("raw") or "")
                for instruction in script.get("instructions", [])
            )
            if re.search(r"boss", raw, re.IGNORECASE):
                evidence.add("death_script_literal_boss")
                details.append(f"死亡脚本明确出现 BOSS：{script.get('requested_path', '')}")
            if "SendMsgToWorld" in names:
                evidence.add("world_announcement")
            if "AddExpToTeam" in names:
                evidence.add("team_reward")
            if "AddFame" in names:
                evidence.add("fame_reward")
            if names & {"CountTempVar", "SetTaskValue", "SetTaskLog", "SetItemFlag"}:
                evidence.add("progression_effect")
        if name in death_spawns:
            evidence.add("death_script_spawn")
            details.append("由另一死亡脚本 AddNpc/AddMapNpc 动态生成")
        if name in task_attacks:
            evidence.add("task_ir_npc_attack")
            sources = "、".join(sorted(task_attacks[name])[:3])
            details.append(f"任务脚本显式 NpcAttack：{sources}")
        if name in task_spawns:
            evidence.add("task_ir_spawn")
            sources = "、".join(sorted(task_spawns[name])[:3])
            details.append(f"任务脚本动态生成：{sources}")
        if name in quest_fights:
            evidence.add("quest_fight_text")
            sources = "、".join(sorted(quest_fights[name])[:3])
            details.append(f"任务文本明确要求击败：{sources}")

        # High recall boundary: scripted enemies, exact gameplay references,
        # explicit source labels, and gold-grade review debt. Colour alone for
        # green/blue/purple ordinary map monsters does not enter the queue.
        if not evidence:
            continue
        priority, score = classify_priority(evidence, commands, death_script)
        candidates.append(
            {
                "template_id": template_id,
                "name": name,
                "entity_kind": template.get("entity_kind", ""),
                "priority": priority,
                "review_status": "unreviewed",
                "score": score,
                "evidence": ";".join(sorted(evidence)),
                "evidence_detail": "；".join(dict.fromkeys(details)),
                "level": template.get("level", 0),
                "source_class": template.get("source_class", 0),
                "monster_grade": GRADE_NAMES.get(template.get("source_class", 0), "unspecified"),
                "interaction": template.get("interaction", ""),
                "maps": "|".join(sorted(maps.get(template_id, set()))),
                "placement_count": placement_counts.get(template_id, 0),
                "chr_file": template.get("chr_file", ""),
                "death_script": death_script,
            }
        )

    candidates.sort(key=lambda row: (row["priority"], -row["score"], row["name"], row["template_id"]))
    names = {candidate["name"] for candidate in candidates}
    missing = sorted(REQUIRED_REGRESSION_CANDIDATES - names)
    if missing:
        raise RuntimeError(f"BOSS candidate regression: missing {', '.join(missing)}")
    return candidates


def write_tsv(path: Path, candidates: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    columns = list(candidates[0]) if candidates else []
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=columns, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(candidates)


def write_report(path: Path, candidates: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    by_priority = defaultdict(list)
    for candidate in candidates:
        by_priority[candidate["priority"]].append(candidate)
    lines = [
        "# BOSS 候选审计清单",
        "",
        "此文件由 `server/tools/generate_boss_candidates.py` 从离线源数据生成。",
        "候选不等于确认；所有条目保持 `unreviewed`，运行时不得从颜色自动推断 BOSS。",
        "",
        "## 生成结果",
        "",
        f"- 总候选：{len(candidates)}",
        f"- P0 明确源证据：{len(by_priority['P0-explicit-source'])}",
        f"- P1 玩法证据：{len(by_priority['P1-gameplay-evidence'])}",
        f"- P2 高召回审核集合：{len(by_priority['P2-review-superset'])}",
        "- 绿色、蓝色、紫色品阶本身不会让普通地图怪进入候选集合。",
        "- 金色只作为低权重审核证据，不能确认 BOSS。",
        "",
        "## 证据分层",
        "",
        "- P0：死亡脚本明确写 BOSS，或素材含独立 `/BOSS/` 路径段。",
        "- P1：任务脚本显式攻击/生成、动态死亡链、世界公告、队伍/声望奖励或阶段状态变更。",
        "- P2：其余带专用死亡脚本的敌人，以及仅凭金色进入的审核超集。",
        "",
        "## 候选表",
        "",
        "| 优先级 | 名称 | 等级 | 品阶 | 地图/实例 | 证据 | template_id |",
        "|---|---|---:|---|---|---|---|",
    ]
    for candidate in candidates:
        location = candidate["maps"] or "未静态放置"
        location = f"{location} / {candidate['placement_count']}"
        evidence = candidate["evidence"].replace(";", "、")
        lines.append(
            f"| {candidate['priority']} | {candidate['name']} | {candidate['level']} | "
            f"{candidate['monster_grade']} | {location} | {evidence} | "
            f"`{candidate['template_id']}` |"
        )
    lines.extend(
        [
            "",
            "## 数据来源",
            "",
            "- `data/monsters/templates.json`",
            "- `data/monsters/source_death_scripts.json`",
            "- `data/monsters/by_map.json`",
            "- `data/monsters/population_by_map.json`",
            "- `data/tasks/task_ir.json`",
            "- `data/tasks/task_presentation.json`",
            "",
            "这些 JSON 仅作为离线抽取输入，不进入生产 serving boundary。",
            "",
        ]
    )
    path.write_text("\n".join(lines), encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--tsv", type=Path, default=DEFAULT_TSV)
    parser.add_argument("--report", type=Path, default=DEFAULT_REPORT)
    args = parser.parse_args()
    candidates = build_candidates()
    write_tsv(args.tsv, candidates)
    write_report(args.report, candidates)
    counts = defaultdict(int)
    for candidate in candidates:
        counts[candidate["priority"]] += 1
    print(
        f"generated {len(candidates)} candidates: "
        f"P0={counts['P0-explicit-source']} "
        f"P1={counts['P1-gameplay-evidence']} "
        f"P2={counts['P2-review-superset']}"
    )


if __name__ == "__main__":
    main()
