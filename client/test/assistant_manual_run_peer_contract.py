"""Offline gates for a real ground Run during an existing Assistant route.

Transport history is S2C only. Owner/peer typed-render position changes show
movement, not an authoritative position checkpoint or captured C2sMove packet.
The sender is excluded from its own legacy PlayerRun map broadcast.
"""

from __future__ import annotations

from math import dist


STAGES = (
    "before_manual_run",
    "after_run",
    "after_motion_sample",
    "after_callback",
    "after_route_end_stand",
)
ROLES = ("owner", "peer")
TERMINAL_SINGLE_STEP_AFTER_FRAMES = 1050


def terminal_probe_step(
    frames_advanced: int, max_frames: int,
    predicted: list[float], effective_end: list[int],
) -> int:
    """Do not skip a short Stop->next-Plan standing-pose window.

    The pinned r3 fixture stopped at loop frame 1,095 and received its next
    natural Assistant Plan five source frames later. Switch to 40 ms samples
    45 frames before that observed region. If an earlier stop is obscured by a
    later plan inside a coarse batch, the standing-pose gate stays inconclusive.
    """
    remaining = max_frames - frames_advanced
    assert remaining > 0
    if (frames_advanced >= TERMINAL_SINGLE_STEP_AFTER_FRAMES
            or dist(predicted, effective_end) < 100):
        return 1
    return min(20, TERMINAL_SINGLE_STEP_AFTER_FRAMES - frames_advanced,
               remaining)


def event_at(events: list[dict], seq: int | None) -> dict:
    return next((event for event in events if event.get("seq") == seq), {})


