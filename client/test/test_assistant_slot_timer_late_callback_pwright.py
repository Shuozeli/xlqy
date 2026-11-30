"""Offline AAA checks for the late MainLoop callback browser evidence gate."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-slot-timer-late-callback-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_slot_timer_late_callback", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def action(seq: int, result: int, *, skill: str = SUBJECT.SKILL_ID,
           target: str = SUBJECT.TARGET_ID) -> dict:
    return {
        "seq": seq, "actor_id": "entity/player/Ar12345678",
        "target_id": target, "skill_id": skill, "kind_code": 2,
        "result_code": result,
    }


def stage(label: str, running_ms: int, accepted: list[int], resolved: list[int],
          releases: list[str]) -> dict:
    return {
        "label": label, "running_ms": running_ms,
        "run_id": 7, "assistant_running": True,
        "assistant_target_id": SUBJECT.TARGET_ID,
        "map_name": SUBJECT.MAP, "map_ready": True,
        "background": {"ready": True, "failed": 0},
        "textures": {"loaded": 18, "loading": 0, "not_loaded": 0, "failed": 0},
        "actor_sprites": {"loaded": 3, "loading": 0, "not_loaded": 0, "failed": 0},
        "actor_count": 3, "unrendered_ids": [],
        "player": {
            "id": "entity/player/Ar12345678", "point": [7_222, 5_488],
            "sprite_drawn": True, "life": 1_000, "moving": False,
            "route_destination": None,
        },
        "target": {
            "id": SUBJECT.TARGET_ID, "name": SUBJECT.TARGET_NAME,
            "kind": "enemy", "hp_max": 999_999,
            "point": [7_200, 5_488],
            "life": 999_999, "rendered_as": "sprite",
            "has_sprite": True, "frame_url": "/npc/八卦极冰阵?d=0&f=0",
        },
        "clock_paused": True,
        "source_passability": {
            "player_cell_value": 0, "target_cell_value": 0,
            "segment_from_previous_clear": True,
            "previous_confirmed": [7_222, 5_488],
        },
        "accepted_seqs": accepted, "resolved_seqs": resolved,
        "released_cast_ids": releases,
    }


def valid_report() -> dict:
    return {
        "source_sha256": SUBJECT.SOURCE_SHA256,
        "original_source_lines": SUBJECT.SOURCE_LINES,
        "source_fixture": {
            "template_id": f"npc-template/npc-list/{SUBJECT.TARGET_NAME}",
            "life_max": 999_999, "stage": SUBJECT.STAGE, "stage_cell_value": 0,
            "projectile_first_sweep_start": 32,
            "projectile_aoe_half_width": 16,
            "same_cell_offset_east": [17, 27],
        },
        "combat_arrival": {
            "confirmed": [7_222, 5_488], "moving": False,
            "route_destination": None,
            "ordinary_run_interrupt": {
                "interrupted_at": [7_222, 5_488],
                "requested": [7_222, 5_488],
            },
        },
        "server_pid": 12345, "server_command_verified": True,
        "server_binary_sha256": "a" * 64,
        "backend_origin": "http://dev.example.com:14827",
        "run_id": 7, "player_id": "entity/player/Ar12345678",
        "config": {
            "attack_slot_0": {"quick_slot": 0, "disabled": False,
                              "min_interval_ms": SUBJECT.INTERVAL_MS},
            "f1": SUBJECT.SKILL_ID,
            "combat_filter": [SUBJECT.TARGET_NAME],
        },
        "stages": {
            "first": stage("first", 14_000, [1], [], []),
            "late_5000": stage("late_5000", 15_000, [1], [2], ["cast-1"]),
            "next_1000": stage("next_1000", 16_000, [1], [2], ["cast-1"]),
            "third_callback": stage("third_callback", 17_000, [1, 3], [2],
                                    ["cast-1", "cast-2"]),
        },
        "actions": [action(1, 1), action(2, 3), action(3, 1)],
    }


def test_same_cell_source_fallback_preserves_stationary_timer_proof() -> None:
    # Arrange: a 22-unit offset from the enemy's centre remains in the same
    # source cell, so source FindPath rejects an unready-skill DoRun.
    evidence = valid_report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert checks["stable_living_rendered_scene"] is True
    assert checks["same_source_cell_projectile_geometry"] is True
    assert checks["authoritative_cast_on_third_callback_only"] is True


def test_stationary_barrier_waits_only_on_client_state_without_admitting_tick() -> None:
    # Arrange
    waits = []

    class Browser:
        def wait(self, expression: str) -> None:
            waits.append(expression)

    # Act
    SUBJECT.wait_stationary_without_clock_step(Browser())

    # Assert
    assert len(waits) == 1
    assert ".player.moving===false" in waits[0]
    assert ".player.route_destination===null" in waits[0]


def test_one_late_callback_then_two_normal_callbacks_allows_only_third_cast() -> None:
    # Arrange
    evidence = valid_report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())
    assert set(checks) == {
        "source_identity", "original_fallback_provenance", "source_fixture_identity",
        "isolated_server_attested",
        "saved_three_second_first_attack_slot",
        "one_admitted_callback_per_advance",
        "authoritative_cast_on_third_callback_only",
        "only_selected_skill_and_target", "same_source_cell_projectile_geometry",
        "stable_living_rendered_scene",
    }


@pytest.mark.parametrize("change", [
    lambda r: r["stages"]["late_5000"].update(running_ms=19_000),
    lambda r: r["stages"]["next_1000"].update(running_ms=15_000),
    lambda r: r["stages"]["third_callback"].update(running_ms=19_000),
    lambda r: r["stages"]["late_5000"].update(accepted_seqs=[1, 3]),
    lambda r: r["stages"]["next_1000"].update(accepted_seqs=[1, 3]),
    lambda r: r["stages"]["third_callback"].update(accepted_seqs=[1]),
    lambda r: r["stages"]["late_5000"].update(resolved_seqs=[]),
    lambda r: r["stages"]["late_5000"].update(released_cast_ids=[]),
    lambda r: r["actions"].pop(),
    lambda r: r["actions"][2].update(seq=2),
    lambda r: r["actions"][2].update(skill_id="道家/符术/002"),
    lambda r: r["actions"][2].update(target_id="another-target"),
    lambda r: r["actions"][2].update(kind_code=1),
    lambda r: r["config"]["attack_slot_0"].update(min_interval_ms=1_000),
    lambda r: r["config"].update(combat_filter=["other"]),
    lambda r: r.update(source_sha256="0" * 64),
    lambda r: r["source_fixture"].update(stage_cell_value=65535),
    lambda r: r["source_fixture"].update(projectile_first_sweep_start=0),
    lambda r: r["combat_arrival"].update(moving=True),
    lambda r: r["combat_arrival"].update(confirmed=[7_200, 5_488]),
    lambda r: r.update(original_source_lines={}),
    lambda r: r.update(server_command_verified=False),
    lambda r: r["stages"]["late_5000"].update(assistant_running=False),
    lambda r: r["stages"]["next_1000"].update(run_id=8),
    lambda r: r["stages"]["third_callback"].update(assistant_target_id=""),
    lambda r: r["stages"]["next_1000"].update(clock_paused=False),
    lambda r: r["stages"]["late_5000"]["player"].update(life=0),
    lambda r: r["stages"]["late_5000"]["player"].update(moving=True),
    lambda r: r["stages"]["late_5000"]["player"].update(point=[7_000, 5_488]),
    lambda r: r["stages"]["next_1000"]["player"].update(point=[7_264, 5_488]),
    lambda r: r["stages"]["late_5000"]["source_passability"].update(player_cell_value=1),
    lambda r: r["stages"]["next_1000"]["source_passability"].update(target_cell_value=1),
    lambda r: r["stages"]["next_1000"]["source_passability"].update(segment_from_previous_clear=False),
    lambda r: r["stages"]["third_callback"]["source_passability"].update(previous_confirmed=[0, 0]),
    lambda r: r["stages"]["next_1000"]["target"].update(life=0),
    lambda r: r["stages"]["next_1000"]["target"].update(hp_max=1_000),
    lambda r: r["stages"]["next_1000"]["target"].update(name="other"),
    lambda r: r["stages"]["next_1000"]["target"].update(point=[8_000, 5_488]),
    lambda r: r["stages"]["third_callback"]["target"].update(has_sprite=False),
    lambda r: r["stages"]["next_1000"].update(unrendered_ids=[SUBJECT.TARGET_ID]),
    lambda r: r["stages"]["late_5000"]["actor_sprites"].update(failed=1),
    lambda r: r["stages"]["third_callback"]["textures"].update(loading=1),
    lambda r: r["stages"]["third_callback"].update(map_ready=False),
])
def test_assessment_rejects_premature_cast_or_unproven_scene(change) -> None:
    # Arrange
    evidence = copy.deepcopy(valid_report())
    change(evidence)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(evidence)


@pytest.mark.parametrize("page,backend", [
    ("http://dev.example.com:9391/game?debug-simulation=1"
     "&server-port=14823&asset-base=http%3A%2F%2Fdev.example.com%3A14823",
     "http://dev.example.com:14823"),
    ("http://127.0.0.1:9391/game?debug-simulation=1&server-port=14827"
     "&asset-base=http%3A%2F%2F127.0.0.1%3A14827",
     "http://127.0.0.1:14827"),
    ("http://dev.example.com:9391/game?debug-simulation=1"
     "&server-port=14827&asset-base=http%3A%2F%2Fdev.example.com%3A14828",
     "http://dev.example.com:14827"),
])
def test_isolated_guard_rejects_public_or_mismatched_page_before_process_access(
    page: str, backend: str, monkeypatch: pytest.MonkeyPatch,
) -> None:
    # Arrange
    monkeypatch.setattr(SUBJECT.subprocess, "run", lambda *args, **kwargs: pytest.fail("process touched"))

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.validate_isolated_backend(page, backend, 1, Path("/missing/server"), "a" * 64)


def test_saved_config_gate_rejects_wrong_first_attack_slot() -> None:
    # Arrange
    config = {
        "saved_activities": [
            {"kind": "combat", "enabled": True, "name_filter_enabled": True,
             "include_exact_names": [SUBJECT.TARGET_NAME]},
        ],
        "saved_attack_skills": [
            {"quick_slot": 0, "disabled": False, "min_interval_ms": 1_000},
        ],
        "server_revision": 2,
    }
    hud = {"quick_skill_ids": [SUBJECT.SKILL_ID] + [""] * 9}

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.validate_config(config, hud)


def test_source_fixture_is_a_real_high_life_npc_and_passable_stage() -> None:
    # Arrange
    expected = (SUBJECT.TARGET_NAME, SUBJECT.STAGE)

    # Act
    fixture = SUBJECT.validate_source_fixture()

    # Assert
    assert fixture["template_id"] == f"npc-template/npc-list/{expected[0]}"
    assert fixture["life_max"] == 999_999
    assert fixture["stage"] == expected[1]
    assert fixture["stage_cell"] == [112, 171]
    assert fixture["stage_cell_value"] == 0
    assert len(fixture["monster_catalogue_sha256"]) == 64
    assert len(fixture["obstacle_sha256"]) == 64
    assert len(fixture["skill_catalogue_sha256"]) == 64
    assert fixture["projectile_first_sweep_start"] == 32
    assert fixture["projectile_aoe_half_width"] == 16
    assert fixture["same_cell_offset_east"] == [17, 27]


def test_source_stage_and_showcase_target_are_clear_without_crossing_obstacle() -> None:
    # Arrange: the actual source obstacle grid governs this fixture, not a
    # hand-written browser scene or a pixel-distance-only approximation.
    fixture = SUBJECT.validate_source_fixture()
    obstacle = (SUBJECT.ROOT / fixture["obstacle_file"]).read_bytes()
    stage = list(SUBJECT.STAGE)
    player = [stage[0] + 22, stage[1]]
    cols, rows = fixture["obstacle_cols"], fixture["obstacle_rows"]

    # Act
    source_cells = [SUBJECT.source_collision(point, obstacle, cols, rows)
                    for point in (stage, player)]
    direct = SUBJECT.source_segment_clear(stage, player, obstacle, cols, rows)

    # Assert
    assert source_cells == [0, 0]
    assert direct is True
    assert stage[0] // 64 == player[0] // 64
    assert 32 - 16 <= player[0] - stage[0] <= 32 + 16


def test_same_cell_positioning_uses_ordinary_walk_and_checks_confirmed_actor() -> None:
    # Arrange
    commands = []

    class Browser:
        def ev(self, expression: str):
            commands.append(("ev", expression))
            if expression.startswith("new Promise"):
                return {"interrupted_at": [7_222, 5_488],
                        "requested": [7_222, 5_488]}
            return {"confirmed": [7_222, 5_488], "moving": False,
                    "route_destination": None}

        def pw(self, *args) -> None:
            commands.append(("pw", args))

    report = {}

    # Act
    point = SUBJECT.position_for_same_cell_skill_hit(Browser(), report, list(SUBJECT.STAGE))

    # Assert
    assert point == [7_222, 5_488]
    assert report["combat_arrival"]["confirmed"] == point
    assert "walk 7264 5488" in commands[0][1]
    assert "window.xlqy_cmd('walk '+Math.round(x)+' '+Math.round(y))" in commands[0][1]
    assert commands[1][1][0] == "wait-until"
    assert all("debug/simulation" not in str(command) for command in commands)


def test_ordinary_walk_gate_requires_exact_source_endpoint(monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    state = {
        "confirmed": list(SUBJECT.STAGE), "moving": False,
        "route_destination": None, "waypoints_remaining": 0,
        "last_navigation_request": list(SUBJECT.STAGE), "sprite_drawn": True,
    }

    class Browser:
        def __init__(self) -> None:
            self.commands = []

        def ev(self, expression: str):
            if "window.xlqy_cmd" in expression:
                self.commands.append(expression)
                return True
            return state

    browser = Browser()
    report = {}
    monkeypatch.setattr(SUBJECT.time, "monotonic", lambda: 0)
    monkeypatch.setattr(SUBJECT.time, "sleep", lambda _: pytest.fail("walk slept"))

    # Act
    arrival = SUBJECT.walk_to_stage(browser, report)

    # Assert
    assert arrival == list(SUBJECT.STAGE)
    assert report["walk_arrival"] == state
    assert len(browser.commands) == 1


def test_ordinary_walk_gate_rejects_merely_nearby_stopped_character(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    # Arrange
    state = {
        "confirmed": [SUBJECT.STAGE[0] + 5, SUBJECT.STAGE[1]],
        "moving": False, "route_destination": None, "waypoints_remaining": 0,
        "last_navigation_request": list(SUBJECT.STAGE), "sprite_drawn": True,
    }

    class Browser:
        def ev(self, expression: str):
            return True if "window.xlqy_cmd" in expression else state

    times = iter([0, 0, 361, 361])
    monkeypatch.setattr(SUBJECT.time, "monotonic", lambda: next(times))
    monkeypatch.setattr(SUBJECT.time, "sleep", lambda _: None)

    # Act / Assert
    with pytest.raises(TimeoutError, match="did not reach exact source cell"):
        SUBJECT.walk_to_stage(Browser(), {})
