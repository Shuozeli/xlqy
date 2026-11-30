"""Additional q7 gate: compare two drawn poses at the same server instant."""

from __future__ import annotations

from math import isfinite


# One 40 ms source frame at speed 4 is 8 px on X and 4 px on Y. Allow 2 px
# for integer/floating-point projection, but not a hidden 1-second phase shift.
MAX_X_DIFFERENCE = 10
MAX_Y_DIFFERENCE = 6


def _finite_point(value: object) -> bool:
    return (isinstance(value, list) and len(value) == 2
            and all(isinstance(component, (int, float)) and isfinite(component)
                    for component in value))


def assess(report: dict) -> dict[str, bool]:
    """Require synchronized actual draws, without substituting world authority."""
    plans = [event for event in report["events"]["owner"]
             if event["event"] == "motion_plan" and event["id"] == report["actor_id"]]
    samples = report["samples"]
    plan_server_ms = plans[0]["server_time_ms"] if len(plans) == 1 else None
    first = samples[0] if samples else {}
    owner_start_ms = first.get("owner_render_time_ms")
    peer_start_ms = first.get("peer_render_time_ms")
    synchronized = (
        plan_server_ms is not None and len(samples) >= 20
        and first.get("t_ms") == 0
        and isinstance(owner_start_ms, int) and isinstance(peer_start_ms, int)
        and all(isinstance(row.get("t_ms"), int) for row in samples)
        and all(left["t_ms"] < right["t_ms"]
                for left, right in zip(samples, samples[1:]))
        and all(
            row.get("both_render_clocks_paused") is True
            and row.get("server_clock_basis") == "read-only scheduler phase"
            and isinstance(row.get("server_phase"), dict)
            and isinstance(row.get("owner_render_time_ms"), int)
            and isinstance(row.get("peer_render_time_ms"), int)
            and row.get("server_clock_ms") == plan_server_ms + row["t_ms"]
            and row["server_phase"].get("sim_ms") == row["server_clock_ms"]
            and abs(row["owner_render_time_ms"] - owner_start_ms - row["t_ms"]) <= 1
            and abs(row["peer_render_time_ms"] - peer_start_ms - row["t_ms"]) <= 1
            and row.get("peer_position_basis") == "render_intent.world_position"
            and _finite_point(row.get("owner")) and _finite_point(row.get("peer"))
            and abs(row["owner"][0] - row["peer"][0]) <= MAX_X_DIFFERENCE
            and abs(row["owner"][1] - row["peer"][1]) <= MAX_Y_DIFFERENCE
            for row in samples
        )
    )
    checks = {"synchronized_drawn_pose_at_shared_server_time": synchronized}
    if not synchronized:
        raise AssertionError(checks)
    return checks
