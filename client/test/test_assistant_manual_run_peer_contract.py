"""Offline regression tests for the two-account manual Run browser assessor."""

from __future__ import annotations

from copy import deepcopy

import pytest

from assistant_manual_run_peer_contract import STAGES, assess, terminal_probe_step


@pytest.mark.parametrize(
    ("frames_advanced", "predicted", "expected_step"),
    (
        (0, [8142, 7777], 20),
        (1030, [8500, 11600], 20),
        (1049, [8500, 11600], 1),
        (1050, [8500, 11600], 1),
        (800, [8160, 15480], 1),
    ),
)
def test_terminal_probe_samples_prior_blocked_stop_window(
    frames_advanced: int, predicted: list[int], expected_step: int,
) -> None:
    # Arrange: r3 saw Stop at loop frame 1,095, then a new Plan five frames later.
    endpoint = [8160, 15536]

    # Act
    step = terminal_probe_step(frames_advanced, 4000, predicted, endpoint)

    # Assert
    assert step == expected_step


def evidence() -> dict:
    actor = "entity/player/MotionOwn"
    sample = [9734, 18406]
    click = [8442, 7792]
    plan = {"event": "motion_plan", "id": actor, "seq": 11,
            "from": [8142, 7777], "raw_dest": sample, "movement_id": 9}
    run = {"event": "pose", "id": actor, "seq": 12,
           "pose": "run", "raw_dest": click}
    reaffirm = {"event": "motion_reaffirmed", "id": actor, "seq": 13,
                "raw_dest": sample, "movement_id": 9}
    stop = {"event": "motion_stopped", "id": actor, "seq": 14,
            "reason": "arrived", "movement_id": 9}
    observations = {}
    for stage in STAGES:
        observations[stage] = {
            "assistant": {"running": True, "phase": "roaming", "run_id": 43,
                          "runtime_revision": 8, "stop_reason": "none"},
            "owner": {"confirmed": [8142, 7777], "predicted": [8142, 7777],
                      "moving": True,
                      "server_motion": {"movement_id": 9}},
            "peer": {"state": 2, "visible": True, "sprite_drawn": True,
                     "authoritative": [8142, 7777],
                     "render_position": [8142.0, 7777.0]},
            "phase": {"mainloop_counter": 2, "sim_ms": 2000},
        }
    observations["after_motion_sample"]["owner"]["predicted"] = [8150, 7777]
    observations["after_motion_sample"]["peer"]["render_position"] = [8150.0, 7777.0]
    observations["after_motion_sample"]["phase"]["sim_ms"] = 2040
    observations["after_callback"]["owner"]["predicted"] = [8174, 7777]
    observations["after_callback"]["peer"]["render_position"] = [8174.0, 7777.0]
    observations["after_callback"]["phase"].update(
        mainloop_counter=3, sim_ms=2080)
    observations["after_route_end_stand"]["owner"].update(
        confirmed=[9734, 18406], moving=False, server_motion=None)
    observations["after_route_end_stand"]["peer"].update(
        state=None, visible=False, sprite_drawn=False, authoritative=None,
        render_position=None)
    observations["after_route_end_stand"]["phase"].update(
        mainloop_counter=135, sim_ms=134080)
    return {
        "actor_id": actor,
        "accounts": {"owner": "assistant-peer-motion-owner",
                     "peer": "assistant-peer-motion-peer"},
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "render_ready": True,
        "start": [8142, 7777],
        "sampled_destination": sample,
        "sampled_before_manual_run": True,
        "source_path": {"request_end": sample},
        "pointer_action": {"driver": "real-pointer", "target": "map-ground",
                           "observed_navigation_request": click},
        "manual_run_seq": 12,
        "owner_cursor_after_run": 11,
        "motion_sample": {"basis": "owner-and-peer-typed-render-positions",
                          "peer_from": [8142.0, 7777.0],
                          "peer_to": [8150.0, 7777.0],
                          "natural_frames": 1,
                          "raw_c2s_move_coverage":
                          "not-observable-from-browser-history"},
        "callback": {"origin": "natural-main-loop", "mainloop_counter_before": 2,
                     "mainloop_counter_after": 3,
                     "event_seq": {"owner": 13, "peer": 13},
                     "trace": {"before": {"mainloop_counter": 2},
                               "after": {"mainloop_counter": 3}}},
        "route_end": {"kind": "typed-motion-stopped-stand-pose",
                      "natural_frames": 3300,
                      "event_seq": {"owner": 14},
                      "peer_coverage": "out-of-visibility",
                      "raw_c2s_stand_coverage":
                      "not-observable-from-browser-history"},
        "transport_gap": {"owner": False, "peer": False},
        "events": {"owner": deepcopy([plan, reaffirm, stop]),
                   "peer": deepcopy([plan, run, reaffirm])},
        "observations": observations,
    }


def test_complete_two_account_manual_run_lifecycle_passes() -> None:
    # Arrange
    report = evidence()

    # Act
    checks = assess(report)

    # Assert
    assert len(checks) == 6
    assert all(checks.values())


