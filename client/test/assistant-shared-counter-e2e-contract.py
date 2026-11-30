"""Fail-closed evidence contract for the source Assistant shared counter E2E.

The live runner must use dedicated Chrome/Pwright and a fresh isolated server.
This module neither starts a browser nor mutates gameplay; it assesses one
continuous run using browser projections, action history, and server warnings.
"""

from __future__ import annotations

import re
from math import isqrt

SOURCE_SHA256 = "5624959b24b3c3356a173c1668b4fa8db0fceae58b5150f779278e7cd10502c5"
SKILL_ID = "道家/符术/001"
HERB_NAME = "并蒂莲"
ENEMY_NAME = "玄灵兽"
HERB_ID = "entity/npc-spawn/debug-resource-showcase/gather/000"
ENEMY_ID = "entity/npc-spawn/debug-combat-showcase/玄灵兽/000"
REJECTION = "assistant navigation plan rejected"
ANSI = re.compile(r"\x1b\[[0-9;]*m")
NAVIGATION_ID = re.compile(r"\bnavigation_id[=: ]+(\d+)\b")


def _has_exact_field(line: str, field: str, value: str) -> bool:
    """Reject a warning for another similarly named player or actor."""
    pattern = rf"(?<!\S){re.escape(field)}=(?:\"{re.escape(value)}\"|{re.escape(value)})(?=\s|$)"
    return re.search(pattern, line) is not None


def parse_rejections(text: str, *, player: str, target: str, stage: str) -> list[dict]:
    """Parse only the named player's source DoRun failures from a bounded log slice."""
    rows = []
    for raw in text.splitlines():
        line = ANSI.sub("", raw)
        if (REJECTION not in line
                or not _has_exact_field(line, "player", player)
                or not _has_exact_field(line, "target", target)):
            continue
        match = NAVIGATION_ID.search(line)
        if not match or "navigation-unreachable" not in line:
            raise ValueError(f"unverifiable navigation rejection: {line}")
        rows.append({"stage": stage, "target_id": target,
                     "navigation_id": int(match.group(1)),
                     "reason": "navigation-unreachable"})
    return rows


def _scene(snapshot: dict, report: dict) -> bool:
    herb = snapshot["herb"]
    actors = snapshot["actors"]
    return (
        snapshot["running"] is True
        and snapshot["run_id"] == report["run_id"]
        and snapshot["map_name"] == "杭州城"
        and snapshot["map_ready"] is True
        and snapshot["background_ready"] is True
        and snapshot["player_sprite"] is True
        and actors["failed"] == actors["loading"] == actors["not_loaded"] == 0
        and actors["loaded"] == snapshot["actor_count"]
        and not snapshot["unrendered"]
        and herb["id"] == HERB_ID and herb["name"] == HERB_NAME
        and herb["rendered_as"] == "sprite"
        and herb["hp"] > 0
        and herb["point"] == report["herb_point"]
        and snapshot["pet_rendered_as"] == "sprite"
        and snapshot["statistics"]["gather_attempts"] == 0
    )


