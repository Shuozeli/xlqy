#!/usr/bin/env python3
"""What the quest scripts pay, read from `data/tasks/task_ir.json`.

The reward sentence of a quest and the script that pays it are two separate
texts of the original package, and they disagree in many places. This module
walks every way through a server script and adds up its `AddExp`, `GiveGold`,
`AddFame` and gifts, so that a test can hold the sentence against them.

    uv run python tools/quest_text/paid.py <quest>     # print both
"""
from __future__ import annotations

import json
import operator
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TASK_IR = ROOT / "data/tasks/task_ir.json"
OBJECTIVES = ROOT / "data/tasks/task_objectives.json"
MONEY = {"AddExp": 0, "GiveGold": 1, "AddFame": 2, "AddNumen": 3, "AddFavor": 4}
GIFTS = {"GiveItem", "GiveTaskItem"}
PROGRESS = {"SetTaskLog", "AddTaskLog", "DeleTaskLog", "DelTaskLog", "SetTaskVar", "DelTaskVar"}
COMPARE = {"==": operator.eq, "<": operator.lt, ">": operator.gt, "<=": operator.le, ">=": operator.ge,
           "<<": operator.lt, ">>": operator.gt, "!=": operator.ne}
# `task_ir/source_line_repairs.rs` pays the money behind this script's `EndIf`.
TRAVELLER = ("行者之路奖励", "GiveGold(860)", 860)
ASCENSIONS = range(5)
# Festivals, trade runs and items: hundreds of branches, and no quest step
# promises what they pay.
LEFT_OUT = ("task\\活动\\", "task\\商旅任务\\", "task\\特殊道具\\", "task\\特殊物品\\", "task\\物品\\")


@dataclass
class Way:
    """One way through a script."""
    pay: list[int] = field(default_factory=lambda: [0] * len(MONEY))
    gifts: list[tuple[str, int]] = field(default_factory=list)
    quests: set[str] = field(default_factory=set)
    known: dict[str, int] = field(default_factory=dict)

    def copy(self) -> "Way":
        return Way(list(self.pay), list(self.gifts), set(self.quests), dict(self.known))

    def key(self) -> tuple:
        return tuple(self.pay), tuple(self.gifts), frozenset(self.quests), frozenset(self.known.items())


def short(script_id: str) -> str:
    return script_id.split("\\")[-1].removesuffix(".txt")


def end_of(lines: list[dict], start: int) -> int:
    depth = 1
    while start < len(lines) and depth:
        depth += {"if": 1, "end_if": -1}.get(lines[start]["op"], 0)
        start += 1
    return start


def step(line: dict, way: Way, script: str, ascension: int) -> None:
    host, arguments = line.get("host_name"), line.get("arguments", [])
    if script == TRAVELLER[0] and line["op"] == "end_if" and line["raw"].endswith(TRAVELLER[1]):
        way.pay[1] += TRAVELLER[2]
    if not arguments:
        return
    first = arguments[0].get("name") or arguments[0].get("value")
    if host in MONEY and isinstance(first, int):
        way.pay[MONEY[host]] += first
    elif host in GIFTS:
        # The second number of `GiveTaskItem` is the class, not a count.
        count = arguments[1].get("value", 1) if host == "GiveItem" and len(arguments) > 1 else 1
        way.gifts.append((str(first).strip(), count))
    elif host in PROGRESS:
        way.quests.add(str(first).strip())
    else:
        for argument in arguments:
            if argument.get("kind") == "variable":
                way.known.pop(argument["name"], None)
        if host == "GetClassLevel":
            way.known[str(first)] = ascension