@pytest.mark.parametrize("stage", STAGES)
def test_manual_override_at_any_lifecycle_stage_fails(stage: str) -> None:
    # Arrange
    report = evidence()
    report["observations"][stage]["assistant"]["running"] = False
    report["observations"][stage]["assistant"]["stop_reason"] = "manual_override"

    # Act / Assert
    with pytest.raises(AssertionError, match="same_run_id"):
        assess(report)


def test_wrong_peer_raw_run_fails() -> None:
    # Arrange
    report = evidence()
    report["events"]["peer"][1]["raw_dest"] = [9000, 9000]

    # Act / Assert
    with pytest.raises(AssertionError, match="real_ground_click"):
        assess(report)


@pytest.mark.parametrize("role", ("owner", "peer"))
def test_reaffirm_to_clicked_instead_of_sampled_destination_fails(role: str) -> None:
    # Arrange
    report = evidence()
    index = 1 if role == "owner" else 2
    report["events"][role][index]["raw_dest"] = [8442, 7792]

    # Act / Assert
    with pytest.raises(AssertionError, match="natural_callback"):
        assess(report)


def test_unmoved_peer_typed_render_sample_fails() -> None:
    # Arrange
    report = evidence()
    report["motion_sample"]["peer_to"] = [8142.0, 7777.0]
    report["observations"]["after_motion_sample"]["peer"]["render_position"] = [8142.0, 7777.0]

    # Act / Assert
    with pytest.raises(AssertionError, match="typed_render_motion_sample"):
        assess(report)


def test_authoritative_checkpoint_claim_is_rejected_without_raw_move_evidence() -> None:
    # Arrange: a typed visual sample cannot be relabeled as C2sMove proof.
    report = evidence()
    report["motion_sample"]["basis"] = "authoritative-peer-entity-position"

    # Act / Assert
    with pytest.raises(AssertionError, match="typed_render_motion_sample"):
        assess(report)


def test_premature_peer_replan_before_raw_run_fails() -> None:
    # Arrange
    report = evidence()
    premature = deepcopy(report["events"]["peer"][0])
    premature.update(seq=12, movement_id=10)
    report["events"]["peer"].insert(1, premature)
    report["events"]["peer"][2]["seq"] = 13
    report["manual_run_seq"] = 13
    report["events"]["peer"][3]["seq"] = 14
    report["callback"]["event_seq"]["peer"] = 14

    # Act / Assert
    with pytest.raises(AssertionError, match="real_ground_click"):
        assess(report)


def test_changed_assistant_run_id_at_callback_fails() -> None:
    # Arrange
    report = evidence()
    report["observations"]["after_callback"]["assistant"]["run_id"] = 44

    # Act / Assert
    with pytest.raises(AssertionError, match="same_run_id"):
        assess(report)


def test_missing_owner_typed_route_end_fails() -> None:
    # Arrange
    report = evidence()
    report["events"]["owner"].pop()

    # Act / Assert
    with pytest.raises(AssertionError, match="owner_typed_route_end"):
        assess(report)


def test_stop_then_next_plan_without_sampled_stand_remains_inconclusive() -> None:
    # Arrange: r3 received a blocked Stop, then a new Plan 200 ms later.
    # The final screenshot of that batch was running, not a sampled Stand.
    report = evidence()
    report["events"]["owner"].append({
        "event": "motion_plan", "id": report["actor_id"], "seq": 15,
        "movement_id": 10, "raw_dest": [21214, 16833],
    })
    report["observations"]["after_route_end_stand"]["owner"].update(
        moving=True, server_motion={"movement_id": 10},
    )

    # Act / Assert: a typed Stop packet alone must not be labeled a Stand pose.
    with pytest.raises(AssertionError, match="owner_typed_route_end"):
        assess(report)


def test_peer_terminal_observed_stand_passes_when_it_remains_visible() -> None:
    # Arrange
    report = evidence()
    peer_stop = deepcopy(report["events"]["owner"][-1])
    report["events"]["peer"].append(peer_stop)
    report["route_end"]["event_seq"]["peer"] = peer_stop["seq"]
    report["route_end"]["peer_coverage"] = "observed-stand"
    report["observations"]["after_route_end_stand"]["peer"].update(
        state=1, visible=True, sprite_drawn=True)

    # Act
    checks = assess(report)

    # Assert
    assert checks["owner_typed_route_end_has_stand_pose_and_honest_peer_coverage"]


def test_peer_terminal_claim_requires_visible_stand_evidence() -> None:
    # Arrange
    report = evidence()
    report["route_end"]["peer_coverage"] = "observed-stand"

    # Act / Assert
    with pytest.raises(AssertionError, match="owner_typed_route_end"):
        assess(report)


def test_transport_gap_fails() -> None:
    # Arrange
    report = evidence()
    report["transport_gap"]["peer"] = True

    # Act / Assert
    with pytest.raises(AssertionError, match="transport_gap"):
        assess(report)