def _source_distance(a: list[int], b: list[int]) -> int:
    return isqrt((a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2)


def assess(report: dict) -> dict[str, bool]:
    """Require the behavior that separate pre-combat resource counts cannot pass.

    Source AutoGet attempts four blocked DoRun calls. A player-targeting enemy
    then triggers unavailable AutoUseSkill -> AutoAttack, whose same-cell DoRun
    fails once. AssignQuick makes one real attack available in the next callback.
    The original single counter is now 2, so three more blocked herb pursuits
    must be admitted before the following callback locally exhausts the herb.
    """
    identity = report["identity"]
    seed = report["seed_attack"]
    config = report["config"]
    pre = report["snapshots"]["pre"]
    fallback = report["snapshots"]["fallback"]
    combat = report["snapshots"]["combat"]
    resume = report["snapshots"]["resume"]
    exhausted = report["snapshots"]["exhausted"]
    snapshots = [*pre, fallback, combat, *resume, exhausted]
    warnings = report["warnings"]
    actions = sorted(report["actions"], key=lambda row: row["seq"])
    enemy_hits = [row for row in actions
                  if row["actor_id"] == ENEMY_ID
                  and row["target_id"] == identity["player_id"]
                  and row["stage"] == "fallback"
                  and row["kind_code"] in (1, 2)
                  and row["result_code"] in (3, 5)]
    skill_accepts = [row for row in actions
                     if row["actor_id"] == identity["player_id"]
                     and row["target_id"] == ENEMY_ID
                     and row["stage"] == "combat"
                     and row["kind_code"] == 2
                     and row["skill_id"] == SKILL_ID
                     and row["result_code"] == 1]
    skill_hits = [row for row in actions
                  if row["actor_id"] == identity["player_id"]
                  and row["target_id"] == ENEMY_ID
                  and row["stage"] == "combat"
                  and row["kind_code"] == 2
                  and row["skill_id"] == SKILL_ID
                  and row["result_code"] in (3, 5)]
    stage_warnings = {stage: [row for row in warnings if row["stage"] == stage]
                      for stage in ("pre", "fallback", "combat", "resume", "exhausted")}
    warning_ids = [row["navigation_id"] for row in warnings]
    timings = [row["statistics"]["running_ms"] for row in snapshots]
    points = [row["player_point"] for row in snapshots[:-1]]
    pre_aggro_geometry = all(
        row["enemy"] is not None
        and row["enemy"]["id"] == ENEMY_ID
        and row["enemy"]["rendered_as"] == "sprite"
        and row["enemy"]["hp"] > 0
        and abs(row["enemy"]["point"][0] - row["player_point"][0]) < 400
        and abs(row["enemy"]["point"][1] - row["player_point"][1]) < 200
        and _source_distance(row["enemy"]["point"], row["player_point"]) > 100
        and _source_distance(row["enemy"]["point"], row["player_point"])
        >= _source_distance(row["herb"]["point"], row["player_point"])
        for row in pre
    )
    close_enemy = fallback["enemy"]
    fallback_same_source_cell = (
        close_enemy is not None
        and close_enemy["point"] != fallback["player_point"]
        and close_enemy["point"][0] // 64 == fallback["player_point"][0] // 64
        and close_enemy["point"][1] // 32 == fallback["player_point"][1] // 32
        and _source_distance(close_enemy["point"], fallback["player_point"]) <= 100
    )
    checks = {
        "source_and_isolated_runtime_bound": (
            report["source_sha256"] == SOURCE_SHA256
            and re.fullmatch(r"[0-9a-f]{64}", report["server_binary_sha256"]) is not None
            and report["debug_simulation"] is True
            and report["dedicated_chrome_cdp"] is True
            and type(report["run_id"]) is int and report["run_id"] > 0
        ),
        "saved_source_ui_configuration": (
            config["enabled_activities"] == ["gather", "combat"]
            and config["filters"] == {"gather": [HERB_NAME], "combat": [ENEMY_NAME]}
            and config["other_masters_disabled"] is True
            and config["attack_slot_zero_enabled"] is True
            and config["attack_slot_zero_interval_ms"] == 1000
            and config["other_attack_and_support_slots_disabled"] is True
            and config["f1_before_fallback"] == ""
            and config["f1_after_assign"] == SKILL_ID
        ),
        "ordinary_nonlethal_aggro_seed": (
            seed["actor_id"] == identity["player_id"]
            and seed["target_id"] == ENEMY_ID
            and seed["kind_code"] == 1
            and seed["result_code"] == 3
            and seed["server_authoritative"] is True
            and seed["hp_before"] > seed["hp_after"] > 0
        ),
        "one_uninterrupted_loaded_world": (
            len(pre) == 4 and len(resume) == 3
            and all(_scene(row, report) for row in snapshots)
            and all(row["history_gap"] is False for row in snapshots)
            and all(row["transport_gap"] is False for row in snapshots)
            and all(point == points[0] for point in points)
            and all(earlier <= later for earlier, later in zip(timings, timings[1:]))
        ),
        "four_cached_gather_rejections_before_combat": (
            len(stage_warnings["pre"]) == 4
            and pre_aggro_geometry
            and all(row["target_entity_id"] == HERB_ID for row in pre)
            and all(row["target_id"] == HERB_ID
                    and row["reason"] == "navigation-unreachable"
                    for row in stage_warnings["pre"])
        ),
        "real_player_targeting_and_one_fallback": (
            bool(enemy_hits)
            and fallback["target_entity_id"] == ENEMY_ID
            and len(stage_warnings["fallback"]) == 1
            and stage_warnings["fallback"][0]["target_id"] == ENEMY_ID
            and stage_warnings["fallback"][0]["reason"] == "navigation-unreachable"
            and fallback["enemy"] is not None
            and fallback["enemy"]["id"] == ENEMY_ID
            and fallback["enemy"]["rendered_as"] == "sprite"
            and fallback_same_source_cell
        ),
        "one_authoritative_player_skill": (
            combat["target_entity_id"] == ENEMY_ID
            and len(skill_accepts) == len(skill_hits) == 1
            and bool(enemy_hits)
            and enemy_hits[0]["seq"] < skill_accepts[0]["seq"] < skill_hits[0]["seq"]
            and not any(row["actor_id"] == identity["player_id"]
                        and row["kind_code"] in (1, 2)
                        and row["target_id"] == HERB_ID for row in actions)
        ),
        "second_dorun_in_counterattack_callback": (
            len(stage_warnings["combat"]) == 1
            and stage_warnings["combat"][0]["target_id"] == ENEMY_ID
            and stage_warnings["combat"][0]["reason"] == "navigation-unreachable"
            and stage_warnings["combat"][0]["navigation_id"] == 6
            and report["fallback_gate"]["second_dorun_running_ms"]
            == fallback["statistics"]["running_ms"] + 1000
        ),
        "cached_gather_resumes_beyond_separate_count_limit": (
            len(stage_warnings["resume"]) == 3
            and all(row["target_entity_id"] == HERB_ID for row in resume)
            and all(row["target_id"] == HERB_ID
                    and row["reason"] == "navigation-unreachable"
                    for row in stage_warnings["resume"])
        ),
        "source_limit_exhausts_only_after_shared_count_five": (
            not stage_warnings["exhausted"]
            and exhausted["target_entity_id"] != HERB_ID
            and exhausted["herb"]["id"] == HERB_ID
            and len(warning_ids) == len(set(warning_ids)) == 9
            and warning_ids == sorted(warning_ids)
        ),
    }
    if not all(checks.values()):
        raise AssertionError({name: passed for name, passed in checks.items() if not passed})
    return checks
