#!/usr/bin/env python3
"""Diff the original 仙侣奇缘II server skill files against data/skills JSON.

The original server reads every skill through ``KsSkill::LoadFile``
(GameServer/Src/KsSkill.cpp:45-122) on top of ``KmIniFile``
(blade/src/KmIniFile.cpp:139-230).  This script mirrors those exact rules:

* a line is a key only when its first byte is a printable key character
  (``KmIniFile::IsKeyChar``); indented lines are ignored;
* the key is the raw text before the first ``=`` (no trimming), and empty
  values are never stored;
* the first stored key in a section wins (``FindName`` walks from the head);
* repeated ``[section]`` headers merge into the first section;
* integers use C ``atoi`` (leading whitespace, optional sign, digits).

For combat skills the server reads ``[Init]`` metadata plus the numbered
section matching the skill's current level (``[0]`` = learned but unspent).
Life (作用=20) and catch (作用=19) skills read every level field from
``[Init]`` instead.

Usage::

    uv run python -I tools/parity_audit/skills.py [--check]
        [--original DIR] [--data DIR]

``--check`` exits non-zero when any mismatch is not listed in
``KNOWN_DEVIATIONS``.
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import sys
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DEFAULT_ORIGINAL = REPO.parent / "Usr" / "GameServer" / "Skill"
DEFAULT_DATA = REPO / "data" / "skills"

FUNC_LIVE = 20
FUNC_CATCH = 19

# Original requirement codes (GameMain.cpp:13748, ``m_ReqPro - 1`` against
# m_Profession 0=释家, 1=儒家, 2=道家).
PROFESSION_CODES = {0: "ANY", 1: "释家", 2: "儒家", 3: "道家"}

# (ini key, default, json path) for [Init] fields read by KsSkill::LoadFile.
INIT_FIELDS: tuple[tuple[str, int | str, str], ...] = (
    ("名称", "", "name"),
    ("作用", 0, "func"),
    ("运动", 0, "move_code"),
    ("法术系别", 0, "kind"),
    ("施法对象", 0, "target_code"),
    ("需要职业", 0, "req_profession"),
    ("等级上限", 0, "max_level"),
    ("伤害上限", 0, "damage_cap"),
    ("攻击范围", 64, "attack_range"),
    ("伤害次数", 1, "damage_hits"),
)

# Per-level fields read by KsSkill::LoadFile (KsSkill.cpp:69-120).
SERVER_LEVEL_FIELDS: tuple[tuple[str, str], ...] = (
    ("五行", "wu_xing_code"),
    ("召唤", "summon"),
    ("需要等级", "req_level"),
    ("需要点数", "fight_point_cost"),
    ("需要元神", "req_numen"),
    ("间隔时间", "timing.cooldown"),
    ("持续时间", "timing.duration"),
    ("施法时间", "timing.cast_delay"),
    ("可附加", "appendable"),
    ("百分比", "percent"),
    ("命中", "stat_bonus.bonus_accuracy"),
    ("闪避", "stat_bonus.bonus_dodge"),
    ("生命", "stat_bonus.bonus_life"),
    ("体力", "stat_bonus.bonus_thew"),
    ("法力", "stat_bonus.bonus_mana"),
    ("攻击", "attack.phys"),
    ("法攻", "attack.magic"),
    ("火攻", "attack.fire"),
    ("电攻", "attack.lightning"),
    ("冰攻", "attack.ice"),
    ("毒攻", "attack.poison"),
    ("防御", "defend.phys"),
    ("法防", "defend.magic"),
    ("火防", "defend.fire"),
    ("电防", "defend.lightning"),
    ("冰防", "defend.ice"),
    ("毒防", "defend.poison"),
    ("生命消耗", "costs.life"),
    ("体力消耗", "costs.thew"),
    ("法力消耗", "costs.mana"),
    ("怒气消耗", "costs.dander"),
    ("变速", "effects.speed"),
    ("定身", "effects.fixup"),
    ("眩晕", "effects.faint"),
    ("隐身", "effects.hide"),
    ("瞬移", "effects.move"),
    ("随机飞", "effects.random"),
    ("无冷却", "effects.cool"),
    ("下无冷却", "effects.next_cool"),
    ("会心", "effects.super"),
    ("反隐", "effects.find_hide"),
    ("攻击五行", "effects.attack_wu"),
    ("防御五行", "effects.defend_wu"),
    ("伤害吸收", "effects.suck"),
    ("法代命", "effects.mana_life"),
    ("体代命", "effects.thew_life"),
    ("解除不良", "effects.unchain"),
    ("牺牲召唤", "effects.summon_life"),
    ("转移生命", "effects.trans_life"),
    ("无消耗", "effects.no_expend"),
    ("命中率", "effects.accuracy"),
    ("闪避率", "effects.dodge"),
)

# Client presentation fields that the remake's server consumes for geometry.
# The original server never reads them; they still must equal the source.
CLIENT_LEVEL_FIELDS: tuple[tuple[str, str], ...] = (
    ("速度", "timing.projectile_speed"),
    ("范围", "timing.aoe_range"),
    ("距离", "timing.max_distance"),
)

# Gates the original *client* enforces (blade2/src/KmSkill.cpp:89-92 reads
# them from section [m_Level]; KmSkill::AddPoint at :1522-1550 and
# KmSpc cast checks at KmSpc.cpp:236) but KsSkill::LoadFile never loads.  The
# remake enforces them server-side, so they must still equal the source.
CLIENT_GATE_FIELDS: tuple[tuple[str, str], ...] = (
    ("需要技能", "req_skill"),
    ("技能等级", "req_skill_level"),
    ("需要物品", "req_item"),
)

UNLOCK_FIELDS: tuple[tuple[str, str], ...] = (
    ("需要等级", "req_level"),
    ("需要点数", "fight_point_cost"),
    ("需要元神", "req_numen"),
)

# Documented, reviewed deviations: (skill id, field glob) -> reason.  Keep small.
_NPC_TIMING_REASON = (
    "data/skills was converted from the client skill.big copy; the server copy "
    "differs only in NPC-magic 间隔时间/施法时间, which the original server never "
    "reads for monster magic (DelSpcHurt GameMain.cpp:19229-19274; NPC cadence "
    "is NpcList 法术间隔, GameMain.cpp:12391) - client presentation only"
)
KNOWN_DEVIATIONS: dict[tuple[str, str], str] = {
    ("怪物/火欲轮华", "[[]*].间隔时间"): _NPC_TIMING_REASON,
    ("怪物/火欲轮华", "[[]*].施法时间"): _NPC_TIMING_REASON,
    ("怪物/灭魔神雷", "[[]*].间隔时间"): _NPC_TIMING_REASON,
    ("怪物/灭魔神雷", "[[]*].施法时间"): _NPC_TIMING_REASON,
    ("道家/剑术/002", "[[]10].会心"): (
        "圣地诀 [10] has a blank `会心=` (KmIniFile drops empty values, so 0): "
        "training level 10 granted nothing. Every sibling 会心 passive "
        "(梵圣真意, 大衍天雷) and 圣地诀 [1]..[9] step by one per level, so "
        "level 10 is restored to 10"
    ),
}


def known_reason(row: Mismatch) -> str | None:
    for (skill_id, pattern), reason in KNOWN_DEVIATIONS.items():
        if skill_id == row.skill_id and fnmatch.fnmatchcase(row.field, pattern):
            return reason
    return None


@dataclass(frozen=True)
class Mismatch:
    skill_id: str
    field: str
    original: object
    ours: object

    def render(self) -> str:
        return f"{self.skill_id}: {self.field}: original={self.original!r} ours={self.ours!r}"


def _is_key_char(char: str) -> bool:
    """Mirror KmIniFile::IsKeyChar for the first character of a line."""
    code = ord(char)
    return 33 <= code <= 126 or code >= 0xA1


def parse_original_ini(text: str) -> dict[str, dict[str, str]]:
    """Parse INI text with KmIniFile::InitList semantics."""
    sections: dict[str, dict[str, str]] = {}
    current = ""
    for line in text.replace("\r\n", "\n").replace("\r", "\n").split("\n"):
        if not line:
            continue
        if line[0] == "[":
            name = line[1:].split("]", 1)[0]
            if name:
                current = name
                sections.setdefault(current, {})
            continue
        if not _is_key_char(line[0]) or "=" not in line:
            continue
        key, _, value = line.partition("=")
        if value and current:
            sections.setdefault(current, {}).setdefault(key, value)
    return sections


def atoi(value: str | None) -> int:
    """C atoi: skip leading whitespace, optional sign, then decimal digits."""
    if value is None:
        return 0
    text = value.lstrip(" \t\n\v\f\r")
    sign = 1
    if text[:1] in "+-" and text:
        sign = -1 if text[0] == "-" else 1
        text = text[1:]
    digits = ""
    for char in text:
        if not char.isascii() or not char.isdigit():
            break
        digits += char
    return sign * int(digits) if digits else 0


def get_int(section: dict[str, str] | None, key: str, default: int = 0) -> int:
    if section is None or key not in section:
        return default
    return atoi(section[key])


def get_str(section: dict[str, str] | None, key: str) -> str:
    if section is None:
        return ""
    return section.get(key, "")


def read_text(path: Path) -> str:
    raw = path.read_bytes()
    try:
        return raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        return raw.decode("gb18030")


def json_get(record: dict | None, dotted: str) -> object:
    value: object = record
    for part in dotted.split("."):
        if not isinstance(value, dict):
            return 0
        value = value.get(part, 0)
    return 0 if value in (None, "") else value


def compare_level(
    skill_id: str,
    label: str,
    section: dict[str, str] | None,
    ours: dict | None,
) -> list[Mismatch]:
    mismatches: list[Mismatch] = []
    for key, path in SERVER_LEVEL_FIELDS + CLIENT_LEVEL_FIELDS:
        original = get_int(section, key)
        mine = json_get(ours, path)
        if original != mine:
            mismatches.append(Mismatch(skill_id, f"{label}.{key}", original, mine))
    numen_cost = json_get(ours, "costs.numen")
    if get_int(section, "需要元神") != numen_cost:
        mismatches.append(
            Mismatch(
                skill_id,
                f"{label}.需要元神(costs)",
                get_int(section, "需要元神"),
                numen_cost,
            )
        )
    mismatches += compare_gates(skill_id, label, section, ours)
    return mismatches


def compare_gates(
    skill_id: str, label: str, section: dict[str, str] | None, ours: dict | None
) -> list[Mismatch]:
    mismatches: list[Mismatch] = []
    for key, path in CLIENT_GATE_FIELDS:
        original: object = (
            get_int(section, key) if key == "技能等级" else get_str(section, key)
        )
        mine = json_get(ours, path)
        if original in ("", 0) and mine in ("", 0):
            continue
        if original != mine:
            mismatches.append(Mismatch(skill_id, f"{label}.{key}", original, mine))
    return mismatches


def compare_skill(
    skill_id: str, sections: dict[str, dict[str, str]], ours: dict
) -> list[Mismatch]:
    """Compare one parsed original skill file with one JSON declaration."""
    init = sections.get("Init", {})
    mismatches: list[Mismatch] = []
    for key, default, path in INIT_FIELDS:
        if isinstance(default, str):
            original: object = get_str(init, key)
        else:
            original = get_int(init, key, default)
        mine: object = ours.get(path)
        if path == "func" or path == "target_code":
            mine = atoi(str(mine)) if mine not in (None, "") else 0
        elif path == "req_profession":
            original = PROFESSION_CODES.get(int(original), str(original))
            # An absent 需要职业 converts to "", which the runtime treats as
            # ANY (skills.rs source_profession_matches), like m_ReqPro == 0.
            mine = mine or "ANY"
        if original != mine:
            mismatches.append(Mismatch(skill_id, f"Init.{key}", original, mine))

    function = get_int(init, "作用")
    max_level = get_int(init, "等级上限")
    if function in (FUNC_LIVE, FUNC_CATCH):
        mismatches += compare_level(
            skill_id, "Init(runtime)", init, ours.get("runtime_base")
        )
        return mismatches

    unlock_section = sections.get("0")
    unlock = ours.get("unlock", {})
    for key, path in UNLOCK_FIELDS:
        original = get_int(unlock_section, key)
        if original != json_get(unlock, path):
            mismatches.append(
                Mismatch(skill_id, f"[0].{key}", original, json_get(unlock, path))
            )
    mismatches += compare_gates(skill_id, "[0]", unlock_section, unlock)

    levels = ours.get("levels", [])
    if len(levels) < max_level:
        mismatches.append(Mismatch(skill_id, "levels.count", max_level, len(levels)))
    for level in range(1, max_level + 1):
        ours_level = levels[level - 1] if level - 1 < len(levels) else None
        mismatches += compare_level(
            skill_id, f"[{level}]", sections.get(str(level)), ours_level
        )
    return mismatches


def source_relative(ours: dict) -> str | None:
    source = str(ours.get("_source", ""))
    marker = "/Skill/"
    if marker not in source:
        return None
    return source.split(marker, 1)[1]


def audit(original_root: Path, data_root: Path) -> tuple[list[Mismatch], list[str]]:
    mismatches: list[Mismatch] = []
    notes: list[str] = []
    seen: set[str] = set()
    for path in sorted(data_root.glob("*/*.json")):
        ours = json.loads(path.read_text(encoding="utf-8"))
        relative = source_relative(ours)
        skill_id = str(ours.get("id", path.stem))
        if relative is None:
            mismatches.append(
                Mismatch(skill_id, "_source", "<Skill/...>", ours.get("_source"))
            )
            continue
        seen.add(relative)
        original_path = original_root / relative
        if not original_path.is_file():
            mismatches.append(Mismatch(skill_id, "file", "<missing>", relative))
            continue
        sections = parse_original_ini(read_text(original_path))
        mismatches += compare_skill(skill_id, sections, ours)
    for original_path in sorted(original_root.rglob("*.txt")):
        relative = original_path.relative_to(original_root).as_posix()
        if relative not in seen:
            notes.append(f"original skill without JSON declaration: {relative}")
    return mismatches, notes


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--original", type=Path, default=DEFAULT_ORIGINAL)
    parser.add_argument("--data", type=Path, default=DEFAULT_DATA)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)

    mismatches, notes = audit(args.original, args.data)
    unexpected = [row for row in mismatches if known_reason(row) is None]
    for row in mismatches:
        suffix = "  [known deviation]" if known_reason(row) else ""
        print(row.render() + suffix)
    for note in notes:
        print(f"note: {note}")
    print(
        f"{len(mismatches)} mismatches ({len(unexpected)} unexpected), "
        f"{len(notes)} unmapped original files"
    )
    if args.check and unexpected:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
