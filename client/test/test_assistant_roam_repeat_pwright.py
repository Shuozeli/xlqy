"""False-green checks for source RandomMove Chrome route-continuity evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-roam-repeat-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_roam_repeat_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()
PLAYER = "entity/player/Ar12345678"
ORIGIN = [10015, 11534]
EFFECTIVE_END = [9984, 14384]
RUN_ID = 4
MOVEMENT_ID = 23


def trace(*, running_ms: int, moving: bool, motion: dict | None) -> dict:
    return {
        "map_name": SUBJECT.CITY.MAP_NAME,
        "map_ready": True,
        "background_ready": True,
        "background_failed": 0,
        "texture_failed": 0,
        "player_drawn": True,
        "sprite_counts": {"loaded": 12, "loading": 0, "failed": 0,
                          "not_loaded": 0},
        "actor_count": 12,
        "player": {"confirmed": ORIGIN, "moving": moving,
                   "server_motion": motion},
        "assistant": {"running": running_ms > 0, "run_id": RUN_ID,
                      "revision": 2, "phase": "pursuing",
                      "target_entity_id": "", "running_ms": running_ms},
    }


def evidence() -> dict:
    motion = {"movement_id": MOVEMENT_ID, "source": "assistant", "run_id": RUN_ID}
    plan = {
        "event": "motion_plan", "id": PLAYER, "from": ORIGIN,
        "endpoint": EFFECTIVE_END, "waypoint_count": 3,
        "movement_id": MOVEMENT_ID, "mounted": False,
    }
    return {
        "source": {
            "first_raw_city_sample": list(SUBJECT.CITY.CITY_SAMPLE),
            "second_raw_non_city_sample": list(SUBJECT.CITY.NON_CITY_SAMPLE),
        },
        "player_id": PLAYER, "run_id": RUN_ID,
        "city_running_ms": 1_000, "plan_running_ms": 2_000,
        "repeat_running_ms": 3_000,
        "initial": trace(running_ms=0, moving=False, motion=None),
        "city_rejected": trace(running_ms=1_000, moving=False, motion=None),
        "running": trace(running_ms=2_000, moving=True, motion=motion),
        "continued": trace(running_ms=3_000, moving=True, motion=motion),
        "source_path": {
            "request_end": list(SUBJECT.CITY.NON_CITY_SAMPLE),
            "effective_end": EFFECTIVE_END,
            "waypoints": [[9984, 11536], [9984, 12976], EFFECTIVE_END],
        },
        "first_plan": plan,
        "history_after_city": {"gap": False, "events": []},
        "history_after_plan": {"gap": False, "events": [plan]},
        "history_after_repeat": {"gap": False, "events": []},
    }


def test_source_route_continuity_accepts_complete_browser_evidence() -> None:
    # Arrange
    report = evidence()
    # Act
    checks = SUBJECT.assess(report)
    # Assert
    assert len(checks) == 6 and all(checks.values())


@pytest.mark.parametrize(
    ("path", "replacement"),
    [
        (("initial", "map_name"), "试炼幻境"),
        (("continued", "sprite_counts", "failed"), 1),
        (("history_after_city", "events"), [{"event": "motion_plan", "id": PLAYER}]),
        (("source_path", "request_end"), [1, 2]),
        (("first_plan", "endpoint"), [1, 2]),
        (("first_plan", "waypoint_count"), 2),
        (("first_plan", "mounted"), True),
        (("city_rejected", "player", "moving"), True),
        (("running", "assistant", "run_id"), 9),
        (("continued", "assistant", "running_ms"), 2_000),
        (("continued", "assistant", "target_entity_id"), "entity/npc/hidden"),
        (("continued", "player", "moving"), False),
        (("continued", "player", "server_motion", "movement_id"), 24),
        (("history_after_repeat", "events"), [{"event": "motion_stopped", "id": PLAYER}]),
        (("history_after_repeat", "gap"), True),
    ],
)
def test_false_green_families_are_rejected(path: tuple[object, ...], replacement) -> None:
    # Arrange
    report = copy.deepcopy(evidence())
    target = report
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = replacement
    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(report)


def test_browser_claim_explicitly_excludes_internal_dorun_receipt() -> None:
    # Arrange
    narrative = SUBJECT.__doc__
    # Act
    text = narrative.lower()
    # Assert
    assert "cannot observe" in text
    assert "repeated dorun/sendspcrun" in text
    assert "reducer's same-id aaa" in text
