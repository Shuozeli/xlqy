"""Fail-closed AutoDig/AutoPeel shared-counter Chrome evidence assessor."""

from __future__ import annotations

import re
from math import isqrt

SOURCE_SHA256 = "5624959b24b3c3356a173c1668b4fa8db0fceae58b5150f779278e7cd10502c5"
SKILL_ID = "道家/符术/001"
ENEMY_NAME = "玄灵兽"
ENEMY_ID = "entity/npc-spawn/debug-combat-showcase/玄灵兽/000"
CASES = {
    "mine": {
        "kind": "mine", "mode": "dig", "code": 3, "name": "初级矿藏",
        "id": "entity/npc-spawn/debug-resource-showcase/dig/000",
        "interaction": "dig", "actor_kind": "task", "hp": "living",
        "stat": "mining_attempts", "source_limit": 6, "pre": 4, "resume": 4,
    },
    "skin": {
        "kind": "skin", "mode": "peel", "code": 1, "name": "野兔",
        "id": "entity/npc-spawn/debug-resource-showcase/peel/000",
        "interaction": "passive_attack", "actor_kind": "corpse", "hp": "dead",
        "stat": "skinning_attempts", "source_limit": 1, "pre": 1, "resume": 0,
    },
}
REJECTION = "assistant navigation plan rejected"
ANSI = re.compile(r"\x1b\[[0-9;]*m")
NAVIGATION_ID = re.compile(r"\bnavigation_id[=: ]+(\d+)\b")


def _has_exact_field(line: str, field: str, value: str) -> bool:
    pattern = rf"(?<!\S){re.escape(field)}=(?:\"{re.escape(value)}\"|{re.escape(value)})(?=\s|$)"
    return re.search(pattern, line) is not None


def parse_rejections(text: str, *, player: str, target: str, stage: str) -> list[dict]:
    rows = []
    for raw in text.splitlines():
        line = ANSI.sub("", raw)
        if REJECTION not in line or not _has_exact_field(line, "player", player) or not _has_exact_field(line, "target", target):
            continue
        match = NAVIGATION_ID.search(line)
        if not match or "navigation-unreachable" not in line:
            raise ValueError(f"unverifiable assistant rejection: {line}")
        rows.append({"stage": stage, "target_id": target, "navigation_id": int(match.group(1)),
                     "reason": "navigation-unreachable"})
    return rows


def distance(a: list[int], b: list[int]) -> int:
    return isqrt((a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2)


def assess(report: dict) -> dict[str, bool]:
    case = CASES[report["case"]]
    resource_id = case["id"]
    player_id = report["identity"]["player_id"]
    pre = report["snapshots"]["pre"]
    fallback = report["snapshots"]["fallback"]
    combat = report["snapshots"]["combat"]
    resume = report["snapshots"]["resume"]
    exhausted = report["snapshots"]["exhausted"]
    snapshots = [*pre, fallback, combat, *resume, exhausted]
    warnings = report["warnings"]
    actions = sorted(report["actions"], key=lambda row: row["seq"])
    by_stage = {stage: [row for row in warnings if row["stage"] == stage]
                for stage in ("pre", "fallback", "combat", "resume", "exhausted")}
    enemy_hits = [row for row in actions if row["stage"] == "fallback"
                  and row["actor_id"] == ENEMY_ID and row["target_id"] == player_id
                  and row["kind_code"] in (1, 2) and row["result_code"] in (3, 5)]
    accepted = [row for row in actions if row["stage"] == "combat"
                and row["actor_id"] == player_id and row["target_id"] == ENEMY_ID
                and row["kind_code"] == 2 and row["skill_id"] == SKILL_ID and row["result_code"] == 1]
    hits = [row for row in actions if row["stage"] == "combat"
            and row["actor_id"] == player_id and row["target_id"] == ENEMY_ID
            and row["kind_code"] == 2 and row["skill_id"] == SKILL_ID and row["result_code"] in (3, 5)]
    config = report["config"]
    seed = report["seed_attack"]
    expected_ids = list(range(1, case["pre"] + len(by_stage["fallback"])
                              + len(by_stage["combat"]) + case["resume"] + 1))
    core_warnings = [row for row in warnings if row["stage"] != "exhausted"]
    exhausted_warnings = by_stage["exhausted"]
    gate = report["fallback_gate"]
    skin_hit_then_dorun = (
        case["kind"] != "skin" or (
            type(gate.get("hit_running_ms")) is int
            and gate.get("hit_step_new_navigation_ids") == []
            and gate.get("second_dorun_running_ms") == gate["hit_running_ms"] + 1000
            and type(gate.get("second_dorun_clock_seconds")) in (int, float)
            and type(gate.get("f1_assignment_clock_seconds")) in (int, float)
            and gate["second_dorun_clock_seconds"] <= gate["f1_assignment_clock_seconds"]
            < gate["second_dorun_clock_seconds"] + 1.0 - 0.0005
            and gate.get("skill_callback_dorun_running_ms")
            == gate["second_dorun_running_ms"] + 1000
            and gate.get("pre_assignment_skill_seqs") == []
            and gate.get("skill_callback_accepted_seqs")
            == [row["seq"] for row in accepted]
        )
    )

    def scene(row: dict) -> bool:
        resource = row["resource"]
        sprites = row["actors"]
        return (row["running"] is True and row["run_id"] == report["run_id"]
                and row["map_name"] == "杭州城" and row["map_ready"] is True
                and row["background_ready"] is True and row["player_sprite"] is True
                and sprites["loaded"] == row["actor_count"]
                and sprites["failed"] == sprites["loading"] == sprites["not_loaded"] == 0
                and not row["unrendered"] and row["pet_rendered_as"] == "sprite"
                and resource["id"] == resource_id and resource["name"] == case["name"]
                and resource["kind"] == case["actor_kind"]
                and resource["interaction"] == case["interaction"]
                and resource["rendered_as"] == "sprite"
                and (resource["hp"] > 0 if case["hp"] == "living" else resource["hp"] == 0)
                and resource["point"] == report["resource_point"]
                and row["statistics"][case["stat"]] == 0
                and row["history_gap"] is False and row["transport_gap"] is False)

    pre_geometry = all(
        row["enemy"] is not None and row["enemy"]["id"] == ENEMY_ID
        and row["enemy"]["rendered_as"] == "sprite" and row["enemy"]["hp"] > 0
        and abs(row["enemy"]["point"][0] - row["player_point"][0]) < 400
        and abs(row["enemy"]["point"][1] - row["player_point"][1]) < 200
        and distance(row["enemy"]["point"], row["player_point"]) > 100
        and distance(row["enemy"]["point"], row["player_point"])
        >= distance(row["resource"]["point"], row["player_point"])
        for row in pre
    )
    close_enemy = fallback["enemy"]
    same_cell = (close_enemy is not None and close_enemy["point"] != fallback["player_point"]
                 and close_enemy["point"][0] // 64 == fallback["player_point"][0] // 64
                 and close_enemy["point"][1] // 32 == fallback["player_point"][1] // 32
                 and distance(close_enemy["point"], fallback["player_point"]) <= 100)
    checks = {
        "source_and_isolated_runtime_bound": (
            report["source_sha256"] == SOURCE_SHA256
            and re.fullmatch(r"[0-9a-f]{64}", report["server_binary_sha256"]) is not None
            and report["debug_simulation"] is True and report["dedicated_chrome_cdp"] is True
            and (case["kind"] != "skin" or report.get("fixture_both_actors_preserved") is True)
            and (report.get("pre_run_cooldown_warmup_ms") == 1000 if case["kind"] == "skin"
                 else report.get("pre_run_cooldown_warmup_ms", 0) == 0)
            and type(report["run_id"]) is int and report["run_id"] > 0),
        "source_specific_limit_and_configuration": (
            case["source_limit"] == (6 if case["kind"] == "mine" else 1)
            and config["enabled_activities"] == [case["kind"], "combat"]
            and config["filters"] == {"combat": [ENEMY_NAME],
                                       case["kind"]: [case["name"]] if case["kind"] == "mine" else []}
            and config["other_masters_disabled"] is True
            and config["attack_slot_zero_enabled"] is True
            and config["attack_slot_zero_interval_ms"] == 1000
            and config["other_attack_and_support_slots_disabled"] is True
            and config["f1_before_fallback"] == "" and config["f1_after_assign"] == SKILL_ID),
        "ordinary_nonlethal_aggro_seed": (
            seed["actor_id"] == player_id and seed["target_id"] == ENEMY_ID
            and seed["kind_code"] == 1 and seed["result_code"] == 3
            and seed["server_authoritative"] is True and seed["hp_before"] > seed["hp_after"] > 0),
        "one_uninterrupted_loaded_world": (
            len(pre) == case["pre"] and len(resume) == case["resume"]
            and all(scene(row) for row in snapshots)
            and all(row["player_point"] == pre[0]["player_point"] for row in snapshots[:-1])
            and all(a["statistics"]["running_ms"] <= b["statistics"]["running_ms"]
                    for a, b in zip(snapshots, snapshots[1:]))),
        "cached_resource_rejections_before_combat": (
            len(by_stage["pre"]) == case["pre"] and pre_geometry
            and all(row["target_entity_id"] == resource_id for row in pre)
            and all(row["target_id"] == resource_id and row["reason"] == "navigation-unreachable"
                    for row in by_stage["pre"])),
        "real_attacker_and_first_fallback": (
            bool(enemy_hits) and same_cell and fallback["target_entity_id"] == ENEMY_ID
            and len(by_stage["fallback"]) >= 1
            and (case["kind"] == "skin" or len(by_stage["fallback"]) == 1)
            and all(row["target_id"] == ENEMY_ID
                    and row["reason"] == "navigation-unreachable"
                    for row in by_stage["fallback"])),
        "second_dorun_and_authoritative_skill": (
            len(by_stage["combat"]) == (2 if case["kind"] == "skin" else 1)
            and [row["navigation_id"] for row in by_stage["combat"]] == list(range(
                case["pre"] + len(by_stage["fallback"]) + 1,
                case["pre"] + len(by_stage["fallback"]) + len(by_stage["combat"]) + 1))
            and all(row["target_id"] == ENEMY_ID
                    and row["reason"] == "navigation-unreachable"
                    for row in by_stage["combat"])
            and gate["second_dorun_running_ms"] == fallback["statistics"]["running_ms"] + 1000
            and skin_hit_then_dorun
            and combat["target_entity_id"] == ENEMY_ID
            and len(accepted) == len(hits) == 1 and bool(enemy_hits)
            and enemy_hits[0]["seq"] < accepted[0]["seq"] < hits[0]["seq"]),
        "source_shared_counter_resume": (
            len(by_stage["resume"]) == case["resume"]
            and all(row["target_entity_id"] == resource_id for row in resume)
            and all(row["target_id"] == resource_id and row["reason"] == "navigation-unreachable"
                    for row in by_stage["resume"])
            and not any(row["actor_id"] == player_id and row["target_id"] == resource_id
                        and row["kind_code"] in (1, 2) for row in actions)),
        "exact_source_limit_then_local_exhaustion": (
            exhausted["target_entity_id"] != resource_id
            and not any(row["target_id"] == resource_id for row in exhausted_warnings)
            and (not exhausted_warnings if case["kind"] == "mine" else
                 all(row["target_id"] == ENEMY_ID for row in exhausted_warnings))
            and [row["navigation_id"] for row in core_warnings] == expected_ids
            and [row["navigation_id"] for row in exhausted_warnings]
                == list(range(expected_ids[-1] + 1, expected_ids[-1] + 1 + len(exhausted_warnings)))
            and all(row["reason"] == "navigation-unreachable" for row in warnings)
            and case["resume"] == max(0, case["source_limit"] - 2)),
    }
    if not all(checks.values()):
        raise AssertionError({name: passed for name, passed in checks.items() if not passed})
    return checks
