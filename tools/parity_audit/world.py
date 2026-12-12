"""World-data parity audit against the original 仙侣奇缘II server and client data.

Compares the converted data the Rust server loads with the selected Windows
sources, using the original loader semantics:

* ``KmIniFile::InitList`` (blade/src/KmIniFile.cpp): a line is a key only when
  its first byte is printable; empty values are dropped; repeated sections
  merge; repeated keys are kept in order, and ``GetInt``/``GetString`` read
  the first one.
* ``LoadMapNpc`` (GameMain.cpp:2622): a ``MapList.txt`` row spawns
  ``StrToIntDef(value, 1)`` monsters only when ``NpcList.txt`` has the section.
* ``GetNpcData`` (GameMain.cpp:12361): stat defaults and the respawn floor
  ``max(复活时间, 60, 类别 * 3600)``.
* ``NpcDropItem`` / ``NpcDropTaskItem`` (GameMain.cpp:5524/5621): denominator
  ``StrToIntDef(value, 100)``.
* ``RecvBuyItem`` / ``RecvBuyShopItem`` (GameMain.cpp:2860/18615): gold shops
  sell ItemList ``出售`` items with ``价格 > 0`` that are not ShopItem
  sections; the cash shop reads ShopItem ``价格/类别/品质/五行/认主/属性/有效期``.
* Map traps: the original *client* detects traps from its own (patched) map
  files and sends ``NM_RUN_SCRIPT``; ``RecvRunScript`` (GameMain.cpp:8354)
  runs whatever script the client names.  The server ``.map`` traps only feed
  ``SpcInTrap``.  Trap scripts are parsed for ``LoadMap``/``Stand``,
  ``GetClassLevel``/``GetGold`` guards.

Usage::

    uv run python -I tools/parity_audit/world.py [--check] [--client-dir DIR]

``--check`` exits 1 when any mismatch is not covered by ``KNOWN_DEVIATIONS``.
This is a test/audit tool; it never serves data.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DEFAULT_SOURCE = REPO.parent / "Usr" / "GameServer"

# Documented, intentional differences. Each key is a mismatch id printed by
# this tool; the value says why the deviation is accepted. (强化宝石 at the
# 符纸道人 shops is a user decision injected at runtime by
# server/src/shop/enhancement_sales.rs, so shops.json itself stays source-exact
# and needs no entry here.)
KNOWN_DEVIATIONS: dict[str, str] = {
    "cash-item:宠物忠诚卷轴": "Owner request 2026-12-11: 宠物自动复活卷轴 (remake extension item, data/items/extension_items.json) replaces 宠物忠诚卷轴 in shops.json and every reward; owned scrolls are renamed on save load (docs/pet-mount-progression.md §11)",
    "cash-item:宠物自动复活卷轴": "Owner request 2026-12-11: 宠物自动复活卷轴 (remake extension item, data/items/extension_items.json) replaces 宠物忠诚卷轴 in shops.json and every reward; owned scrolls are renamed on save load (docs/pet-mount-progression.md §11)",
    "shop-available:cash/藏珍阁/卷轴:宠物自动复活卷轴": "Owner request 2026-12-11: 宠物自动复活卷轴 (remake extension item, data/items/extension_items.json) replaces 宠物忠诚卷轴 in shops.json and every reward; owned scrolls are renamed on save load (docs/pet-mount-progression.md §11)",
    "shop-extra:cash/藏珍阁/卷轴:宠物自动复活卷轴": "Owner request 2026-12-11: 宠物自动复活卷轴 (remake extension item, data/items/extension_items.json) replaces 宠物忠诚卷轴 in shops.json and every reward; owned scrolls are renamed on save load (docs/pet-mount-progression.md §11)",
    "shop-missing:cash/藏珍阁/卷轴:宠物忠诚卷轴": "Owner request 2026-12-11: 宠物自动复活卷轴 (remake extension item, data/items/extension_items.json) replaces 宠物忠诚卷轴 in shops.json and every reward; owned scrolls are renamed on save load (docs/pet-mount-progression.md §11)",
    "extension-icon:灵泉露": "Owner request 2026-12-11: the 灵兽谷 gems 灵泉露 and 兽魂石 (remake extension items copying 强化宝石) no longer share its icon; each shows another existing original icon (灵泉露: 玛瑙结晶, 兽魂石: 定海神珠) through the extension item 'icon' field in data/items/extension_items.json (docs/pet-mount-progression.md §1)",
    "extension-icon:兽魂石": "Owner request 2026-12-11: the 灵兽谷 gems 灵泉露 and 兽魂石 (remake extension items copying 强化宝石) no longer share its icon; each shows another existing original icon (灵泉露: 玛瑙结晶, 兽魂石: 定海神珠) through the extension item 'icon' field in data/items/extension_items.json (docs/pet-mount-progression.md §1)",
    "trap-client-only:万邪岭:\\trap\\西北\\万邪岭-泰山.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-server-only:太湖:\\trap\\华东\\太湖\\余杭县.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:巫山秘道:\\trap\\华中\\巫山秘道\\巫山.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-server-only:巫山秘道:\\trap\\华中\\桐柏山秘道\\桐柏山.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:滇池:\\trap\\西南\\滇池-池底.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:滇池:\\trap\\西南\\滇池-竹林.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:滇池池底:\\trap\\西南\\池底-滇池.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:竹林沼泽:\\trap\\西南\\沼泽-竹林.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:苗疆竹林:\\trap\\西南\\竹林-沼泽.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:苗疆竹林:\\trap\\西南\\竹林-滇池.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:衡山山洞:\\trap\\华中\\衡山山洞\\衡山.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-client-only:衡山山洞:\\trap\\华中\\衡山山洞\\衡山二.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-server-only:衡山山洞:\\trap\\华中\\桐柏山秘道\\桐柏山二.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
    "trap-server-only:衡山山洞:\\trap\\华中\\衡山\\衡山山洞.txt": "MP1: original server/client .map traps differ; the runtime resolves a trap from the client catalogue and runs its script (RecvRunScript), see PassabilityMap::client_trap_script_at",
}


# ── INI parsing (KmIniFile semantics) ─────────────────────────────────────────


@dataclass
class IniKey:
    name: str
    value: str
    line: int


@dataclass
class IniSection:
    name: str
    line: int
    keys: list[IniKey] = field(default_factory=list)

    def first(self, key: str) -> IniKey | None:
        for k in self.keys:
            if k.name == key:
                return k
        return None

    def get_int(self, key: str, default: int) -> int:
        k = self.first(key)
        return atoi(k.value) if k else default

    def get_str(self, key: str, default: str = "") -> str:
        k = self.first(key)
        return k.value if k else default


def _is_key_char(ch: str) -> bool:
    # IsKeyChar: printable ASCII 33..126 or a GBK lead byte (any non-ASCII
    # character in the UTF-8 conversion).
    return ("!" <= ch <= "~") or ord(ch) >= 0x80


def parse_ini(text: str) -> dict[str, IniSection]:
    """Parse INI text with the original KmIniFile rules; section order kept."""
    sections: dict[str, IniSection] = {}
    current: str | None = None
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw[:1023]
        if line.startswith("["):
            end = line.find("]", 1)
            name = line[1:end] if end >= 0 else line[1:]
            name = name[:255]
            if name:
                current = name
                sections.setdefault(name, IniSection(name, lineno))
            continue
        if not line or not _is_key_char(line[0]) or "=" not in line:
            continue
        key, value = line.split("=", 1)
        if value and current is not None:
            sections[current].keys.append(IniKey(key, value, lineno))
    return sections


def atoi(value: str) -> int:
    """C ``atoi``: optional whitespace and sign, leading digits, else 0."""
    m = re.match(r"\s*([+-]?\d+)", value)
    return int(m.group(1)) if m else 0


def str_to_int_def(value: str, default: int) -> int:
    """Borland ``StrToIntDef``: whole string must be an integer."""
    s = value.strip()
    if re.fullmatch(r"[+-]?\d+", s) or re.fullmatch(r"[+-]?\$[0-9A-Fa-f]+", s):
        return int(s.replace("$", "0x"), 0) if "$" in s else int(s)
    return default


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8-sig", errors="replace")


# ── Source models ─────────────────────────────────────────────────────────────


def maplist_counts(
    maplist: dict[str, IniSection], npclist: dict[str, IniSection]
) -> tuple[dict[tuple[str, str], int], list[str]]:
    """Expected spawned monster count per (map, monster) from LoadMapNpc."""
    counts: dict[tuple[str, str], int] = defaultdict(int)
    skipped: list[str] = []
    for sec in maplist.values():
        for key in sec.keys:
            if key.name not in npclist:
                skipped.append(f"{sec.name}/{key.name}")
                continue
            n = str_to_int_def(key.value, 1)
            if n > 0:
                counts[(sec.name, key.name)] += n
    return dict(counts), skipped


# NpcList key → (template field, default)
NPC_INT_FIELDS = {
    "等级": ("level", 0),
    "类别": ("source_class", 0),
    "类型": ("source_type", 0),
    "行为": ("source_action", 0),
    "五行": ("source_wu_xing", 0),
    "速度": ("speed", 2),
    "生命": ("life_max", 0),
    "命中": ("accuracy", 0),
    "闪避": ("dodge", 0),
    "攻击": ("phys_atk", 0),
    "防御": ("phys_def", 0),
    "法攻": ("magic_atk", 0),
    "法防": ("magic_def", 0),
    "火攻": ("fire_atk", 0),
    "火防": ("fire_def", 0),
    "电攻": ("lightning_atk", 0),
    "电防": ("lightning_def", 0),
    "冰攻": ("ice_atk", 0),
    "冰防": ("ice_def", 0),
    "毒攻": ("poison_atk", 0),
    "毒防": ("poison_def", 0),
    "法术数量": ("magic_count", 0),
    "法术等级": ("magic_level", 0),
    "掉宝下限": ("min_drop_count", 1),
    "掉宝上限": ("max_drop_count", 1),
}
NPC_BOOL_FIELDS = {
    "固定位置": "fixed_position",
    "免疫减速": "immune_slow",
    "免疫定身": "immune_fixup",
    "免疫眩晕": "immune_faint",
}


def expected_npc_stats(sec: IniSection) -> dict[str, object]:
    """GetNpcData as loaded (before the random 五行 roll)."""
    out: dict[str, object] = {}
    for key, (fld, default) in NPC_INT_FIELDS.items():
        out[fld] = sec.get_int(key, default)
    for key, fld in NPC_BOOL_FIELDS.items():
        out[fld] = sec.get_int(key, 0) != 0
    out["attack_interval_secs"] = max(sec.get_int("攻击时间", 2), 2)
    out["magic_interval_secs"] = max(sec.get_int("法术间隔", 2), 2)
    relive = sec.get_int("复活时间", 0)
    out["source_respawn_secs"] = relive
    cls = sec.get_int("类别", 0)
    out["effective_respawn_secs"] = max(relive, 60, cls * 3600)
    out["chr_file"] = norm_path(sec.get_str("文件"))
    out["death_script"] = sec.get_str("死亡脚本")
    return out


def norm_path(p: str) -> str:
    return p.replace("\\", "/").lstrip("/").lower()


def drop_tables(drops: dict[str, IniSection]) -> dict[str, list[tuple[str, int]]]:
    return {
        name: [(k.name, str_to_int_def(k.value, 100)) for k in sec.keys]
        for name, sec in drops.items()
    }


def task_drop_tables(
    tasks: dict[str, IniSection],
) -> dict[str, list[tuple[str, str, int]]]:
    """NpcDropTaskItem rows: value ``task,item,ratio``; malformed rows skip."""
    out: dict[str, list[tuple[str, str, int]]] = {}
    for name, sec in tasks.items():
        rows = []
        for k in sec.keys:
            parts = k.value[:79].split(",", 2)
            if len(parts) < 3:
                continue
            rows.append((parts[0], parts[1], str_to_int_def(parts[2], 100)))
        out[name] = rows
    return out


def shop_list(text: str) -> list[str]:
    """Client shop page (``[n] 名称=``) in numeric section order.

    Some extracted pages were decoded twice (UTF-8 bytes read as GBK); undo
    that when the ``名称`` key is not found as written.
    """
    if "名称=" not in text:
        try:
            text = text.encode("gbk").decode("utf-8")
        except (UnicodeEncodeError, UnicodeDecodeError):
            pass
    secs = parse_ini(text)
    out = []
    i = 1
    while str(i) in secs:
        out.append(secs[str(i)].get_str("名称"))
        i += 1
    return out


@dataclass
class TrapScript:
    destination: tuple[str, int, int] | None
    min_class: int | None
    gold: int | None


_LOADMAP = re.compile(r'LoadMap\("([^"]+)"\)')
_STAND = re.compile(r"Stand\((\d+),\s*(\d+)")
_CLASS = re.compile(r"If\s*\(\s*\$cl\s*<<\s*(\d+)\s*\)")
_GOLD = re.compile(r"If\s*\(\s*\$Gold\s*<<\s*(\d+)\s*\)")


def parse_trap_script(text: str) -> TrapScript:
    """First LoadMap/Stand pair plus the first level and gold guards."""
    dest = None
    m = _LOADMAP.search(text)
    if m:
        stem = m.group(1).replace("\\", "/").rsplit("/", 1)[-1]
        stem = stem.rsplit(".", 1)[0]
        s = _STAND.search(text, m.end())
        if s:
            dest = (stem, int(s.group(1)), int(s.group(2)))
    c = _CLASS.search(text)
    g = _GOLD.search(text)
    return TrapScript(
        dest, int(c.group(1)) if c else None, int(g.group(1)) if g else None
    )


# ── Audit ─────────────────────────────────────────────────────────────────────


@dataclass
class Report:
    mismatches: list[tuple[str, str]] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)

    def add(self, mid: str, detail: str) -> None:
        self.mismatches.append((mid, detail))


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def audit_spawns(src: Path, data: Path, rep: Report) -> None:
    npclist = parse_ini(read_text(src / "Data/NpcList.txt"))
    maplist = parse_ini(read_text(src / "Data/MapList.txt"))
    expected, skipped = maplist_counts(maplist, npclist)
    rep.notes.append(
        f"MapList: {sum(expected.values())} spawns in {len(expected)} rows; "
        f"skipped (no NpcList section): {', '.join(skipped) or 'none'}"
    )
    pop = load_json(data / "monsters/population_by_map.json")
    actual: Counter = Counter()
    for map_name, rows in pop.items():
        for row in rows:
            actual[(map_name, row["name"])] += 1
    for key in sorted(set(expected) | set(actual)):
        e, a = expected.get(key, 0), actual.get(key, 0)
        if e != a:
            rep.add(f"spawn-count:{key[0]}/{key[1]}", f"MapList={e} ours={a}")
    portal_maps = {
        m["name"] for m in load_json(data / "maps/interactions/catalogue.json")["maps"]
    }
    for map_name in sorted({m for m, _ in expected} - portal_maps):
        rep.add(f"spawn-map-missing:{map_name}", "MapList map not in map catalogue")
    # RandomNpcPos excludes the Area.ini city quad (KsMap.cpp:68, sorted).
    area = parse_ini(read_text(src / "Data/Area.ini"))
    for m in load_json(data / "maps/interactions/catalogue.json")["maps"]:
        sec = area.get(m["name"])
        exp = [
            (sec.get_int(f"X{i}", 0), sec.get_int(f"Y{i}", 0)) if sec else (0, 0)
            for i in range(1, 5)
        ]
        if sorted(exp) != sorted(tuple(p) for p in m["city_quad"]):
            rep.add(f"city-quad:{m['name']}", f"Area.ini {exp} ours {m['city_quad']}")

    templates = load_json(data / "monsters/templates.json")
    by_id = {t["template_id"]: t for t in templates}
    for name, sec in npclist.items():
        tid = f"npc-template/npc-list/{name}"
        t = by_id.get(tid)
        if t is None:
            used = any(n == name for (_, n) in expected)
            if used:
                rep.add(f"npc-template-missing:{name}", f"NpcList.txt:{sec.line}")
            continue
        exp = expected_npc_stats(sec)
        for fld, val in exp.items():
            if fld == "effective_respawn_secs":
                if t.get("entity_kind") != "Enemy" or t.get("source_type") == 1:
                    continue
                ours = max(
                    t.get("respawn_secs", 0), 60, t.get("source_class", 0) * 3600
                )
            elif fld == "chr_file":
                ours = norm_path(t.get("chr_file", ""))
            else:
                ours = t.get(fld)
            if ours != val:
                rep.add(
                    f"npc-stat:{name}:{fld}",
                    f"NpcList.txt:{sec.line} {val!r} ours {ours!r}",
                )
    # .npc fixed spawns also read NpcList stats when the section exists.
    for t in templates:
        if not t["template_id"].startswith("npc-template/fixed/"):
            continue
        sec = npclist.get(t["name"])
        if sec is None:
            if t.get("source_action", 0) != 0:
                rep.add(
                    f"npc-fixed-action:{t['template_id']}",
                    f"no NpcList section so 行为=0, ours {t.get('source_action')}",
                )
            continue
        exp = expected_npc_stats(sec)
        for fld in ("level", "life_max", "source_action", "source_class"):
            if t.get(fld) != exp[fld]:
                rep.add(
                    f"npc-fixed-stat:{t['template_id']}:{fld}",
                    f"NpcList.txt:{sec.line} {exp[fld]!r} ours {t.get(fld)!r}",
                )


def audit_drops(src: Path, data: Path, rep: Report) -> None:
    exp = drop_tables(parse_ini(read_text(src / "Data/DropItem.txt")))
    exp_task = task_drop_tables(parse_ini(read_text(src / "Data/TaskItem.txt")))
    ours = load_json(data / "monsters/source_drops.json")
    got: dict[str, list[tuple[str, int]]] = defaultdict(list)
    for sec in ours["drop_sections"]:
        got[sec["name"]].extend((r["item_name"], r["denominator"]) for r in sec["rows"])
    for name in sorted(set(exp) | set(got)):
        if exp.get(name, []) != got.get(name, []):
            rep.add(
                f"drop-table:{name}",
                f"DropItem={exp.get(name)} ours={got.get(name)}",
            )
    got_t: dict[str, list[tuple[str, str, int]]] = defaultdict(list)
    for sec in ours["task_sections"]:
        got_t[sec["name"]].extend(
            (r["task_name"], r["item_name"], r["denominator"]) for r in sec["rows"]
        )
    for name in sorted(set(exp_task) | set(got_t)):
        if exp_task.get(name, []) != got_t.get(name, []):
            rep.add(
                f"task-drop-table:{name}",
                f"TaskItem={exp_task.get(name)} ours={got_t.get(name)}",
            )
    # Monsters whose template points at a different drop section name.
    for t in load_json(data / "monsters/templates.json"):
        if t.get("entity_kind") == "Enemy" and t.get("drop_table") not in (
            None,
            "",
            t["name"],
        ):
            rep.add(
                f"drop-binding:{t['template_id']}",
                f"FindSection(m_DispName={t['name']}) ours drop_table={t['drop_table']}",
            )
    items = parse_ini(read_text(src / "Data/ItemList.txt"))
    unknown = sorted(
        {i for rows in exp.values() for i, _ in rows if i[:9] not in items}
    )
    if unknown:
        rep.notes.append(
            f"DropItem names absent from ItemList ({len(unknown)}): "
            + ", ".join(unknown[:20])
        )


def audit_shops(src: Path, data: Path, client_dir: Path | None, rep: Report) -> None:
    shops = load_json(data / "items/shops.json")
    items = parse_ini(read_text(src / "Data/ItemList.txt"))
    cash = parse_ini(read_text(src / "Data/ShopItem.txt"))
    # Cash master.
    got_cash = {c["item_name"]: c for c in shops["cash_items"]}
    for name in sorted(set(cash) | set(got_cash)):
        sec, c = cash.get(name), got_cash.get(name)
        if sec is None or c is None:
            rep.add(
                f"cash-item:{name}",
                f"ShopItem={'yes' if sec else 'no'} ours={'yes' if c else 'no'}",
            )
            continue
        exp = {
            "unit_price": sec.get_int("价格", 0),
            "item_class": sec.get_int("类别", 0),
            "quality": sec.get_int("品质", 0),
            "wu_xing": sec.get_int("五行", 0),
            "bound": sec.get_int("认主", 1) != 0,
            "appearance_flags": sec.get_int("属性", 0),
            "expiry_days": sec.get_int("有效期", 30),
        }
        for fld, val in exp.items():
            ours = c.get(fld)
            if fld == "expiry_days" and ours is None:
                ours = 0
            if isinstance(val, bool):
                ours = bool(ours)
            if ours != val:
                rep.add(
                    f"cash-field:{name}:{fld}",
                    f"ShopItem.txt:{sec.line} {val!r} ours {ours!r}",
                )
    # Gold shops: availability and price per entry.
    for shop in shops["shops"]:
        for e in shop["entries"]:
            mid = f"{shop['id']}:{e['item_name']}"
            if shop["kind"] == "cash":
                sec = cash.get(e["item_name"])
                exp_avail = sec is not None and sec.get_int("价格", 0) > 0
                exp_price = sec.get_int("价格", 0) if sec else None
            else:
                it = items.get(e["item_name"])
                exp_avail = (
                    it is not None
                    and it.get_int("出售", 0) != 0
                    and it.get_int("价格", 0) > 0
                    and e["item_name"] not in cash
                )
                exp_price = it.get_int("价格", 0) if it else None
            if bool(e["available"]) != exp_avail:
                rep.add(
                    f"shop-available:{mid}", f"source {exp_avail} ours {e['available']}"
                )
            if exp_avail and e["unit_price"] != exp_price:
                rep.add(
                    f"shop-price:{mid}", f"source {exp_price} ours {e['unit_price']}"
                )
    # Every selected NPC talk script that opens a shop must be a binding,
    # because ShopCatalogue::authorize rejects purchases from unbound NPCs.
    bound = {
        (b["map"], b["npc_name"], s["id"])
        for s in shops["shops"]
        for b in s["bindings"]
    }
    task_ir = data / "tasks/task_ir.json"
    if task_ir.exists():
        for script in load_json(task_ir)["client_scripts"]:
            parts = script["id"].split("\\")
            if len(parts) != 3 or parts[0] != "talk" or parts[1] == "主角":
                continue
            map_name, npc = parts[1], parts[2].removesuffix(".txt")
            for ins in script["instructions"]:
                host = ins.get("host_name")
                if host not in ("Shop", "ShowItemShop") or not ins.get("arguments"):
                    continue
                path = ins["arguments"][0].get("value", "")
                comp = (
                    path.replace("\\", "/").strip("/").removesuffix(".txt").split("/")
                )
                if len(comp) != 3:
                    continue
                sid = f"{'normal' if host == 'Shop' else 'cash'}/{comp[1]}/{comp[2]}"
                if (map_name, npc, sid) not in bound:
                    rep.add(
                        f"shop-unbound:{map_name}/{npc}:{sid}",
                        f"{script['source']['path']}:{ins['source_line']} opens it; no binding",
                    )
    if client_dir is None or not client_dir.is_dir():
        rep.notes.append("client shop lists not available; list diff SKIPPED")
        return
    for shop in shops["shops"]:
        rel = shop["source"]["path"].split("/Shop/", 1)[-1]
        path = client_dir / rel
        if not path.exists():
            rep.add(f"shop-source-missing:{shop['id']}", str(rel))
            continue
        exp = shop_list(read_text(path))
        got = [e["item_name"] for e in shop["entries"]]
        for name in sorted(set(got) - set(exp)):
            rep.add(f"shop-extra:{shop['id']}:{name}", f"not in client {rel}")
        for name in sorted(set(exp) - set(got)):
            rep.add(f"shop-missing:{shop['id']}:{name}", f"client {rel} lists it")
        if [n for n in got if n in exp] != [n for n in exp if n in got]:
            rep.add(f"shop-order:{shop['id']}", "entry order differs from client page")


def audit_teleports(src: Path, data: Path, rep: Report) -> None:
    srv = load_json(data / "maps/interactions/catalogue.json")
    cli = load_json(data / "maps/client_traps/catalogue.json")
    # The client's own map traps decide which script runs (KmNpc::OnRun →
    # NM_RUN_SCRIPT); our server detects traps from the server regions.
    regions: dict[str, dict[str, dict]] = defaultdict(dict)
    for r in srv["regions"]:
        if r.get("script"):
            regions[r["map"]][r["script"].lower()] = r
    for m in cli["maps"]:
        client = {
            t["script"].lower(): t
            for t in m["traps"]
            if t["section_present"] and t["script"]
        }
        server = regions.get(m["name"], {})
        for script in sorted(set(client) - set(server)):
            rep.add(
                f"trap-client-only:{m['name']}:{script}",
                f"client trap #{client[script]['source_index']} has no server region",
            )
        for script in sorted(set(server) - set(client)):
            r = server[script]
            rep.add(
                f"trap-server-only:{m['name']}:{script}",
                f"server region #{r['source_index']} ({r['action_kind']}) absent from client map",
            )
        for script in sorted(set(server) & set(client)):
            if server[script]["quad"] != client[script]["quad"]:
                rep.add(f"trap-quad:{m['name']}:{script}", "quad differs")
    trap_root = src / "Trap"
    verified = 0
    for r in srv["regions"] + srv["npc_portals"]:
        script = r.get("script") or ""
        if not script:
            continue
        rel = script.replace("\\", "/").lstrip("/").split("/", 1)[-1]
        path = trap_root / rel
        if not path.exists():
            continue
        ts = parse_trap_script(read_text(path))
        verified += 1
        if r["action_kind"] == "transition" and ts.destination:
            d = r.get("destination") or {}
            if (d.get("map"), d.get("x"), d.get("y")) != ts.destination:
                rep.add(
                    f"portal-dest:{r['map']}:{script}",
                    f"script {ts.destination} ours {d}",
                )
        req = r.get("requirements") or {}
        if (
            ts.min_class is not None
            and req.get("min_ascension_class") != ts.min_class
            and r["action_kind"] == "transition"
        ):
            rep.add(
                f"portal-class:{r['map']}:{script}",
                f"script GetClassLevel<{ts.min_class} ours {req}",
            )
        if (
            ts.gold is not None
            and req.get("gold") not in (ts.gold,)
            and r["action_kind"] == "transition"
        ):
            rep.add(
                f"portal-gold:{r['map']}:{script}", f"script gold {ts.gold} ours {req}"
            )
    rep.notes.append(f"portal scripts parsed and compared: {verified}")


def extension_icon_deviations(extensions: list[dict]) -> list[tuple[str, str]]:
    """Remake-only items normally show their base item's art; an ``icon``
    entry shows another original item's art instead."""
    return [
        (
            f"extension-icon:{item['name']}",
            f"icon of {item['icon']} instead of its base {item['base']}",
        )
        for item in extensions
        if item.get("icon")
    ]


