"""Reject incomplete or discontinuous two-account Run reaffirm evidence."""

from __future__ import annotations

from math import ceil, hypot, isfinite


RAW_DESTINATION = [9734, 18406]
SPEED = 4


def signature(event: dict, fields: tuple[str, ...]) -> tuple:
    return tuple(event.get(field) for field in fields)


def segment_distance(point: list[float], start: list[int], end: list[int]) -> float:
    dx, dy = end[0] - start[0], end[1] - start[1]
    span = dx * dx + dy * dy
    fraction = 0 if not span else max(0, min(1, (
        (point[0] - start[0]) * dx + (point[1] - start[1]) * dy) / span))
    return hypot(point[0] - start[0] - fraction * dx,
                 point[1] - start[1] - fraction * dy)


def assess(report: dict) -> dict[str, bool]:
    actor = report["actor_id"]
    events = {role: [row for row in report["events"][role]
                     if row.get("id") == actor] for role in ("owner", "peer")}
    plans = {role: [row for row in rows if row["event"] == "motion_plan"]
             for role, rows in events.items()}
    repeats = {role: [row for row in rows if row["event"] == "motion_reaffirmed"]
               for role, rows in events.items()}
    plan = plans["owner"][0] if plans["owner"] else {}
    movement = plan.get("movement_id")
    path = report["source_path"]
    samples = report["samples"]
    segments = list(zip([report["start"], *path["waypoints"][:-1]],
                        path["waypoints"], strict=True))
    plan_fields = ("id", "map_id", "movement_id", "from", "endpoint", "raw_dest",
                   "speed", "mounted", "waypoint_count", "server_time_ms")
    repeat_fields = ("id", "map_id", "movement_id", "reaffirm_seq", "position",
                     "raw_dest", "speed", "server_time_ms")
    checks = {
        "two_real_ready_accounts": (
            report["accounts"]["owner"] != report["accounts"]["peer"]
            and all(report["websockets"][role]["opened"] for role in ("owner", "peer"))
            and report["render_ready"] is True and report["city_events"] == []),
        "one_identical_typed_source_route": (
            len(plans["owner"]) == len(plans["peer"]) == 1
            and signature(plan, plan_fields) == signature(plans["peer"][0], plan_fields)
            and isinstance(movement, int) and movement > 0
            and plan["raw_dest"] == path["request_end"] == RAW_DESTINATION
            and plan["endpoint"] == path["effective_end"] != RAW_DESTINATION
            and plan["from"] == report["start"] and plan["speed"] == SPEED
            and plan["waypoint_count"] == len(path["waypoints"]) >= 8
            and plan["mounted"] is False),
        "two_natural_same_id_reaffirmations_on_both_accounts": (
            len(repeats["owner"]) >= 2 and len(repeats["peer"]) >= 2
            and [row["reaffirm_seq"] for row in repeats["owner"][:2]] == [1, 2]
            and [signature(row, repeat_fields) for row in repeats["owner"]]
            == [signature(row, repeat_fields) for row in repeats["peer"]]
            and all(row["movement_id"] == movement and row["raw_dest"] == RAW_DESTINATION
                    and row["speed"] == SPEED for rows in repeats.values() for row in rows)
            and report["run_id_before"] == report["run_id_after"] > 0),
        "retained_route_without_transport_gap_or_stop": (
            all(value is False for value in report["transport_gap"].values())
            and all(all(row["seq"] > report["transport_start"][role] for row in rows)
                    and [row["seq"] for row in rows] == sorted({row["seq"] for row in rows})
                    for role, rows in events.items())
            and not any(row["event"] == "motion_stopped"
                        for rows in events.values() for row in rows)
            and all(row["owner_motion_id"] == movement for row in samples)),
        "visible_run_pose_and_source_frame_continuity": (
            len(samples) >= 20
            and all(row["owner_drawn"] and row["peer_sprite"] and row["peer_state"] == 2
                    for row in samples)
            and all(0 < right["t_ms"] - left["t_ms"] <= 120
                    and all(all(isfinite(value) for value in left[role] + right[role])
                            and abs(right[role][0] - left[role][0]) <=
                            2 * SPEED * ceil((right["t_ms"] - left["t_ms"]) / 40) + 2
                            and abs(right[role][1] - left[role][1]) <=
                            SPEED * ceil((right["t_ms"] - left["t_ms"]) / 40) + 2
                            for role in ("owner", "peer"))
                    for left, right in zip(samples, samples[1:]))),
        "both_presentations_follow_source_waypoints": (
            all(min(segment_distance(row[role], start, end) for start, end in segments) <= 10
                for row in samples for role in ("owner", "peer"))
            and all(any(hypot(row[role][0] - path["waypoints"][0][0],
                              row[role][1] - path["waypoints"][0][1]) <= 10
                        for row in samples) for role in ("owner", "peer"))
            and all(hypot(samples[-1][role][0] - report["start"][0],
                          samples[-1][role][1] - report["start"][1]) > 150
                    for role in ("owner", "peer"))),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks
