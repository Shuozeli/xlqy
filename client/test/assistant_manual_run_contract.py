"""Offline source contract for a manual Run inside an already-running Assistant.

The original RunCheck does not turn off when a ground click queues NPC_RUN.
This contract deliberately starts after RandomMove has sampled a destination:
the original m_RandomX/Y value before its first sample is not source-defined.
"""

from __future__ import annotations


def assess(report: dict) -> dict[str, bool]:
    """Require one Run -> checkpoint -> natural callback -> Stand lifecycle."""
    observations = report.get("observations", {})
    before = observations.get("before_manual_run", {})
    after_run = observations.get("after_run", {})
    after_move = observations.get("after_move_checkpoint", {})
    after_callback = observations.get("after_callback", {})
    after_stand = observations.get("after_route_end_stand", {})
    states = (before, after_run, after_move, after_callback, after_stand)
    assistants = tuple(state.get("assistant", {}) for state in states)
    first = assistants[0]
    run_id = first.get("run_id")
    revision = first.get("runtime_revision")
    sample = report.get("sampled_destination")
    callback = report.get("callback", {})
    transport = report.get("transport", {})
    events = transport.get("events", [])
    callback_event = next(
        (event for event in events if event.get("seq") == callback.get("event_seq")),
        {},
    )
    pointer = report.get("pointer_action", {})
    actor_id = report.get("actor_id")
    manual_run_event_seq = report.get("manual_run_event_seq")
    checks = {
        "sampled_before_manual_run": (
            isinstance(sample, list)
            and len(sample) == 2
            and all(type(axis) is int and axis >= 100 for axis in sample)
            and report.get("sampled_before_manual_run") is True
        ),
        "real_ground_click": pointer.get("driver") == "real-pointer"
        and pointer.get("target") == "map-ground",
        "run_move_callback_and_stand_preserve_assistant": (
            type(run_id) is int
            and run_id > 0
            and type(revision) is int
            and revision > 0
            and all(
                state.get("running") is True
                and state.get("run_id") == run_id
                and state.get("runtime_revision") == revision
                and state.get("phase") != "idle"
                and state.get("stop_reason") != "manual_override"
                for state in assistants
            )
        ),
        "natural_callback_reaffirms_previously_sampled_destination": (
            callback.get("origin") == "natural-main-loop"
            and type(callback.get("mainloop_counter_before")) is int
            and type(callback.get("mainloop_counter_after")) is int
            and callback["mainloop_counter_after"]
            == callback["mainloop_counter_before"] + 1
            and type(manual_run_event_seq) is int
            and type(callback_event.get("seq")) is int
            and callback_event["seq"] > manual_run_event_seq
            and type(actor_id) is str
            and actor_id.startswith("entity/player/")
            and callback_event.get("id") == actor_id
            and callback_event.get("event") in {"motion_reaffirmed", "player_run"}
            and callback_event.get("raw_dest") == sample
        ),
        "transport_has_no_manual_override_or_gap": (
            transport.get("gap") is False
            and all(event.get("reason") != "manual_override" for event in events)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks
