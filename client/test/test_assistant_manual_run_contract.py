"""Red-first, browser-free contract for source Assistant/manual-Run coexistence."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

from assistant_manual_run_contract import assess


ROOT = Path(__file__).resolve().parents[2]


def source_evidence() -> dict:
    def status() -> dict:
        return {
            "assistant": {
                "running": True,
                "run_id": 7,
                "runtime_revision": 3,
                "phase": "searching",
                "stop_reason": "none",
            }
        }

    return {
        "actor_id": "entity/player/ManualRunner",
        "manual_run_event_seq": 8,
        "sampled_before_manual_run": True,
        "sampled_destination": [9734, 18406],
        "pointer_action": {"driver": "real-pointer", "target": "map-ground"},
        "observations": {
            "before_manual_run": status(),
            "after_run": status(),
            "after_move_checkpoint": status(),
            "after_callback": status(),
            "after_route_end_stand": status(),
        },
        "callback": {
            "origin": "natural-main-loop",
            "mainloop_counter_before": 2,
            "mainloop_counter_after": 3,
            "event_seq": 9,
        },
        "transport": {
            "gap": False,
            "events": [
                {
                    "seq": 8,
                    "id": "entity/player/ManualRunner",
                    "event": "player_run",
                    "raw_dest": [8256, 7872],
                },
                {
                    "seq": 9,
                    "id": "entity/player/ManualRunner",
                    "event": "motion_reaffirmed",
                    "raw_dest": [9734, 18406],
                },
            ],
        },
    }


def test_source_contract_accepts_a_sampled_manual_run_continuation() -> None:
    # Arrange
    evidence = source_evidence()

    # Act
    checks = assess(evidence)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize("packet", ["after_run", "after_move_checkpoint", "after_route_end_stand"])
def test_source_contract_rejects_a_manual_override_at_each_movement_packet(packet: str) -> None:
    # Arrange
    evidence = source_evidence()
    evidence["observations"][packet]["assistant"]["running"] = False
    evidence["observations"][packet]["assistant"]["stop_reason"] = "manual_override"

    # Act / Assert
    with pytest.raises(AssertionError):
        assess(evidence)


def test_source_contract_rejects_changed_run_id_or_unsampled_callback() -> None:
    # Arrange
    changed_run = source_evidence()
    changed_run["observations"]["after_callback"]["assistant"]["run_id"] = 8
    wrong_destination = source_evidence()
    wrong_destination["transport"]["events"][-1]["raw_dest"] = [9000, 9000]

    # Act / Assert
    with pytest.raises(AssertionError):
        assess(changed_run)
    with pytest.raises(AssertionError):
        assess(wrong_destination)


def test_old_click_stops_assistant_report_is_not_source_parity() -> None:
    # Arrange: the old browser assessor labels this source-equivalent even
    # though it records a running Assistant stopped by an ordinary map click.
    old = {
        "pointer_action": {"driver": "real-pointer"},
        "after_override": {
            "assistant": {
                "running": False,
                "phase": "idle",
                "stop_reason": "manual_override",
                "stop_reason_label": "已由手动操作接管",
            },
            "player": {"sprite_drawn": True},
            "actors": {"failed": 0},
        },
        "assistant_window_closed": True,
    }
    path = Path(__file__).with_name("assistant-manual-override-pwright.py")
    spec = importlib.util.spec_from_file_location("old_assistant_manual_override", path)
    assert spec is not None and spec.loader is not None
    old_assessor = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(old_assessor)

    # Act / Assert: red until the existing E2E assessor stops rewarding the
    # contrary-to-source click-stops behavior.
    with pytest.raises(AssertionError):
        old_assessor.assess(old)


def test_run_checkpoint_and_route_end_stand_are_not_manual_override_commands() -> None:
    # Arrange: this is the narrow server intake boundary for ordinary source
    # Run, its position checkpoint, and route-end Stand. No Rust build needed.
    source = (ROOT / "server/crates/server/src/assistant.rs").read_text()
    body = source.split("pub fn is_manual_override_command", 1)[1].split("#[derive(Debug)]", 1)[0]

    # Act / Assert: red against the current broad command classifier.
    for variant in ("Run", "Move", "Stand"):
        assert f"C2sMsg::{variant} {{ .. }}" not in body
