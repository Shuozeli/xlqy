"""Diff original 仙侣助手 runtime decision constants against the Rust remake.

The existing ``tools/audit_assistant_*`` tools cover the DFM form declaration,
INI bindings, DFM events and the TAutoForm method census.  None of them reads
the numeric decision literals inside the original ``Assistant.cpp`` bodies
(ranges, attempt limits, cadences, bag gates, exchange points, city quads).
This tool extracts those literals from the original source and the
corresponding literals from the server-side remake and reports every
mismatch.  ``--check`` exits non-zero for a mismatch that is not listed in
``KNOWN_DEVIATIONS``.

Run:  uv run python -I tools/parity_audit/assistant.py --check
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

DEFAULT_ORIGINAL = Path.home() / "projects/xlqy/xlqy2/GameClient/Src"
REPO_ROOT = Path(__file__).resolve().parents[2]
ASSISTANT = "server/crates/server/src/assistant"


@dataclass(frozen=True)
class Probe:
    """One regex probe. ``body`` narrows the search to a C++ method body."""

    path: str
    pattern: str
    occurrence: int = 0
    body: str | None = None
    findall: bool = False
    transform: Callable[[Any], Any] | None = None


@dataclass(frozen=True)
class Check:
    id: str
    rule: str
    source: Probe
    ours: Probe | None = None
    # Compare against a derived value instead of a probe on our side.
    ours_value: Callable[[Path], tuple[Any, str]] | None = None
    source_value: Callable[[Path], tuple[Any, str]] | None = None


@dataclass
class Result:
    id: str
    rule: str
    source: Any
    source_at: str
    ours: Any
    ours_at: str
    status: str = "match"
    note: str = ""
    extra: dict[str, Any] = field(default_factory=dict)


# Documented intentional or already-tracked deviations.  Keep each entry tied
# to a decision record or prior audit item.
KNOWN_DEVIATIONS: dict[str, str] = {
    "roam.city_quads": (
        "武陵源 carries an extra city quad in data/maps/obstacles/catalogue.json; "
        "tracked as P3 #38 in docs/assistant-feature-audit-2026-11-15.md"
    ),
}


def line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def method_body(text: str, name: str) -> tuple[str, int]:
    """Return the brace-balanced body of ``TAutoForm::name`` and its offset."""

    match = re.search(rf"\bTAutoForm::{re.escape(name)}\s*\([^)]*\)\s*\{{", text)
    if match is None:
        raise LookupError(f"TAutoForm::{name} not found")
    depth = 0
    for index in range(match.end() - 1, len(text)):
        if text[index] == "{":
            depth += 1
        elif text[index] == "}":
            depth -= 1
            if depth == 0:
                return text[match.start() : index + 1], match.start()
    raise LookupError(f"TAutoForm::{name} body is not balanced")


def run_probe(root: Path, probe: Probe) -> tuple[Any, str]:
    path = root / probe.path
    text = path.read_text(encoding="utf-8")
    base = 0
    if probe.body:
        text_scope, base = method_body(text, probe.body)
    else:
        text_scope = text
    matches = list(re.finditer(probe.pattern, text_scope))
    if not matches:
        raise LookupError(f"{probe.path}: /{probe.pattern}/ not found")
    if probe.findall:
        value: Any = [m.group(1) for m in matches]
        start = matches[0].start()
    else:
        if probe.occurrence >= len(matches):
            raise LookupError(
                f"{probe.path}: /{probe.pattern}/ occurrence {probe.occurrence} missing"
            )
        found = matches[probe.occurrence]
        groups = found.groups()
        value = groups[0] if len(groups) == 1 else list(groups)
        start = found.start()
    if probe.transform is not None:
        value = probe.transform(value)
    return value, f"{probe.path}:{line_of(text, base + start)}"


def as_int(value: Any) -> Any:
    if isinstance(value, list):
        return [as_int(item) for item in value]
    return int(str(value).replace("_", ""))


def src(pattern: str, body: str | None = None, **kwargs: Any) -> Probe:
    kwargs.setdefault("transform", as_int)
    return Probe("Assistant.cpp", pattern, body=body, **kwargs)


def ours(path: str, pattern: str, **kwargs: Any) -> Probe:
    kwargs.setdefault("transform", as_int)
    return Probe(path, pattern, **kwargs)


def source_city_quads(original: Path) -> tuple[Any, str]:
    text = (original / "Assistant.cpp").read_text(encoding="utf-8")
    body, base = method_body(text, "IsInCity")
    rows = re.findall(r"\{\s*([0-9,\s]+?)\s*\}", body)
    maps = re.findall(r'CheckMap\("([^"]+)"\)', body)
    quads = {}
    for name, row in zip(maps, rows):
        numbers = [int(n) for n in row.split(",")]
        quads[name] = [numbers[i : i + 2] for i in range(0, 8, 2)]
    return quads, f"Assistant.cpp:{line_of(text, base)}"


def ours_city_quads(repo: Path) -> tuple[Any, str]:
    relative = "data/maps/obstacles/catalogue.json"
    catalogue = json.loads((repo / relative).read_text(encoding="utf-8"))
    quads = {
        entry["name"]: entry["city_quad"]
        for entry in catalogue["maps"]
        if any(any(point) for point in entry.get("city_quad", []))
    }
    return quads, relative


def ours_bag_capacity(repo: Path) -> tuple[Any, str]:
    relative = "server/crates/shared/src/models.rs"
    text = (repo / relative).read_text(encoding="utf-8")
    page = re.search(r"BAG_PAGE_SLOTS: usize = (\d+);", text)
    pages = re.search(r"BAG_PAGES: usize = (\d+);", text)
    if page is None or pages is None:
        raise LookupError("Inventory::BAG_SLOTS components not found")
    return int(page.group(1)) * int(
        pages.group(1)
    ), f"{relative}:{line_of(text, page.start())}"


def ours_symbolic_gate(repo: Path, relative: str, pattern: str) -> tuple[Any, str]:
    """Resolve a gate written as a literal or as ``Inventory::BAG_SLOTS``."""
    text = (repo / relative).read_text(encoding="utf-8")
    found = re.search(pattern, text)
    if found is None:
        raise LookupError(f"{pattern!r} not found in {relative}")
    value = found.group(1)
    at = f"{relative}:{line_of(text, found.start())}"
    if value.endswith("Inventory::BAG_SLOTS"):
        return ours_bag_capacity(repo)[0], at
    return int(value), at


def source_bag_capacity(original: Path) -> tuple[Any, str]:
    text = (original / "Equip.cpp").read_text(encoding="utf-8")
    found = re.search(r"m_CarryItem->Init\(([^)]*)\)", text)
    if found is None:
        raise LookupError("Equip.cpp m_CarryItem->Init not found")
    args = [int(arg) for arg in found.group(1).split(",")]
    return args[-2] * args[-1], f"Equip.cpp:{line_of(text, found.start())}"


CHECKS: list[Check] = [
    # Main loop and timers
    Check(
        "loop.skill_timer_init",
        "Init SetSkillTime seed",
        src(r"SetSkillTime\((\d+)\)", "Init"),
        ours(f"{ASSISTANT}/slot_timers.rs", r"seconds: \[([0-9_]+); 10\]"),
    ),
    Check(
        "loop.skill_timer_count",
        "m_SkillTime[10] array length",
        Probe("Assistant.h", r"m_SkillTime\[(\d+)\]", transform=as_int),
        ours(f"{ASSISTANT}/slot_timers.rs", r"seconds: \[u64; (\d+)\]"),
    ),
    Check(
        "skill.attack_slots",
        "AutoUseSkill slot count",
        src(r"for \(i = 1; i <= (\d+); i\+\+\)", "AutoUseSkill"),
        ours(f"{ASSISTANT}/slot_timers.rs", r"if support \{ \d+ \} else \{ (\d+) \}"),
    ),
    Check(
        "skill.support_slots",
        "AutoSkill slot count",
        src(r"for \(i = 1; i <= (\d+); i\+\+\)", "AutoSkill"),
        ours(f"{ASSISTANT}/slot_timers.rs", r"if support \{ (\d+) \} else \{ \d+ \}"),
    ),
    Check(
        "skill.support_timer_offset",
        "AutoSkill uses m_SkillTime[i + 5] (1-based i)",
        src(
            r"m_SkillTime\[i \+ (\d+)\]", "AutoSkill", transform=lambda v: as_int(v) + 1
        ),
        ours(f"{ASSISTANT}/slot_timers.rs", r"index \+ if support \{ (\d+) \}"),
    ),
    # Combat
    Check(
        "combat.attack_range",
        "AutoAttack GetDistance <= 400 casts, else DoRun",
        src(r"GetDistance\(Npc\) <= (\d+)", "AutoAttack"),
        ours(
            f"{ASSISTANT}/combat_driver.rs",
            r"fn in_attack_range[^}]*target\.y, (\d+)\)",
        ),
    ),
    Check(
        "combat.give_up_attempts",
        "AutoAttack m_AttackCount >= 50 drops a target that loses no life",
        src(r"m_AttackCount >= (\d+)", "AutoAttack"),
        ours(
            f"{ASSISTANT}/combat_progress.rs",
            r"const ATTACKS_WITHOUT_PROGRESS: u8 = (\d+);",
        ),
    ),
    # Resources
    Check(
        "resource.gather_attempts",
        "AutoGet attempt limit",
        src(r"m_AttackCount >= (\d+)", "AutoGet"),
        ours(
            "server/crates/server/src/assistant.rs",
            r"ActivityKind::Gather => Some\((\d+)\)",
        ),
    ),
    Check(
        "resource.mine_attempts",
        "AutoDig attempt limit",
        src(r"m_AttackCount >= (\d+)", "AutoDig"),
        ours(
            "server/crates/server/src/assistant.rs",
            r"ActivityKind::Mine => Some\((\d+)\)",
        ),
    ),
    Check(
        "resource.skin_attempts",
        "AutoPeel attempt limit",
        src(r"m_AttackCount >= (\d+)", "AutoPeel"),
        ours(
            "server/crates/server/src/assistant.rs",
            r"ActivityKind::Skin => Some\((\d+)\)",
        ),
    ),
    Check(
        "resource.action_range",
        "AutoGet GetDistance <= 100 starts the action",
        src(r"GetDistance\(Npc\) <= (\d+)", "AutoGet"),
        ours(
            "server/crates/server/src/assistant.rs",
            r"fn source_resource_in_range[^}]*< (\d+) \* \d+",
            transform=lambda v: as_int(v) - 1,
        ),
    ),
    Check(
        "resource.counterattack_range",
        "OnGetItem GetAttackNpc(0, 100)",
        src(r"GetAttackNpc\(0, (\d+)\)", "OnGetItem"),
        ours(f"{ASSISTANT}/resource_competition.rs", r"\.isqrt\(\) <= (\d+)"),
    ),
    # Pickup / auto-open
    Check(
        "pickup.pick_range",
        "AutoPickItem Dist <= 200 picks",
        src(r"Dist <= (\d+)", "AutoPickItem"),
        ours(f"{ASSISTANT}/pickup/driver.rs", r"target\.y, (\d+)\)"),
    ),
    Check(
        "pickup.run_range",
        "AutoPickItem Dist <= 400 runs",
        src(r"Dist <= (\d+)", "AutoPickItem", occurrence=1),
        ours(f"{ASSISTANT}/pickup/policy.rs", r"target\.y, (\d+)\)\)"),
    ),
    Check(
        "pickup.clear_period",
        "AutoPickItem clears m_PickList every 600 callbacks",
        src(r"m_Timer % (\d+) == 0", "AutoPickItem"),
        ours(f"{ASSISTANT}/pickup/policy.rs", r"counter % (\d+) == 0"),
    ),
    # Assistant.cpp's `GetCount() > 40` gate equals the original 40-slot carry
    # bag, so ours must gate at our bag capacity (Inventory::BAG_SLOTS).
    Check(
        "pickup.bag_gate",
        "AutoPickItem stops only when carried count > bag capacity",
        src(r"GetCount\(\) > (\d+)", "AutoPickItem"),
        ours_value=lambda repo: ours_symbolic_gate(
            repo,
            f"{ASSISTANT}/pickup/policy.rs",
            r"const SOURCE_BAG_GATE: usize = ([\w:]+);",
        ),
    ),
    Check(
        "open.bag_gate",
        "AutoOpenItem stops only when carried count > bag capacity",
        src(r"GetCount\(\) > (\d+)", "AutoOpenItem"),
        ours_value=lambda repo: ours_symbolic_gate(
            repo, f"{ASSISTANT}/auto_open/mod.rs", r"count\(\) > ([\w:]+)"
        ),
    ),
    Check(
        "open.package_priority",
        "AutoOpenItem package order",
        Probe(
            "Assistant.cpp",
            r'AutoUseItem\("([^"]+)"\)',
            body="AutoOpenItem",
            findall=True,
        ),
        Probe(f"{ASSISTANT}/auto_open/mod.rs", r'(?m)^\s+"([^"]+)",$', findall=True),
    ),
    # Item use, maintenance, chat
    Check(
        "item.charm_wait",
        "AutoUseItem 符 sets m_ItemTime = 6",
        src(r"m_ItemTime = (\d+)", "AutoUseItem"),
        ours(f"{ASSISTANT}/medicine/runtime.rs", r"medicine_wait_ticks = (\d+);"),
    ),
    Check(
        "maintenance.period",
        "AutoRepairItem m_Timer % 600",
        src(r"m_Timer % (\d+) != 0", "AutoRepairItem"),
        ours(f"{ASSISTANT}/maintenance/mod.rs", r"INTERVAL_CALLBACKS: u64 = (\d+);"),
    ),
    Check(
        "chat.min_interval",
        "AutoChat interval floor",
        src(r"if \(Time < (\d+)\)", "AutoChat"),
        ours(f"{ASSISTANT}/chat/policy.rs", r"interval_seconds\.max\((\d+)\)"),
    ),
    Check(
        "chat.min_bytes",
        "AutoChat requires strlen(Text) >= 2",
        src(r"strlen\(Text\) >= (\d+)", "AutoChat"),
        ours(f"{ASSISTANT}/chat/policy.rs", r"encoded\.len\(\) < (\d+)"),
    ),
    # Protection
    Check(
        "sit.chaser_range",
        "OnSiting GetAttackNpc(0, 800) flees",
        src(r"GetAttackNpc\(0, (\d+)\)", "OnSiting"),
        ours(f"{ASSISTANT}/meditation/threat.rs", r"npc\.y, (\d+)\)"),
    ),
    Check(
        "escape.detect_range",
        "AutoEscape GetBossNpc(class, 700)",
        src(r"GetBossNpc\(\d, (\d+)\)", "AutoEscape"),
        ours(f"{ASSISTANT}/escape/adapter.rs", r"npc\.x, npc\.y, (\d+)\)"),
    ),
    Check(
        "escape.hold_range",
        "OnEscape GetBossNpc(m_NpcClass, 800)",
        src(r"GetBossNpc\(m_NpcClass, (\d+)\)", "OnEscape"),
        ours(
            f"{ASSISTANT}/escape/adapter.rs", r"npc\.x, npc\.y, (\d+)\)", occurrence=1
        ),
    ),
    Check(
        "escape.recover_period",
        "OnEscape recovers when m_Timer % 4 == 0",
        src(r"m_Timer % (\d+) == 0", "OnEscape"),
        ours(f"{ASSISTANT}/escape/policy.rs", r"callback_count % (\d+) == 0"),
    ),
    # Roaming / exchange
    Check(
        "roam.min_coordinate",
        "RandomMove GmRandom(100, width)",
        src(r"GmRandom\((\d+), GpMap->GetWidth", "RandomMove"),
        ours(
            "server/crates/server/src/passability/assistant_destination/sampling.rs",
            r"gen_range\((\d+)\.\.=width",
        ),
    ),
    Check(
        "roam.city_quads",
        "IsInCity quads per map",
        src(r"x", "IsInCity"),
        source_value=source_city_quads,
        ours_value=ours_city_quads,
    ),
    Check(
        "exchange.arrive_x",
        "IsGetPoint |dx| < 200",
        src(r"abs\(GpSpc->m_X - X\) < (\d+)", "IsGetPoint"),
        ours(
            "server/crates/server/src/session/assistant_exchange/mod.rs",
            r"abs_diff\(destination\.0\) < (\d+)",
        ),
    ),
    Check(
        "exchange.arrive_y",
        "IsGetPoint |dy| < 100",
        src(r"abs\(GpSpc->m_Y - Y\) < (\d+)", "IsGetPoint"),
        ours(
            "server/crates/server/src/session/assistant_exchange/mod.rs",
            r"abs_diff\(destination\.1\) < (\d+)",
        ),
    ),
    Check(
        "exchange.points",
        "谪仙露/魔魄/试炼石 exchange cells",
        Probe(
            "Assistant.cpp",
            r"IsGetPoint\((\d+ \* 128, \d+ \* 64)\)",
            body="AutoSwapItem",
            findall=True,
        ),
        Probe(
            "server/crates/server/src/session/assistant_exchange/mod.rs",
            r"destination: \((\d+ \* 128, \d+ \* 64)\)",
            findall=True,
        ),
    ),
]


def evaluate(check: Check, original: Path, repo: Path) -> Result:
    try:
        if check.source_value is not None:
            source, source_at = check.source_value(original)
        else:
            source, source_at = run_probe(original, check.source)
        if check.ours_value is not None:
            mine, ours_at = check.ours_value(repo)
        else:
            assert check.ours is not None
            mine, ours_at = run_probe(repo, check.ours)
    except (LookupError, OSError) as error:
        return Result(check.id, check.rule, None, "", None, "", "error", str(error))
    result = Result(check.id, check.rule, source, source_at, mine, ours_at)
    if check.id in ("pickup.bag_gate", "open.bag_gate"):
        source_cap, source_cap_at = source_bag_capacity(original)
        ours_cap, ours_cap_at = ours_bag_capacity(repo)
        result.extra = {
            "source_capacity": [source_cap, source_cap_at],
            "ours_capacity": [ours_cap, ours_cap_at],
        }
        source_ok = source == source_cap
        ours_ok = mine == ours_cap
        if source_ok != ours_ok:
            result.status = "mismatch"
            result.note = (
                f"source gate {source}/{source_cap} slots, "
                f"ours gate {mine}/{ours_cap} slots"
            )
        return result
    if source != mine:
        result.status = "mismatch"
    return result


def build_audit(
    original: Path, repo: Path, checks: list[Check] | None = None
) -> dict[str, Any]:
    results = [evaluate(check, original, repo) for check in (checks or CHECKS)]
    for result in results:
        if result.status == "mismatch" and result.id in KNOWN_DEVIATIONS:
            result.status = "known-deviation"
            result.note = KNOWN_DEVIATIONS[result.id]
    failing = [r for r in results if r.status in {"mismatch", "error"}]
    return {
        "original": str(original),
        "repo": str(repo),
        "checks": [r.__dict__ for r in results],
        "failing": [r.id for r in failing],
        "passed": not failing,
    }


def render(report: dict[str, Any]) -> str:
    lines = []
    for row in report["checks"]:
        lines.append(
            f"[{row['status']:>15}] {row['id']}: source={json.dumps(row['source'], ensure_ascii=False)}"
            f" @ {row['source_at']} | ours={json.dumps(row['ours'], ensure_ascii=False)}"
            f" @ {row['ours_at']}" + (f" -- {row['note']}" if row["note"] else "")
        )
    lines.append(f"failing: {', '.join(report['failing']) or 'none'}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--original", type=Path, default=DEFAULT_ORIGINAL)
    parser.add_argument("--repo", type=Path, default=REPO_ROOT)
    parser.add_argument("--json", action="store_true", help="print the JSON report")
    parser.add_argument(
        "--check", action="store_true", help="exit 1 on unlisted mismatches"
    )
    args = parser.parse_args(argv)
    report = build_audit(args.original, args.repo)
    print(
        json.dumps(report, ensure_ascii=False, indent=2)
        if args.json
        else render(report)
    )
    return 1 if args.check and not report["passed"] else 0


if __name__ == "__main__":
    sys.exit(main())