def assess(report: dict) -> dict[str, bool]:
    """Require an ordered, two-account Run/motion/reaffirm/stop lifecycle."""
    observations = report.get("observations", {})
    stages = [observations.get(stage, {}) for stage in STAGES]
    statuses = [stage.get("assistant", {}) for stage in stages]
    run_id = statuses[0].get("run_id")
    revision = statuses[0].get("runtime_revision")
    actor = report.get("actor_id")
    sample = report.get("sampled_destination")
    pointer = report.get("pointer_action", {})
    requested = pointer.get("observed_navigation_request")
    events = report.get("events", {})
    streams = {role: events.get(role, []) for role in ROLES}
    plans = {role: [row for row in rows if row.get("event") == "motion_plan"
                    and row.get("id") == actor] for role, rows in streams.items()}
    plan = plans["owner"][0] if plans["owner"] else {}
    movement = plan.get("movement_id")
    run_seq = report.get("manual_run_seq")
    run = event_at(streams["peer"], run_seq)
    callback = report.get("callback", {})
    reaffirm_seqs = callback.get("event_seq", {})
    reaffirms = {role: event_at(streams[role], reaffirm_seqs.get(role)) for role in ROLES}
    route_end = report.get("route_end", {})
    stop_seqs = route_end.get("event_seq", {})
    stops = {role: event_at(streams[role], stop_seqs.get(role)) for role in ROLES}
    motion_sample = report.get("motion_sample", {})
    source_plan = report.get("source_path", {})

    checks = {
        "two_ready_real_accounts_and_sampled_assistant_plan": (
            type(actor) is str and actor.startswith("entity/player/")
            and report.get("accounts", {}).get("owner")
            != report.get("accounts", {}).get("peer")
            and all(report.get("websockets", {}).get(role, {}).get("opened") is True
                    for role in ROLES)
            and report.get("render_ready") is True
            and report.get("sampled_before_manual_run") is True
            and isinstance(sample, list) and len(sample) == 2
            and all(type(axis) is int and axis > 0 for axis in sample)
            and len(plans["owner"]) >= 1 and len(plans["peer"]) >= 1
            and type(movement) is int and movement > 0
            and all(rows[0].get("movement_id") == movement
                    and rows[0].get("raw_dest") == sample
                    for rows in plans.values())
            and source_plan.get("request_end") == sample
            and plan.get("from") == report.get("start")
        ),
        "real_ground_click_publishes_raw_run_without_immediate_replan": (
            pointer.get("driver") == "real-pointer"
            and pointer.get("target") == "map-ground"
            and isinstance(requested, list) and len(requested) == 2
            and requested != sample
            and all(type(axis) is int and axis >= 0 for axis in requested)
            and run.get("event") == "pose"
            and run.get("pose") == "run"
            and run.get("id") == actor
            and run.get("raw_dest") == requested
            and type(run_seq) is int
            and run_seq > (plans["peer"][0]["seq"] if plans["peer"] else -1)
            and all(not any(row.get("event") in {"motion_plan", "motion_stopped"}
                            and row.get("id") == actor
                            and (plans[role][0]["seq"] if plans[role] else -1)
                            < row.get("seq", 0)
                            <= (run_seq if role == "peer" else
                                report.get("owner_cursor_after_run", -1))
                            for row in streams[role]) for role in ROLES)
            and stages[0].get("owner", {}).get("server_motion", {}).get("movement_id")
            == stages[1].get("owner", {}).get("server_motion", {}).get("movement_id")
            == movement
        ),
        "typed_render_motion_sample_keeps_route_and_assistant": (
            motion_sample.get("basis") == "owner-and-peer-typed-render-positions"
            and motion_sample.get("peer_from") == stages[1].get("peer", {}).get("render_position")
            and motion_sample.get("peer_to") == stages[2].get("peer", {}).get("render_position")
            and isinstance(motion_sample.get("peer_from"), list)
            and motion_sample.get("peer_from") != motion_sample.get("peer_to")
            and stages[1].get("owner", {}).get("predicted")
            != stages[2].get("owner", {}).get("predicted")
            and motion_sample.get("raw_c2s_move_coverage")
            == "not-observable-from-browser-history"
            and type(motion_sample.get("natural_frames")) is int
            and 0 < motion_sample["natural_frames"] < 25
            and stages[1].get("phase", {}).get("mainloop_counter") == 2
            and stages[2].get("phase", {}).get("mainloop_counter") == 2
            and type(stages[1].get("phase", {}).get("sim_ms")) is int
            and stages[2]["phase"]["sim_ms"]
            == stages[1]["phase"]["sim_ms"] + 40 * motion_sample["natural_frames"]
            and type(stages[2].get("owner", {}).get("server_motion", {}).get(
                "movement_id")) is int
            and type(movement) is int
            and stages[2]["owner"]["server_motion"]["movement_id"] >= movement
            and all(not any(row.get("event") == "motion_stopped"
                            and row.get("id") == actor
                            and row.get("reason") != "replanned"
                            and row.get("seq", 0) <= reaffirm_seqs.get(role, -1)
                            for row in streams[role]) for role in ROLES)
        ),
        "natural_callback_reaffirms_known_sample_for_both_accounts": (
            callback.get("origin") == "natural-main-loop"
            and type(callback.get("mainloop_counter_before")) is int
            and type(callback.get("mainloop_counter_after")) is int
            and callback["mainloop_counter_after"]
            == callback["mainloop_counter_before"] + 1
            and callback.get("trace", {}).get("before", {}).get(
                "mainloop_counter") == callback["mainloop_counter_before"]
            and callback.get("trace", {}).get("after", {}).get(
                "mainloop_counter") == callback["mainloop_counter_after"]
            and stages[3].get("phase", {}).get("mainloop_counter")
            == callback["mainloop_counter_after"]
            and all(reaffirms[role].get("event") == "motion_reaffirmed"
                    and reaffirms[role].get("id") == actor
                    and type(reaffirms[role].get("movement_id")) is int
                    and type(movement) is int
                    and reaffirms[role]["movement_id"] >= movement
                    and reaffirms[role].get("raw_dest") == sample
                    and type(reaffirm_seqs.get(role)) is int
                    and reaffirm_seqs[role]
                    > (run_seq if role == "peer" else
                       report.get("owner_cursor_after_run", -1))
                    for role in ROLES)
            and reaffirms["owner"].get("movement_id")
            == reaffirms["peer"].get("movement_id")
            == stages[3].get("owner", {}).get("server_motion", {}).get("movement_id")
        ),
        "owner_typed_route_end_has_stand_pose_and_honest_peer_coverage": (
            route_end.get("kind") == "typed-motion-stopped-stand-pose"
            and type(route_end.get("natural_frames")) is int
            and route_end["natural_frames"] > 0
            and stops["owner"].get("event") == "motion_stopped"
            and stops["owner"].get("id") == actor
            and type(stops["owner"].get("movement_id")) is int
            and type(movement) is int
            and stops["owner"]["movement_id"] >= movement
            and stops["owner"].get("reason") in {"arrived", "blocked"}
            and route_end.get("raw_c2s_stand_coverage")
            == "not-observable-from-browser-history"
            and type(stop_seqs.get("owner")) is int
            and stop_seqs["owner"] > reaffirm_seqs.get("owner", -1)
            and stages[4].get("owner", {}).get("server_motion") is None
            and stages[4].get("owner", {}).get("moving") is False
            and (
                (route_end.get("peer_coverage") == "observed-stand"
                 and stops["peer"].get("event") == "motion_stopped"
                 and stops["peer"].get("id") == actor
                 and stops["peer"].get("movement_id")
                 == stops["owner"].get("movement_id")
                 and type(stop_seqs.get("peer")) is int
                 and stop_seqs["peer"] > reaffirm_seqs.get("peer", -1)
                 and stages[4].get("peer", {}).get("state") == 1
                 and stages[4].get("peer", {}).get("sprite_drawn") is True)
                or
                (route_end.get("peer_coverage") == "out-of-visibility"
                 and stages[4].get("peer", {}).get("visible") is False
                 and stages[4].get("peer", {}).get("sprite_drawn") is False
                 and (not stops["peer"] or
                      (stops["peer"].get("event") == "motion_stopped"
                       and stops["peer"].get("id") == actor
                       and stops["peer"].get("movement_id")
                       == stops["owner"].get("movement_id")
                       and stops["peer"].get("reason") in {"arrived", "blocked"}
                       and type(stop_seqs.get("peer")) is int
                       and stop_seqs["peer"] > reaffirm_seqs.get("peer", -1))))
            )
        ),
        "same_run_id_and_no_manual_override_or_transport_gap": (
            type(run_id) is int and run_id > 0
            and type(revision) is int and revision > 0
            and all(status.get("running") is True
                    and status.get("run_id") == run_id
                    and status.get("runtime_revision") == revision
                    and status.get("phase") != "idle"
                    and status.get("stop_reason") != "manual_override"
                    for status in statuses)
            and all(report.get("transport_gap", {}).get(role) is False
                    and not any(row.get("reason") == "manual_override"
                                for row in streams[role])
                    and [row.get("seq") for row in streams[role]]
                    == sorted({row.get("seq") for row in streams[role]})
                    for role in ROLES)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks
