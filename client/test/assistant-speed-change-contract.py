"""Pure evidence contract for a real Assistant Run speed-expiry browser proof.

This module never opens Chrome or mutates the game. Missing owner transport,
an unchanged speed, a fresh route, a peer teleport, or a stalled actor all fail.
"""

from __future__ import annotations

from math import ceil, isfinite


SKILL_ID = "释家/武道/009"
MAP = "杭州城"
RAW_DESTINATION = [9734, 18406]
BASE_SPEED = 4
BUFF_SPEED = 8
SOURCE_FRAME_MS = 40


def _motion(events: list[dict], actor_id: str) -> list[dict]:
    return [row for row in events if row.get("id") == actor_id and row.get("event")
            in ("motion_plan", "motion_reaffirmed", "motion_stopped")]


def _first(events: list[dict], kind: str) -> dict | None:
    return next((row for row in events if row.get("event") == kind), None)


def _plan_signature(row: dict) -> tuple:
    return tuple(row.get(field) for field in (
        "id", "map_id", "from", "endpoint", "raw_dest", "waypoint_count",
        "speed", "movement_id", "server_time_ms", "mounted",
    ))


def _reaffirm_signature(row: dict) -> tuple:
    return tuple(row.get(field) for field in (
        "id", "map_id", "movement_id", "reaffirm_seq", "speed",
        "position", "raw_dest", "server_time_ms",
    ))


def _sample_bound(left: dict, right: dict, speed: int) -> bool:
    elapsed = right["t_ms"] - left["t_ms"]
    if elapsed <= 0 or elapsed > 120:
        return False
    frames = ceil(elapsed / SOURCE_FRAME_MS)
    for role in ("owner", "peer"):
        first, second = left[role], right[role]
        if len(first) != 2 or len(second) != 2:
            return False
        if not all(isinstance(value, (int, float)) and isfinite(value)
                   for value in first + second):
            return False
        if abs(second[0] - first[0]) > 2 * speed * frames + 2:
            return False
        if abs(second[1] - first[1]) > speed * frames + 2:
            return False
    return True


def _moved_more_than_base(left: dict, right: dict, role: str) -> bool:
    frames = ceil((right["t_ms"] - left["t_ms"]) / SOURCE_FRAME_MS)
    return (abs(right[role][0] - left[role][0]) > 2 * BASE_SPEED * frames + 2
            or abs(right[role][1] - left[role][1]) > BASE_SPEED * frames + 2)


def _finite_point(value: object) -> bool:
    return (isinstance(value, list) and len(value) == 2
            and all(isinstance(component, (int, float)) and isfinite(component)
                    for component in value))


def _synchronized_drawn_pose(samples: list[dict], epoch_ms: int) -> bool:
    """Compare both actual draws at one read-only source-clock instant."""
    if len(samples) < 7 or not isinstance(epoch_ms, int):
        return False
    first = samples[0]
    t0 = first.get("t_ms")
    owner_start = first.get("owner_render_time_ms")
    peer_start = first.get("peer_render_time_ms")
    if not all(isinstance(value, int) for value in
               (t0, owner_start, peer_start)):
        return False
    return (
        all(left["t_ms"] < right["t_ms"]
            for left, right in zip(samples, samples[1:]))
        and all(
            isinstance(row.get("t_ms"), int)
            and row.get("both_render_clocks_paused") is True
            and row.get("server_clock_basis") == "read-only scheduler phase"
            and isinstance(row.get("server_phase"), dict)
            and row["server_phase"].get("sim_ms") == row.get("server_clock_ms")
            == epoch_ms + row["t_ms"]
            and isinstance(row.get("owner_render_time_ms"), int)
            and isinstance(row.get("peer_render_time_ms"), int)
            and abs(row["owner_render_time_ms"] - owner_start
                    - (row["t_ms"] - t0)) <= 1
            and abs(row["peer_render_time_ms"] - peer_start
                    - (row["t_ms"] - t0)) <= 1
            and row.get("owner_position_source") == "player.predicted"
            and row.get("peer_position_source") == "render_intent.world_position"
            and _finite_point(row.get("owner")) and _finite_point(row.get("peer"))
            and abs(row["owner"][0] - row["peer"][0])
            <= 2 * (BUFF_SPEED if row["phase"] == "before" else BASE_SPEED) + 2
            and abs(row["owner"][1] - row["peer"][1])
            <= (BUFF_SPEED if row["phase"] == "before" else BASE_SPEED) + 2
            for row in samples
        )
    )


def assess(report: dict) -> dict[str, bool]:
    """Assert source identity, typed ownership and source-frame continuity."""
    actor_id = report["actor_id"]
    owner = _motion(report["events"]["owner"], actor_id)
    peer = _motion(report["events"]["peer"], actor_id)
    owner_plan = _first(owner, "motion_plan")
    peer_plan = _first(peer, "motion_plan")
    # A normal source tick may reaffirm the active speed-8 effect before its
    # timer expires. Select the first actual speed-4 boundary on each stream.
    owner_change = next((row for row in owner if row["event"] == "motion_reaffirmed"
                         and row.get("speed") == BASE_SPEED), None)
    peer_change = next((row for row in peer if row["event"] == "motion_reaffirmed"
                        and row.get("speed") == BASE_SPEED), None)
    movement_id = owner_plan.get("movement_id") if owner_plan else None
    samples = report["samples"]
    before = [row for row in samples if row.get("phase") == "before"]
    after = [row for row in samples if row.get("phase") == "after"]
    cast = report["cast"]
    fixture = report["fixture"]
    checks = {
        "real_source_skill_and_two_ready_accounts": (
            report["source"]["skill_id"] == SKILL_ID
            and report["source"]["speed_bonus"] == 4
            and report["source"]["duration_seconds"] == 10
            and fixture["random_seed"] == report["server"]["debug_random_seed"] == 0
            and fixture["clock"] == {"kind": "controlled", "unix_ms": 1787788800000}
            and fixture["accounts"]["owner"] != fixture["accounts"]["peer"]
            and fixture["characters"]["owner"] != fixture["characters"]["peer"]
            and report["websockets"]["owner"]["opened"] is True
            and report["websockets"]["peer"]["opened"] is True
            and report["start"]["owner"] == fixture["points"]["owner"]
            and report["start"]["peer"] == fixture["points"]["peer"]
            and report["map"] == MAP
            and report["render_ready"] is True
            and cast["quick_skill_id"] == cast["skill_id"] == SKILL_ID
            and cast["kind"] == "skill" and cast["result"] == "accepted"
            and cast["after_seq"] > cast["before_seq"]
            and cast["released"] is True
        ),
        "source_roam_initial_typed_eight_speed_plan": (
            report["city_events"] == []
            and report["source_path"]["request_end"] == RAW_DESTINATION
            and owner_plan is not None and peer_plan is not None
            and owner_plan["event"] == peer_plan["event"] == "motion_plan"
            and owner_plan["id"] == peer_plan["id"] == actor_id
            and owner_plan["from"] == report["start"]["owner"]
            and owner_plan["endpoint"] == report["source_path"]["effective_end"]
            # Even at the buffed source-frame maximum, the route endpoint
            # cannot be reached before the ten-second speed boundary. A path
            # with many tiny waypoints but a nearby endpoint is not proof of
            # an in-progress Run at expiry.
            and (abs(owner_plan["endpoint"][0] - report["start"]["owner"][0])
                 > 2 * BUFF_SPEED * ceil(1200 / SOURCE_FRAME_MS)
                 or abs(owner_plan["endpoint"][1] - report["start"]["owner"][1])
                 > BUFF_SPEED * ceil(1200 / SOURCE_FRAME_MS))
            and owner_plan["raw_dest"] == RAW_DESTINATION
            and owner_plan["waypoint_count"] == len(report["source_path"]["waypoints"])
            and owner_plan["waypoint_count"] >= 8
            and owner_plan["speed"] == BUFF_SPEED
            and isinstance(movement_id, int) and movement_id > 0
            and owner_plan["mounted"] is False
            and _plan_signature(owner_plan) == _plan_signature(peer_plan)
        ),
        "owner_and_peer_receive_same_authoritative_four_speed_boundary": (
            owner_plan is not None and peer_plan is not None
            and owner_change is not None and peer_change is not None
            and len([row for row in owner if row["event"] == "motion_reaffirmed"]) >= 1
            and len([row for row in peer if row["event"] == "motion_reaffirmed"]) >= 1
            and owner_change["speed"] == peer_change["speed"] == BASE_SPEED
            and owner_change["movement_id"] == peer_change["movement_id"] == movement_id
            and owner_change["reaffirm_seq"] > 0
            and _reaffirm_signature(owner_change) == _reaffirm_signature(peer_change)
            and owner_plan["seq"] < owner_change["seq"]
            and peer_plan["seq"] < peer_change["seq"]
            and owner_change["raw_dest"] == RAW_DESTINATION
            and report["run_id_after"] == report["run_id_before"] > 0
        ),
        "one_retained_route_and_no_transport_gap": (
            report["transport_gap"]["owner"] is False
            and report["transport_gap"]["peer"] is False
            and movement_id is not None
            and all(row["movement_id"] == movement_id for row in owner + peer)
            and not any(row["event"] == "motion_stopped" for row in owner + peer)
            and sum(row["event"] == "motion_plan" for row in owner) == 1
            and sum(row["event"] == "motion_plan" for row in peer) == 1
            and all(row["owner_motion_id"] == movement_id for row in samples)
        ),
        "visible_continuous_pose_at_source_frame_rate": (
            len(before) >= 3 and len(after) >= 4
            and samples == before + after
            and all(row.get("owner_position_source") == "player.predicted"
                    and row.get("peer_position_source") == "render_intent.world_position"
                    for row in samples)
            and all(row["peer_sprite"] is True and row["peer_state"] == 2
                    and row["owner_drawn"] is True for row in samples)
            and all(_sample_bound(left, right, BUFF_SPEED)
                    for left, right in zip(samples, samples[1:]))
            and all(_sample_bound(left, right, BASE_SPEED)
                    for left, right in zip(after, after[1:]))
            and all(any(_moved_more_than_base(left, right, role)
                        for left, right in zip(before, before[1:]))
                    for role in ("owner", "peer"))
            and all(any(left[role] != right[role]
                        for left, right in zip(after, after[1:]))
                    for role in ("owner", "peer"))
        ),
        "synchronized_drawn_pose_at_shared_server_time": (
            _synchronized_drawn_pose(samples, fixture["clock"]["unix_ms"])
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks
