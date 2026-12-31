"""AAA anti-false-green guards for the two-account speed-expiry E2E."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path
from types import SimpleNamespace

import pytest


PATH = Path(__file__).with_name("assistant-speed-change-contract.py")
SPEC = importlib.util.spec_from_file_location("assistant_speed_change_contract", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def plan(seq: int) -> dict:
    return {
        "event": "motion_plan", "seq": seq, "id": "entity/player/SpeedOwn",
        "map_id": SUBJECT.MAP, "from": [100, 100], "endpoint": [700, 400],
        "raw_dest": SUBJECT.RAW_DESTINATION, "waypoint_count": 8,
        "speed": SUBJECT.BUFF_SPEED, "movement_id": 2,
        "server_time_ms": 1787788809000, "mounted": False,
    }


def changed(seq: int) -> dict:
    return {
        "event": "motion_reaffirmed", "seq": seq,
        "id": "entity/player/SpeedOwn", "map_id": SUBJECT.MAP,
        "movement_id": 2, "reaffirm_seq": 1, "speed": SUBJECT.BASE_SPEED,
        "position": [200, 150], "raw_dest": SUBJECT.RAW_DESTINATION,
        "server_time_ms": 1787788810000,
    }


def sample(time_ms: int, phase: str, point: list[int]) -> dict:
    return {
        "t_ms": time_ms, "phase": phase, "owner": point.copy(),
        "peer": point.copy(), "owner_motion_id": 2,
        "owner_drawn": True, "peer_sprite": True, "peer_state": 2,
        "owner_position_source": "player.predicted",
        "peer_position_source": "render_intent.world_position",
        "owner_render_time_ms": 1_000 + time_ms,
        "peer_render_time_ms": 1_250 + time_ms,
        "both_render_clocks_paused": True,
        "server_clock_ms": 1787788800000 + time_ms,
        "server_clock_basis": "read-only scheduler phase",
        "server_phase": {"sim_ms": 1787788800000 + time_ms},
    }


def evidence() -> dict:
    return {
        "actor_id": "entity/player/SpeedOwn", "map": SUBJECT.MAP,
        "source": {"skill_id": SUBJECT.SKILL_ID, "speed_bonus": 4,
                   "duration_seconds": 10},
        "server": {"debug_random_seed": 0},
        "fixture": {
            "random_seed": 0,
            "clock": {"kind": "controlled", "unix_ms": 1787788800000},
            "accounts": {"owner": "owner-account", "peer": "peer-account"},
            "characters": {"owner": "SpeedOwn", "peer": "SpeedPeer"},
            "points": {"owner": [100, 100], "peer": [164, 100]},
        },
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "start": {"owner": [100, 100], "peer": [164, 100]},
        "render_ready": True,
        "cast": {"quick_skill_id": SUBJECT.SKILL_ID,
                 "skill_id": SUBJECT.SKILL_ID, "kind": "skill",
                 "result": "accepted", "before_seq": 0, "after_seq": 1,
                 "released": True},
        "city_events": [],
        "source_path": {
            "request_end": SUBJECT.RAW_DESTINATION,
            "effective_end": [700, 400],
            "waypoints": [[180, 140], [260, 180], [340, 220], [420, 260],
                          [500, 300], [580, 340], [640, 372], [700, 400]],
        },
        "events": {
            "owner": [plan(10), changed(12)],
            "peer": [plan(20), changed(22)],
        },
        "run_id_before": 7, "run_id_after": 7,
        "transport_gap": {"owner": False, "peer": False},
        "samples": [
            sample(0, "before", [100, 100]),
            sample(100, "before", [140, 120]),
            sample(200, "before", [180, 140]),
            sample(300, "after", [200, 150]),
            sample(400, "after", [220, 160]),
            sample(500, "after", [240, 170]),
            sample(600, "after", [260, 180]),
        ],
    }


def test_accepts_one_real_two_account_speed_expiry_boundary() -> None:
    # Arrange
    observed = evidence()

    # Act
    checks = SUBJECT.assess(observed)

    # Assert
    assert all(checks.values())


def test_accepts_fast_reaffirm_before_the_actual_four_speed_boundary() -> None:
    # Arrange: the source loop can reaffirm speed 8 before the buff expires.
    observed = evidence()
    for role in ("owner", "peer"):
        plan_row, slow = observed["events"][role]
        fast = copy.deepcopy(slow)
        fast["seq"] = plan_row["seq"] + 1
        fast["speed"] = SUBJECT.BUFF_SPEED
        fast["position"] = [180, 140]
        slow["reaffirm_seq"] = 2
        slow["server_time_ms"] += 1_000
        observed["events"][role] = [plan_row, fast, slow]

    # Act
    checks = SUBJECT.assess(observed)

    # Assert: do not mistake the ordinary speed-8 heartbeat for expiry.
    assert checks["owner_and_peer_receive_same_authoritative_four_speed_boundary"]
    assert all(checks.values())


def test_rejects_a_smooth_peer_drawn_pose_one_second_ahead() -> None:
    # Arrange: a constant offset preserves every per-account continuity bound.
    observed = evidence()
    for row in observed["samples"]:
        row["peer"] = [row["peer"][0] + 300, row["peer"][1] + 150]

    # Act / Assert: both actual draws must agree at the same server instant.
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(observed)
    assert error.value.args[0]["synchronized_drawn_pose_at_shared_server_time"] is False


def test_real_selected_source_skill_has_ten_second_plus_four_contract() -> None:
    # Arrange: importing the browser runner must not itself open Chrome.
    runner_path = Path(__file__).with_name("assistant-speed-change-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_speed_change_pwright", runner_path)
    assert spec is not None and spec.loader is not None
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    if not runner.ORIGINAL_SOURCE_ROOT.is_dir():
        pytest.skip("set XLQY_ORIGINAL_SOURCE to a local original-source checkout")

    # Act
    source = runner.source_gate()

    # Assert
    assert source["skill_id"] == SUBJECT.SKILL_ID
    assert source["speed_bonus"] == 4
    assert source["duration_seconds"] == 10


def test_world_fixture_declares_real_skill_and_two_distinct_characters() -> None:
    # Arrange
    import json

    path = Path(__file__).with_name("fixtures") / "assistant-speed-change.world.json"

    # Act
    world = json.loads(path.read_text(encoding="utf-8"))

    # Assert
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == "assistant/speed-change-expiry"
    assert world["clock"] == {"kind": "controlled", "unix_ms": 1787788800000}
    assert world["random_seed"] == 0
    owner, peer = world["accounts"]
    assert owner["id"] != peer["id"]
    assert owner["characters"][0]["name"] != peer["characters"][0]["name"]
    assert owner["characters"][0]["skills"] == [
        {"skill": SUBJECT.SKILL_ID, "level": 1},
    ]
    assert owner["characters"][0]["quick_skills"] == [
        {"slot": 0, "skill": SUBJECT.SKILL_ID},
    ]


def test_visible_peer_fixture_changes_only_a_passable_observer_position() -> None:
    # Arrange: preserve the original declaration for the earlier b/c receipts.
    import json

    directory = Path(__file__).with_name("fixtures")
    original = json.loads((directory / "assistant-speed-change.world.json").read_text())
    visible = json.loads((directory / "assistant-speed-change-peer-visible.world.json").read_text())

    # Act
    new_point = visible["accounts"][1]["characters"][0]["location"]
    old_point = original["accounts"][1]["characters"][0]["location"]
    normalized = copy.deepcopy(visible)
    normalized["accounts"][1]["characters"][0]["location"] = old_point

    # Assert: the source skill, route origin, and identity are byte-for-byte
    # equivalent JSON values; only the camera observer has moved.
    assert normalized == original
    assert new_point == {"map": SUBJECT.MAP, "x": 8366, "y": 7992}
    grid = browser_runner().MOTION.source_map()
    assert browser_runner().MOTION.passable(grid, [new_point["x"], new_point["y"]])
    for owner_point in ([8142, 7777], [8608, 8207]):
        assert abs(owner_point[0] - new_point["x"]) < 300
        assert abs(owner_point[1] - new_point["y"]) < 300


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("same_account", "real_source_skill_and_two_ready_accounts"),
        ("failed_sprite", "visible_continuous_pose_at_source_frame_rate"),
        ("cast_rejected", "real_source_skill_and_two_ready_accounts"),
        ("wrong_skill", "real_source_skill_and_two_ready_accounts"),
        ("wrong_seed", "real_source_skill_and_two_ready_accounts"),
        ("city_plan", "source_roam_initial_typed_eight_speed_plan"),
        ("missing_initial_plan", "source_roam_initial_typed_eight_speed_plan"),
        ("initial_four", "source_roam_initial_typed_eight_speed_plan"),
        ("wrong_raw_destination", "source_roam_initial_typed_eight_speed_plan"),
        ("short_route", "source_roam_initial_typed_eight_speed_plan"),
        ("missing_owner_reaffirm", "owner_and_peer_receive_same_authoritative_four_speed_boundary"),
        ("missing_peer_reaffirm", "owner_and_peer_receive_same_authoritative_four_speed_boundary"),
        ("owner_stays_fast", "owner_and_peer_receive_same_authoritative_four_speed_boundary"),
        ("new_movement", "owner_and_peer_receive_same_authoritative_four_speed_boundary"),
        ("different_reaffirm_seq", "owner_and_peer_receive_same_authoritative_four_speed_boundary"),
        ("stopped", "one_retained_route_and_no_transport_gap"),
        ("transport_gap", "one_retained_route_and_no_transport_gap"),
        ("owner_teleport", "visible_continuous_pose_at_source_frame_rate"),
        ("peer_teleport", "visible_continuous_pose_at_source_frame_rate"),
        ("missing_peer_pose", "visible_continuous_pose_at_source_frame_rate"),
        ("authority_as_drawn_pose", "visible_continuous_pose_at_source_frame_rate"),
        ("missing_position_source", "visible_continuous_pose_at_source_frame_rate"),
        ("owner_old_speed_after", "visible_continuous_pose_at_source_frame_rate"),
        ("peer_old_speed_after", "visible_continuous_pose_at_source_frame_rate"),
        ("never_fast_before", "visible_continuous_pose_at_source_frame_rate"),
        ("stalled_after", "visible_continuous_pose_at_source_frame_rate"),
    ),
)
def test_rejects_a_specific_false_green(mutation: str, failed: str) -> None:
    # Arrange
    observed = copy.deepcopy(evidence())
    if mutation == "same_account":
        observed["fixture"]["accounts"]["peer"] = "owner-account"
    elif mutation == "failed_sprite":
        observed["samples"][3]["peer_sprite"] = False
    elif mutation == "cast_rejected":
        observed["cast"]["result"] = "rejected"
    elif mutation == "wrong_skill":
        observed["cast"]["skill_id"] = "invented"
    elif mutation == "wrong_seed":
        observed["server"]["debug_random_seed"] = 1
    elif mutation == "city_plan":
        observed["city_events"] = [plan(1)]
    elif mutation == "missing_initial_plan":
        observed["events"]["owner"].pop(0)
    elif mutation == "initial_four":
        observed["events"]["owner"][0]["speed"] = 4
    elif mutation == "wrong_raw_destination":
        observed["events"]["owner"][0]["raw_dest"] = [700, 400]
    elif mutation == "short_route":
        for role in ("owner", "peer"):
            observed["events"][role][0]["endpoint"] = [300, 200]
        observed["source_path"]["effective_end"] = [300, 200]
    elif mutation == "missing_owner_reaffirm":
        observed["events"]["owner"].pop()
    elif mutation == "missing_peer_reaffirm":
        observed["events"]["peer"].pop()
    elif mutation == "owner_stays_fast":
        observed["events"]["owner"][1]["speed"] = 8
    elif mutation == "new_movement":
        observed["events"]["peer"][1]["movement_id"] = 3
    elif mutation == "different_reaffirm_seq":
        observed["events"]["peer"][1]["reaffirm_seq"] = 2
    elif mutation == "stopped":
        observed["events"]["owner"].append({
            "event": "motion_stopped", "id": observed["actor_id"],
            "movement_id": 2,
        })
    elif mutation == "transport_gap":
        observed["transport_gap"]["peer"] = True
    elif mutation == "owner_teleport":
        observed["samples"][3]["owner"][0] += 128
    elif mutation == "peer_teleport":
        observed["samples"][3]["peer"][1] += 96
    elif mutation == "missing_peer_pose":
        observed["samples"][3]["peer"] = [None, None]
    elif mutation == "authority_as_drawn_pose":
        observed["samples"][3]["peer_position_source"] = "world_x/world_y"
    elif mutation == "missing_position_source":
        observed["samples"][3].pop("peer_position_source")
    elif mutation == "owner_old_speed_after":
        observed["samples"][4]["owner"][0] = 240
    elif mutation == "peer_old_speed_after":
        observed["samples"][4]["peer"][0] = 240
    elif mutation == "never_fast_before":
        observed["samples"][1]["owner"] = [120, 110]
        observed["samples"][1]["peer"] = [120, 110]
        observed["samples"][2]["owner"] = [140, 120]
        observed["samples"][2]["peer"] = [140, 120]
    elif mutation == "stalled_after":
        for row in observed["samples"][4:]:
            row["owner"] = [200, 150]
            row["peer"] = [200, 150]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(observed)
    assert error.value.args[0][failed] is False


def browser_runner():
    path = Path(__file__).with_name("assistant-speed-change-pwright.py")
    spec = importlib.util.spec_from_file_location("speed_pose_observation", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_pair_advance_presents_both_render_clocks_before_server_tick(monkeypatch) -> None:
    # Arrange
    runner = browser_runner()
    calls = []
    monkeypatch.setattr(
        runner.REPLAY, "advance_render_clocks",
        lambda owner, peer, milliseconds: calls.append(
            ("render", owner, peer, milliseconds)
        ),
    )
    monkeypatch.setattr(
        runner.REPLAY, "server_clock",
        lambda backend, command, milliseconds: calls.append(
            ("server", backend, command, milliseconds)
        ),
    )

    # Act
    runner.advance_pair("owner", "peer", "backend", 100)

    # Assert
    assert calls == [
        ("render", "owner", "peer", 100),
        ("server", "backend", "advance", 100),
    ]


def test_login_pauses_server_before_accounts_and_each_render_clock(monkeypatch) -> None:
    # Arrange
    runner = browser_runner()
    calls = []

    class Browser:
        def __init__(self, role):
            self.role = role

        def ev(self, expression):
            if expression == runner.R + ".timeline":
                return {"paused": True, "seconds": 0.0}
            assert expression == "window.xlqy_time('pause',0);true"
            calls.append((self.role, "render_pause"))
            return True

        def wait(self, expression):
            assert expression.endswith(".timeline.paused===true")
            calls.append((self.role, "render_paused"))

    owner, peer = Browser("owner"), Browser("peer")
    monkeypatch.setattr(
        runner.REPLAY, "server_clock",
        lambda backend, command: calls.append(("server", command)),
    )
    monkeypatch.setattr(runner.MOTION, "select", lambda browser: None)
    monkeypatch.setattr(
        runner.MOTION, "login_seeded",
        lambda browser, url, account, name: (
            calls.append((browser.role, "login", account, name)) or {"opened": True}
        ),
    )
    report = {"fixture": {
        "accounts": {"owner": "owner-account", "peer": "peer-account"},
        "characters": {"owner": "SpeedOwn", "peer": "SpeedPeer"},
    }, "websockets": {}}
    args = SimpleNamespace(url="page", backend_url="backend")

    # Act
    runner.prepare_accounts(owner, peer, args, report)

    # Assert
    assert calls == [
        ("server", "pause"),
        ("owner", "login", "owner-account", "SpeedOwn"),
        ("owner", "render_pause"),
        ("owner", "render_paused"),
        ("peer", "login", "peer-account", "SpeedPeer"),
        ("peer", "render_pause"),
        ("peer", "render_paused"),
    ]
    assert report["paused"] is True
    assert report["websockets"] == {"owner": {"opened": True},
                                    "peer": {"opened": True}}


def test_samples_actual_peer_sprite_pose_separately_from_authority() -> None:
    # Arrange
    runner = browser_runner()
    local = {"player": {"predicted": [110, 55]}}
    remote = {"remote": {"world_x": 100, "world_y": 50,
                         "authoritative_world_x": 100, "authoritative_world_y": 50,
                         "render_intent": {"world_position": [112.5, 56.25]}}}

    # Act
    observed = runner.observed_positions(local, remote)

    # Assert
    assert observed["peer"] == [112.5, 56.25]
    assert observed["peer_authoritative"] == [100, 50]
    assert observed["peer_position_source"] == "render_intent.world_position"


@pytest.mark.parametrize("intent", [None, {}, {"world_position": []}])
def test_missing_drawn_pose_cannot_fall_back_to_authority(intent) -> None:
    # Arrange
    runner = browser_runner()
    local = {"player": {"predicted": [110, 55]}}
    actor = {"world_x": 100, "world_y": 50,
             "authoritative_world_x": 100, "authoritative_world_y": 50}
    if intent is not None:
        actor["render_intent"] = intent

    # Act / Assert
    with pytest.raises((KeyError, AssertionError)):
        runner.observed_positions(local, {"remote": actor})
