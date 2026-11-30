#!/usr/bin/env python3
"""Diff the original 仙侣奇缘II crafting and gathering tables against our JSON.

Original readers (all on top of ``KmIniFile``, blade/src/KmIniFile.cpp:145-372):

* recipes 头戴/腕戴/身穿/脚穿/武器 (``Make``), 烹饪/酿酒/制药/炼丹 (``Medicine``)
  and 合成 (``Combined``): GameServer/Src/GameMain.cpp:14770-15123.  Each
  recipe reads ``种类`` (default 1), ``等级`` (default 0) and rows
  ``材料j`` (default "") / ``数量j`` (default 1) for ``j = 1..种类``;
* 分解 (``Decompose``, GameMain.cpp:14975-15055): ``种类`` must exist, rows
  ``材料j`` / ``机率j`` (default 1) / ``数量j`` (default 1);
* 精炼 (``Epurate``, GameMain.cpp:15127-15225): ``[材料]``/``[宝石]`` keys
  ``1..4`` (default 1) and ``机率`` (default 1);
* 镶嵌 (``Enchase``, GameMain.cpp:15227-15350): ``种类``/``等级``/``属性``;
* 炼化 (``CombRefine``, GameMain.cpp:15378-15470) and 升华 (``CombSublime``,
  GameMain.cpp:15472-15565): ``金钱N``/``元神N``/``等级N``/``强化N``/
  ``宠物等级N`` (``GetInt`` default 0; ``宠物等级`` default 1);
* gathering tables Data/{DigItem,GetItem,PeelItem}.txt
  (``SendSpcExploreItem``/``SendSpcPeelItem``, GameMain.cpp:15816-16073):
  every key in file order is walked with ``GmRandom(1,10000) > StrToIntDef(v,
  100)``; the ``等级`` key is consumed like a row and then skipped.

KmIniFile rules mirrored here: a key line must start with a printable key
byte (indented lines are ignored), the key is the raw text before the first
``=``, empty values are dropped, repeated ``[section]`` headers merge into the
first one, duplicate keys are kept in order but lookups return the first one,
and integers use C ``atoi``.

Documented runtime deviations (``data/items/recipe_fixes.json`` and
``data/gathering/herb_additions.json``, both from
docs/potion-scaling-design.md section 6.3) are reported as deviations and are
allowlisted in ``KNOWN_DEVIATIONS``.

Usage::

    uv run python -I tools/parity_audit/crafting.py [--check]
        [--original DIR] [--data DIR] [--items FILE]

``--check`` exits non-zero when any mismatch is not in ``KNOWN_DEVIATIONS``.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[2]
WORKSPACE = REPO.parent
DEFAULT_ORIGINAL = WORKSPACE / "Usr" / "GameServer"
DEFAULT_DATA = REPO / "data"
DEFAULT_ITEMS = WORKSPACE / "xlqy3" / "data" / "items" / "catalogue.json"

# ``TMainForm::GetLiveSkill`` (GameMain.cpp:14696-14705) and ``GetIni``.
RECIPE_FILES: dict[int, str] = {
    0: "头戴",
    1: "腕戴",
    2: "身穿",
    3: "脚穿",
    4: "武器",
    5: "烹饪",
    6: "酿酒",
    7: "制药",
    8: "炼丹",
    9: "合成",
}
LIVE_SKILLS: tuple[str, ...] = (
    "造帽子",
    "造护腕",
    "造衣物",
    "制造鞋",
    "造武器",
    "烹饪",
    "酿酒",
    "制药",
    "炼丹",
    "合成",
    "分解",
    "精炼",
    "镶嵌",
    "认主",
    "炼化",
    "升华",
    "复活",
    "驯化",
    "修理",
    "鉴定",
    "销毁",
)
GATHER_TABLES: dict[str, str] = {
    "dig": "DigItem.txt",
    "gather": "GetItem.txt",
    "peel": "PeelItem.txt",
}
GATHER_SKILL_FILES: dict[str, str] = {"dig": "挖矿", "gather": "采集", "peel": "剥取"}
# Client 仙侣助手 copies (GameClient/Src/Assistant.cpp:83-85).
ASSISTANT_TABLES: dict[str, str] = {
    "dig": "挖矿.txt",
    "gather": "采集.txt",
    "peel": "剥取.txt",
}

# Server constants that come from C++ code or GameServer.ini defaults.
SOURCE_CONTRACT: dict[str, object] = {
    # GameMain.cpp:14781 (and Medicine/Combined/Decompose): ``>= 32``.
    "craft_container_slots": 32,
    # Skill/生活/*.txt 等级上限 and AddLiveExp ``m_Level >= m_MaxLevel``.
    "life_skill_level_cap": 10,
    # GameMain.cpp:231 ``炼化物品等级`` default 3 (absent from GameServer.ini).
    "refinement_player_level_per_score": 3,
    # GameMain.cpp:15024 ``GmRandom(1, 10000) <  Odds``.
    "decomposition_roll_min": 1,
    "decomposition_roll_max": 10000,
    "decomposition_comparison": "roll < odds",
    # GameMain.cpp:15186 ``GmRandom(1, 100) <=  Odds``.
    "epuration_roll_min": 1,
    "epuration_roll_max": 100,
    "epuration_comparison": "roll <= odds",
}
GATHER_CONTRACT: dict[str, object] = {
    # GameMain.cpp:15843 / 15978.
    "range_x": 128,
    "range_y": 64,
    # GameMain.cpp:230 ``生活技能等级`` default 10 (absent from GameServer.ini).
    "life_skill_level_multiplier": 10,
    # GameMain.cpp:15952-15957 ``--Npc->m_Life`` on a miss.
    "failed_attempt_consumes_life": True,
    "successful_key_moves_to_tail": True,
}

# Mismatch keys that are deliberate, documented product decisions.
_POTION_DOC = "docs/potion-scaling-design.md section 6.3 (user decision 2026-11-16)"
KNOWN_DEVIATIONS: dict[tuple[str, str], str] = {
    **{
        (
            "recipe_fix",
            f"{action}:{name}",
        ): f"data/items/recipe_fixes.json; {_POTION_DOC}"
        for action, name in (
            (7, "天王保命丹"),
            (7, "生生造化丹"),
            (6, "参灵兽王酒"),
            (6, "龙虎宝酒"),
            (6, "仙缘酒"),
            (6, "四相酒"),
            (8, "益元丹"),
            (8, "七彩仙丹"),
        )
    },
    **{
        (
            "gather_addition",
            f"{table}:{item}",
        ): f"data/gathering/herb_additions.json; {_POTION_DOC}"
        for table, item in (
            ("六级药草", "鹿茸"),
            ("六级药草", "牛黄"),
            ("六级药草", "黄芩"),
            ("六级药草", "三界水"),
            ("七级药草", "冬虫夏草"),
            ("七级药草", "蒴翟叶"),
            ("七级药草", "王不留行"),
            ("七级药草", "犀角"),
        )
    },
}


# ---------------------------------------------------------------------------
# KmIniFile mirror
# ---------------------------------------------------------------------------


@dataclass
class IniSection:
    name: str
    line: int
    keys: list[tuple[str, str, int]] = field(default_factory=list)

    def first(self, key: str) -> str | None:
        for name, value, _line in self.keys:
            if name == key:
                return value
        return None

    def get_int(self, key: str, default: int) -> int:
        value = self.first(key)
        return default if value is None else c_atoi(value)

    def get_str(self, key: str, default: str = "") -> str:
        value = self.first(key)
        return default if value is None else value

    def has(self, key: str) -> bool:
        return self.first(key) is not None


@dataclass
class IniFile:
    sections: dict[str, IniSection] = field(default_factory=dict)

    def get(self, name: str) -> IniSection | None:
        return self.sections.get(name)


def _is_key_char(char: str) -> bool:
    """``KmIniFile::IsKeyChar`` on the first byte (decoded text: non-ASCII ok)."""
    code = ord(char)
    return 33 <= code <= 126 or code >= 0x80


def parse_ini(text: str) -> IniFile:
    """Parse INI text with ``KmIniFile::InitList`` semantics."""
    ini = IniFile()
    current = ""
    for line_number, line in enumerate(re.split(r"\r\n|\n\r|\r|\n", text), 1):
        line = line.removeprefix("﻿")
        if not line:
            continue
        if line.startswith("["):
            end = line.find("]", 1)
            current = line[1:] if end < 0 else line[1:end]
            if current and current not in ini.sections:
                ini.sections[current] = IniSection(current, line_number)
            continue
        if not _is_key_char(line[0]) or "=" not in line:
            continue
        key, value = line.split("=", 1)
        if value and current:
            ini.sections[current].keys.append((key, value, line_number))
    return ini


def c_atoi(value: str) -> int:
    match = re.match(r"[ \t\n\v\f\r]*([+-]?\d+)", value)
    return int(match.group(1)) if match else 0


def str_to_int_def(value: str, default: int) -> int:
    """Delphi ``StrToIntDef``: leading blanks allowed, trailing junk -> default."""
    match = re.fullmatch(r" *([+-]?\d+)", value)
    return int(match.group(1)) if match else default


def read_text(path: Path) -> str:
    raw = path.read_bytes()
    for encoding in ("utf-8-sig", "gb18030"):
        try:
            return raw.decode(encoding)
        except UnicodeDecodeError:
            pass
    raise ValueError(f"cannot decode {path}")


def load_ini(path: Path) -> IniFile:
    return parse_ini(read_text(path))


# ---------------------------------------------------------------------------
# Original expectations
# ---------------------------------------------------------------------------


def expected_recipe(section: IniSection) -> dict[str, Any]:
    kind = section.get_int("种类", 1)
    return {
        "level": section.get_int("等级", 0),
        "ingredients": [
            (section.get_str(f"材料{j}", ""), section.get_int(f"数量{j}", 1))
            for j in range(1, kind + 1)
        ],
    }


def expected_decomposition(section: IniSection) -> list[tuple[str, int, int]] | None:
    if not section.has("种类"):
        return None
    kind = section.get_int("种类", 1)
    return [
        (
            section.get_str(f"材料{j}", ""),
            section.get_int(f"数量{j}", 1),
            section.get_int(f"机率{j}", 1),
        )
        for j in range(1, kind + 1)
    ]


def indexed(section: IniSection, prefix: str) -> dict[str, int]:
    values: dict[str, int] = {}
    pattern = re.compile(re.escape(prefix) + r"([1-9]\d*)")
    for key, value, _line in section.keys:
        match = pattern.fullmatch(key)
        if match and match.group(1) not in values:
            values[match.group(1)] = c_atoi(value)
    return values


def expected_gather_table(section: IniSection) -> dict[str, Any]:
    return {
        "required_level": section.get_int("等级", 0),
        "entries": [
            (key, str_to_int_def(value, 100), key == "等级")
            for key, value, _ in section.keys
        ],
    }


def gbk_len(text: str) -> int:
    return len(text.encode("gb18030"))


# ---------------------------------------------------------------------------
# Diff
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Mismatch:
    category: str
    subject: str
    detail: str
    original: object = None
    ours: object = None

    def key(self) -> tuple[str, str]:
        return (self.category, self.subject)


def _ours_ingredients(rows: list[dict[str, Any]]) -> list[tuple[str, int]]:
    return [(row["item_name"], row["quantity"]) for row in rows]


def diff_recipes(
    action: int, ini: IniFile, ours: list[dict[str, Any]], kinds: dict[str, int]
) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_name = {
        row["source_section"]: row for row in ours if row["action"] == action
    }
    for name, section in ini.sections.items():
        subject = f"{action}:{name}"
        expected = expected_recipe(section)
        row = ours_by_name.pop(name, None)
        if row is None:
            out.append(
                Mismatch("recipe_missing", subject, "recipe absent from crafting.json")
            )
            continue
        if row["output"]["item_name"] != name or row["output"].get("quantity", 1) != 1:
            out.append(
                Mismatch("recipe_output", subject, "output", (name, 1), row["output"])
            )
        if row["required_skill_level"] != expected["level"]:
            out.append(
                Mismatch(
                    "recipe_level",
                    subject,
                    "等级",
                    expected["level"],
                    row["required_skill_level"],
                )
            )
        if row.get("required_skill", "") != (
            LIVE_SKILLS[action] if action <= 8 else ""
        ):
            out.append(
                Mismatch(
                    "recipe_skill",
                    subject,
                    "GetLiveSkill",
                    LIVE_SKILLS[action],
                    row.get("required_skill"),
                )
            )
        ours_rows = _ours_ingredients(row["ingredients"])
        if ours_rows != expected["ingredients"]:
            out.append(
                Mismatch(
                    "recipe_ingredients",
                    subject,
                    "材料/数量 rows 1..种类",
                    expected["ingredients"],
                    ours_rows,
                )
            )
        if gbk_len(name) > 17:
            out.append(
                Mismatch(
                    "recipe_name_truncated",
                    subject,
                    "GmStrLCopy(m_DispName, name, 18) truncates the output name",
                    gbk_len(name),
                )
            )
        if action <= 4 and kinds:
            for material, _ in expected["ingredients"]:
                if material and material not in kinds:
                    out.append(
                        Mismatch("recipe_unknown_item", subject, "material", material)
                    )
    for name in ours_by_name:
        out.append(
            Mismatch("recipe_extra", f"{action}:{name}", "recipe not in original file")
        )
    return out


def diff_decomposition(
    ini: IniFile, ours: list[dict[str, Any]], kinds: dict[str, int]
) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_name = {row["source_section"]: row for row in ours}
    for name, section in ini.sections.items():
        expected = expected_decomposition(section)
        row = ours_by_name.pop(name, None)
        if expected is None:
            if row is not None:
                out.append(Mismatch("decompose_extra", name, "section has no 种类"))
            continue
        if row is None:
            out.append(Mismatch("decompose_missing", name, "absent from crafting.json"))
            continue
        ours_rows = [
            (r["item_name"], r["quantity"], r["odds_out_of_10000"])
            for r in row["outputs_in_roll_order"]
        ]
        if ours_rows != expected:
            out.append(
                Mismatch("decompose_rows", name, "材料/数量/机率", expected, ours_rows)
            )
        # Decompose (GameMain.cpp:15020-15046) still rolls every row; an empty
        # 材料j only loses (odds default 1, ``roll < 1``).  crafting.rs
        # ``decompose`` mirrors that and rejects a rule only when a *named*
        # output row is unavailable.
        named_unavailable = [
            r["item_name"]
            for r in row["outputs_in_roll_order"]
            if r["item_name"] and not r.get("available", True)
        ]
        if (
            not row.get("available", True)
            and named_unavailable
            and any(m and odds > 1 for m, _, odds in expected)
        ):
            out.append(
                Mismatch(
                    "decompose_rule_disabled",
                    name,
                    "original still rolls the non-empty rows; ours yields nothing",
                    [r for r in expected if r[0]],
                    "rule unavailable",
                )
            )
        for material, _quantity, _odds in expected:
            kind = kinds.get(material)
            if kind is not None and kind >= 11:
                # InitItemData clears class/quality for kind >= ITEM_FOOD
                # (KsItem.cpp:247-251); ours copies the input's class/quality.
                out.append(
                    Mismatch(
                        "decompose_output_kind",
                        f"{name}:{material}",
                        "output kind >= ITEM_FOOD keeps input class/quality in ours",
                        kind,
                    )
                )
    for name in ours_by_name:
        out.append(Mismatch("decompose_extra", name, "rule not in original file"))
    return out


def diff_epuration(ini: IniFile, ours: list[dict[str, Any]]) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_section = {row["source_section"]: row for row in ours}
    for family in ("材料", "宝石"):
        section = ini.get(family)
        row = ours_by_section.get(family)
        if section is None or row is None:
            out.append(
                Mismatch("epurate_family", family, "missing", section is not None, row)
            )
            continue
        expected = {str(q): section.get_int(str(q), 1) for q in range(1, 5)}
        got = {
            str(q): row["requirements_by_target_quality"].get(str(q))
            for q in range(1, 5)
        }
        if expected != got:
            out.append(Mismatch("epurate_requirements", family, "1..4", expected, got))
        odds = section.get_int("机率", 1)
        if row["success_odds_percent"] != odds:
            out.append(
                Mismatch(
                    "epurate_odds", family, "机率", odds, row["success_odds_percent"]
                )
            )
    return out


def diff_enchantments(ini: IniFile, ours: list[dict[str, Any]]) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_name = {row["name"]: row for row in ours}
    for name, section in ini.sections.items():
        row = ours_by_name.pop(name, None)
        if row is None:
            out.append(Mismatch("enchase_missing", name, "absent from crafting.json"))
            continue
        expected = expected_recipe(section)
        if row["required_player_level"] != expected["level"]:
            out.append(
                Mismatch(
                    "enchase_level",
                    name,
                    "等级",
                    expected["level"],
                    row["required_player_level"],
                )
            )
        flag = section.get_int("属性", 0)
        if row["appearance_flag"] != flag:
            out.append(
                Mismatch("enchase_flag", name, "属性", flag, row["appearance_flag"])
            )
        ours_rows = _ours_ingredients(row["ingredients"])
        if ours_rows != expected["ingredients"]:
            out.append(
                Mismatch(
                    "enchase_ingredients",
                    name,
                    "材料/数量",
                    expected["ingredients"],
                    ours_rows,
                )
            )
    for name in ours_by_name:
        out.append(Mismatch("enchase_extra", name, "rule not in original file"))
    return out


def _diff_indexed(
    category: str,
    family: str,
    section: IniSection,
    row: dict[str, Any],
    fields: tuple[tuple[str, str], ...],
) -> list[Mismatch]:
    out = []
    for prefix, json_key in fields:
        expected = indexed(section, prefix)
        got = {k: v for k, v in row.get(json_key, {}).items()}
        if expected != got:
            out.append(
                Mismatch(category, f"{family}:{prefix}", json_key, expected, got)
            )
    return out


def diff_refinement(ini: IniFile, ours: list[dict[str, Any]]) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_section = {row["source_section"]: row for row in ours}
    for family in ("材料", "宝石", "装备"):
        section = ini.get(family)
        row = ours_by_section.get(family)
        if section is None or row is None:
            out.append(
                Mismatch("refine_family", family, "missing", section is not None, row)
            )
            continue
        out += _diff_indexed(
            "refine_values",
            family,
            section,
            row,
            (
                ("金钱", "gold_by_target_score"),
                ("元神", "numen_by_target_score"),
                ("等级", "level_multipliers"),
                ("强化", "enchant_multipliers"),
            ),
        )
    return out


def diff_sublimation(ini: IniFile, ours: dict[str, Any] | None) -> list[Mismatch]:
    section = ini.get("宠物")
    if section is None or ours is None:
        return [
            Mismatch("sublime_family", "宠物", "missing", section is not None, ours)
        ]
    return _diff_indexed(
        "sublime_values",
        "宠物",
        section,
        ours,
        (
            ("宠物等级", "pet_level_by_target_score"),
            ("金钱", "gold_by_target_score"),
            ("元神", "numen_by_target_score"),
        ),
    )


def diff_gather_tables(
    category_id: str, ini: IniFile, ours_tables: list[dict[str, Any]]
) -> list[Mismatch]:
    out: list[Mismatch] = []
    ours_by_name = {table["name"]: table for table in ours_tables}
    for name, section in ini.sections.items():
        subject = f"{category_id}:{name}"
        expected = expected_gather_table(section)
        table = ours_by_name.pop(name, None)
        if table is None:
            out.append(
                Mismatch("gather_table_missing", subject, "absent from our catalogue")
            )
            continue
        if table["required_level"] != expected["required_level"]:
            out.append(
                Mismatch(
                    "gather_level",
                    subject,
                    "等级",
                    expected["required_level"],
                    table["required_level"],
                )
            )
        got = [(e["name"], e["value"], e["is_level"]) for e in table["entries"]]
        if got != expected["entries"]:
            out.append(
                Mismatch(
                    "gather_entries",
                    subject,
                    "ordered key walk",
                    expected["entries"],
                    got,
                )
            )
    for name in ours_by_name:
        out.append(
            Mismatch("gather_table_extra", f"{category_id}:{name}", "not in original")
        )
    return out


def diff_assistant_levels(
    category_id: str, server: IniFile, assistant: IniFile
) -> list[Mismatch]:
    """Informational: the client 仙侣助手 copy vs the server table levels."""
    out = []
    for name, section in server.sections.items():
        mirror = assistant.get(name)
        level = section.get_int("等级", 0)
        if mirror is None:
            out.append(
                Mismatch(
                    "info_assistant_missing",
                    f"{category_id}:{name}",
                    "server table has no client 仙侣助手 copy",
                    level,
                )
            )
        elif mirror.get_int("等级", 0) != level:
            out.append(
                Mismatch(
                    "info_assistant_level",
                    f"{category_id}:{name}",
                    "client Item/*.txt 等级 differs from server Data table",
                    level,
                    mirror.get_int("等级", 0),
                )
            )
    return out


def diff_contract(
    contract: dict[str, Any], expected: dict[str, object], label: str
) -> list[Mismatch]:
    return [
        Mismatch(f"{label}_contract", key, "constant", value, contract.get(key))
        for key, value in expected.items()
        if contract.get(key) != value
    ]


def diff_recipe_fixes(
    fixes: list[dict[str, Any]], recipe_inis: dict[int, IniFile]
) -> list[Mismatch]:
    out = []
    for fix in fixes:
        action = fix["action"]
        name = fix["source_section"]
        subject = f"{action}:{name}"
        section = recipe_inis[action].get(name)
        if section is None:
            out.append(
                Mismatch("recipe_fix_stale", subject, "section missing in original")
            )
            continue
        source = [material for material, _ in expected_recipe(section)["ingredients"]]
        if source != fix["source_ingredients"]:
            out.append(
                Mismatch(
                    "recipe_fix_stale",
                    subject,
                    "source_ingredients",
                    source,
                    fix["source_ingredients"],
                )
            )
        replacement = [(row["item"], row["quantity"]) for row in fix["ingredients"]]
        out.append(
            Mismatch(
                "recipe_fix",
                subject,
                f"runtime replaces {fix['defect']}: {fix['reason']}",
                (name, expected_recipe(section)["ingredients"]),
                (fix["output"], replacement),
            )
        )
    return out


def diff_gather_additions(
    additions: list[dict[str, Any]], gather_ini: IniFile
) -> list[Mismatch]:
    out = []
    for row in additions:
        subject = f"{row['table']}:{row['item']}"
        section = gather_ini.get(row["table"])
        if section is None:
            out.append(
                Mismatch("gather_addition_stale", subject, "table missing in original")
            )
            continue
        if section.has(row["item"]):
            out.append(
                Mismatch("gather_addition_stale", subject, "item already in original")
            )
        out.append(
            Mismatch(
                "gather_addition",
                subject,
                "runtime inserts a reward row after 等级",
                None,
                row["value"],
            )
        )
    return out


def sha256_variants(path: Path) -> set[str]:
    """Hashes of the file as-is and with CRLF line endings.

    The workspace copies were re-saved with LF endings after our exporters
    pinned the CRLF bytes; content equality is what matters here.
    """
    raw = path.read_bytes()
    crlf = raw.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
    return {hashlib.sha256(raw).hexdigest(), hashlib.sha256(crlf).hexdigest()}


def audit(original: Path, data: Path, items_path: Path) -> list[Mismatch]:
    crafting = json.loads((data / "items" / "crafting.json").read_text("utf-8"))
    gathering = json.loads((data / "gathering" / "catalogue.json").read_text("utf-8"))
    peeling = json.loads((data / "gathering" / "peeling.json").read_text("utf-8"))
    fixes = json.loads((data / "items" / "recipe_fixes.json").read_text("utf-8"))
    additions = json.loads(
        (data / "gathering" / "herb_additions.json").read_text("utf-8")
    )
    kinds: dict[str, int] = {}
    if items_path.is_file():
        catalogue = json.loads(items_path.read_text("utf-8"))
        kinds = {item["name"]: item["kind"]["source_id"] for item in catalogue["items"]}

    item_dir = original / "Item"
    mismatches: list[Mismatch] = []

    # Source pins: our generated data must still point at these exact files.
    pinned = [
        *(row["server"] for row in crafting["sources"]["recipe_files"]),
        *(row["server"] for row in crafting["sources"]["special_files"]),
        *(c["source"] for c in gathering["categories"]),
        peeling["category"]["source"],
    ]
    for pin in pinned:
        path = original.parent.parent / pin["path"]
        if not path.is_file() or pin["sha256"] not in sha256_variants(path):
            mismatches.append(
                Mismatch("source_sha", pin["path"], "sha256 drift", pin["sha256"])
            )

    recipe_inis = {
        action: load_ini(item_dir / f"{stem}.txt")
        for action, stem in RECIPE_FILES.items()
    }
    for action, ini in recipe_inis.items():
        mismatches += diff_recipes(action, ini, crafting["recipes"], kinds)
    mismatches += diff_recipe_fixes(fixes["fixes"], recipe_inis)
    mismatches += diff_decomposition(
        load_ini(item_dir / "分解.txt"), crafting["decomposition"], kinds
    )
    mismatches += diff_epuration(load_ini(item_dir / "精炼.txt"), crafting["epuration"])
    mismatches += diff_enchantments(
        load_ini(item_dir / "镶嵌.txt"), crafting["enchantments"]
    )
    mismatches += diff_refinement(
        load_ini(item_dir / "炼化.txt"), crafting["refinement"]
    )
    mismatches += diff_sublimation(
        load_ini(item_dir / "升华.txt"), crafting.get("sublimation")
    )
    mismatches += diff_contract(crafting["contract"], SOURCE_CONTRACT, "craft")
    mismatches += diff_contract(
        gathering["source_contract"]["server_completion"], GATHER_CONTRACT, "gather"
    )

    # Life skills: 等级上限 and the skill display name GetLiveSkill looks up.
    skill_dir = original / "Skill" / "生活"
    for skill in crafting["life_skills"]:
        section = load_ini(skill_dir / f"{skill['file_stem']}.txt").get("Init")
        cap = section.get_int("等级上限", 0) if section else None
        if cap != skill["max_level"]:
            mismatches.append(
                Mismatch(
                    "life_skill_cap", skill["name"], "等级上限", cap, skill["max_level"]
                )
            )
    for action, stem in RECIPE_FILES.items():
        if action > 8:
            continue
        section = load_ini(skill_dir / f"{stem}.txt").get("Init")
        name = section.get_str("名称") if section else None
        if name != LIVE_SKILLS[action]:
            mismatches.append(
                Mismatch(
                    "life_skill_name",
                    stem,
                    "名称 vs GetLiveSkill",
                    LIVE_SKILLS[action],
                    name,
                )
            )

    categories = {c["id"]: c for c in gathering["categories"]}
    categories["peel"] = peeling["category"]
    data_dir = original / "Data"
    gather_inis = {
        cid: load_ini(data_dir / name) for cid, name in GATHER_TABLES.items()
    }
    for cid, ini in gather_inis.items():
        category = categories[cid]
        mismatches += diff_gather_tables(cid, ini, category["tables"])
        section = load_ini(skill_dir / f"{GATHER_SKILL_FILES[cid]}.txt").get("Init")
        ready = section.get_int("施法时间", 0) if section else None
        if ready != category["ready_seconds"]:
            mismatches.append(
                Mismatch(
                    "gather_ready", cid, "施法时间", ready, category["ready_seconds"]
                )
            )
        name = section.get_str("名称") if section else None
        if name != category["skill_display_name"]:
            mismatches.append(
                Mismatch(
                    "gather_skill_name",
                    cid,
                    "名称",
                    name,
                    category["skill_display_name"],
                )
            )
        mismatches += diff_assistant_levels(
            cid, ini, load_ini(item_dir / ASSISTANT_TABLES[cid])
        )
    mismatches += diff_gather_additions(additions["additions"], gather_inis["gather"])
    return mismatches


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--original", type=Path, default=DEFAULT_ORIGINAL)
    parser.add_argument("--data", type=Path, default=DEFAULT_DATA)
    parser.add_argument("--items", type=Path, default=DEFAULT_ITEMS)
    args = parser.parse_args(argv)

    mismatches = audit(args.original, args.data, args.items)
    info = [m for m in mismatches if m.category.startswith("info_")]
    real = [m for m in mismatches if not m.category.startswith("info_")]
    unexpected = [m for m in real if m.key() not in KNOWN_DEVIATIONS]
    for row in real:
        tag = "KNOWN" if row.key() in KNOWN_DEVIATIONS else "MISMATCH"
        print(f"[{tag}] {row.category} {row.subject}: {row.detail}")
        if row.original is not None or row.ours is not None:
            print(f"    original: {row.original!r}")
            print(f"    ours:     {row.ours!r}")
    for row in info:
        print(
            f"[INFO] {row.category} {row.subject}: {row.detail} {row.original!r} -> {row.ours!r}"
        )
    stale = [key for key in KNOWN_DEVIATIONS if key not in {m.key() for m in real}]
    for key in stale:
        print(f"[STALE-ALLOWLIST] {key[0]} {key[1]}")
    print(
        f"summary: {len(real)} deviations ({len(real) - len(unexpected)} known, "
        f"{len(unexpected)} unexpected), {len(info)} info, {len(stale)} stale allowlist"
    )
    if args.check and (unexpected or stale):
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