class Program:
    """One script, walked for a character of one ascension."""

    def __init__(self, script: dict, ascension: int) -> None:
        self.name, self.ascension = short(script["id"]), ascension
        self.entry, self.procedures = script["entry_procedure"], {}
        lines = script["instructions"]
        for name, start in script["procedure_indices"].items():
            end = start + 1
            while end < len(lines) and lines[end]["op"] not in ("proc", "end_proc"):
                end += 1
            self.procedures[name] = lines[start + 1:end]

    def run(self, procedure: str, way: Way, depth: int = 0) -> list[Way]:
        if procedure not in self.procedures or depth > 4:
            return [way]
        done: list[Way] = []
        return self.walk(self.procedures[procedure], [way], done, depth) + done

    def step(self, line: dict, way: Way) -> None:
        step(line, way, self.name, self.ascension)

    def walk(self, lines: list[dict], ways: list[Way], done: list[Way], depth: int) -> list[Way]:
        at = 0
        while at < len(lines) and ways:
            line = lines[at]
            if line["op"] == "return":
                done.extend(ways)
                return []
            if line["op"] == "call":
                ways = merged(after for way in ways for after in self.run(line["target"]["name"], way, depth + 1))
            elif line["op"] == "if":
                end = end_of(lines, at + 1)
                ways = merged(self.branch(line, lines[at + 1:end - 1], ways, done, depth))
                line, at = lines[end - 1], end - 1
            for way in ways:
                self.step(line, way)
            at += 1
        return ways

    def branch(self, line: dict, body: list[dict], ways: list[Way], done: list[Way], depth: int) -> list[Way]:
        name, value, after = line["left"].get("name"), line["right"].get("value"), []
        same = line["operator"]["normalized"] == "=="
        holds = COMPARE[line["operator"]["normalized"]]
        for way in ways:
            known = way.known.get(name) if isinstance(value, int) else None
            if known is None or holds(known, value):
                inside = way.copy()
                if known is None and same and isinstance(value, int):
                    inside.known[name] = value
                after += self.walk(body, [inside], done, depth)
            if known is None or not holds(known, value):
                after.append(way)
        return after


def merged(ways) -> list[Way]:
    """Ways that paid and gave the same are one way."""
    return list({way.key(): way for way in ways}.values())


class Scripts:
    def __init__(self) -> None:
        catalogue = json.loads(TASK_IR.read_text(encoding="utf-8"))
        self.paying = {
            script["id"]: script for script in catalogue["server_scripts"]
            if not script["id"].startswith(LEFT_OUT)
            and any(line.get("host_name") in MONEY or line["raw"].endswith(TRAVELLER[1])
                    for line in script["instructions"])
        }
        # Whatever a script asks for or takes: gifts that belong to a quest.
        self.quest_items = {
            str(line["arguments"][0].get("value")).strip()
            for kind in ("client_scripts", "server_scripts")
            for script in catalogue[kind] for line in script["instructions"]
            if line.get("host_name") in ("GetItem", "TakeItem") and line.get("arguments")
        }
        self.known: dict[int, dict[str, list[Way]]] = {}

    @staticmethod
    def ways(script: dict, ascension: int = 0) -> list[Way]:
        program = Program(script, ascension)
        return [way for way in program.run(program.entry, Way()) if any(way.pay)]

    def of(self, quest: str, ascension: int = 0) -> dict[str, list[Way]]:
        """Script id -> its ways that pay and move this quest."""
        if ascension not in self.known:
            self.known[ascension] = {name: self.ways(script, ascension) for name, script in self.paying.items()}
        found = {name: [way for way in ways if quest in way.quests]
                 for name, ways in self.known[ascension].items()}
        return {name: ways for name, ways in found.items() if ways}


NUMBER = {"exp": r"经验[:：]\s*([\d/]+)", "gold": r"(?:仙币|金钱)[:：]\s*(\d+)", "fame": r"声望[:：]\s*(\d+)",
          "numen": r"元神[:：]\s*(\d+)", "favor": r"好感[:：]\s*(\d+)"}


def promised(text: str) -> tuple[list[int], list[int]]:
    """Experience (one number, or one for each ascension), and the other amounts."""
    found = {name: re.search(pattern, text) for name, pattern in NUMBER.items()}
    exp = [int(part) for part in found["exp"].group(1).split("/")] if found["exp"] else [0]
    others = [found[name] for name in ("gold", "fame", "numen", "favor")]
    return exp, [int(match.group(1)) if match else 0 for match in others]


def quests() -> dict[str, dict]:
    tasks = json.loads(OBJECTIVES.read_text(encoding="utf-8"))["tasks"]
    return {task["id"].strip(): task for task in tasks}


def main() -> int:
    scripts, tasks = Scripts(), quests()
    for name in sys.argv[1:]:
        print(name, tasks[name]["task_type"])
        for row in tasks[name]["steps"]:
            print(f"  text {row['index']}: {row['reward_text']}")
        for script_id, ways in scripts.of(name).items():
            for way in ways:
                print(f"  {short(script_id)}: {way.pay} {way.gifts}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