def audit_extension_icons(data: Path, rep: Report) -> None:
    extensions = load_json(data / "items/extension_items.json")["items"]
    for mid, detail in extension_icon_deviations(extensions):
        rep.add(mid, detail)


def run(src: Path, data: Path, client_dir: Path | None) -> Report:
    rep = Report()
    audit_extension_icons(data, rep)
    audit_spawns(src, data, rep)
    audit_drops(src, data, rep)
    audit_shops(src, data, client_dir, rep)
    audit_teleports(src, data, rep)
    return rep


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    ap.add_argument("--source", type=Path, default=DEFAULT_SOURCE)
    ap.add_argument("--data", type=Path, default=REPO / "data")
    ap.add_argument(
        "--client-dir",
        type=Path,
        default=Path(os.environ["XLQY_CLIENT_SHOP_DIR"])
        if os.environ.get("XLQY_CLIENT_SHOP_DIR")
        else None,
        help="extracted client Shop/ directory (杭州城/, 江陵府/, 藏珍阁/)",
    )
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    rep = run(args.source, args.data, args.client_dir)
    for note in rep.notes:
        print(f"note: {note}")
    unexpected = 0
    for mid, detail in rep.mismatches:
        known = KNOWN_DEVIATIONS.get(mid)
        tag = f"known ({known})" if known else "MISMATCH"
        unexpected += 0 if known else 1
        print(f"{tag}: {mid}: {detail}")
    print(f"{len(rep.mismatches)} mismatches, {unexpected} not allowlisted")
    return 1 if args.check and unexpected else 0


if __name__ == "__main__":
    sys.exit(main())
