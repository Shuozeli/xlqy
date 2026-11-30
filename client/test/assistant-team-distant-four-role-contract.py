"""Pure, fail-closed gates for the four-account distant-team Chrome proof."""

from __future__ import annotations

CITY = "杭州城"
OTHER_MAP = "试炼幻境"
SOURCE_VIEW = (1_024, 768)
SOURCE_REFRESH = (512, 384)


def _motion(events: list[dict], actor_id: str) -> list[dict]:
    return [event for event in events if event.get("id") == actor_id
            and event.get("event") in ("motion_plan", "motion_stopped")]


def _signature(event: dict) -> tuple:
    kind = event.get("event")
    if kind == "motion_plan":
        fields = ("event", "id", "map_id", "from", "endpoint",
                  "waypoint_count", "speed", "movement_id", "server_time_ms", "mounted")
    elif kind == "motion_stopped":
        fields = ("event", "id", "map_id", "position", "movement_id",
                  "server_time_ms", "reason")
    else:
        return ()
    return tuple(event.get(field) for field in fields)


def _source_destination(event: dict) -> bool:
    """Assistant's original DoRun point may differ from the reachable endpoint."""
    point = event.get("raw_dest")
    return (isinstance(point, list) and len(point) == 2
            and all(type(axis) is int and 0 <= axis <= 65_535 for axis in point))


def _matching_raw_dest(events: list[dict]) -> bool:
    return (bool(events) and all(_source_destination(event) for event in events)
            and all(event["raw_dest"] == events[0]["raw_dest"] for event in events))


def _entity(view: dict, actor_id: str) -> dict | None:
    return next((row for row in view.get("players", []) if row.get("id") == actor_id), None)


def _rendered_player(view: dict, actor_id: str) -> bool:
    player = _entity(view, actor_id)
    return (player is not None and player.get("kind") == "player"
            and player.get("has_sprite") is True
            and player.get("rendered_as") == "sprite"
            and bool(player.get("frame_url")) and bool(player.get("texture_url")))


def assess(report: dict) -> dict[str, bool]:
    """No event count, topology, or map may be inferred from a single browser."""
    fixture = report["fixture"]["players"]
    roles = ("owner", "far", "near", "other")
    owner_name = fixture["owner"]["name"]
    far_name = fixture["far"]["name"]
    owner_id = "entity/player/" + owner_name
    far_id = "entity/player/" + far_name
    baseline = report["baseline"]
    joined = report["joined"]
    events = report["events"]
    source_path = report["source_path"]
    routed = {role: _motion(events[role], owner_id) for role in roles}
    first_three = {role: stream[:3] for role, stream in routed.items()}
    expected_order = ["motion_plan", "motion_stopped", "motion_plan"]
    same_three = (
        all(len(first_three[role]) == 3
            and [row["event"] for row in first_three[role]] == expected_order
            for role in ("owner", "far", "near"))
        and all(_signature(a) == _signature(b) == _signature(c)
                for a, b, c in zip(first_three["owner"], first_three["far"],
                                   first_three["near"], strict=True))
    )
    post_leave = report["post_leave_events"]
    owner_after_leave = post_leave["owner"]
    near_after_leave = post_leave["near"]
    owner_after_leave_plans = [row for row in owner_after_leave
                               if row.get("event") == "motion_plan"]
    near_after_leave_plans = [row for row in near_after_leave
                              if row.get("event") == "motion_plan"]
    same_post_leave = (
        1 <= len(owner_after_leave) <= 2
        and len(owner_after_leave) == len(near_after_leave)
        and all(_signature(a) == _signature(b)
                for a, b in zip(owner_after_leave, near_after_leave, strict=True))
        and owner_after_leave[0]["event"] == "motion_stopped"
        and (len(owner_after_leave) == 1 or (
            owner_after_leave[1]["event"] == "motion_plan"
            and owner_after_leave[1]["movement_id"]
            > owner_after_leave[0]["movement_id"]
            and owner_after_leave[1]["from"] == owner_after_leave[0]["position"]
        ))
    )
    # Source-destination provenance is one gate, so an older trace lacking the
    # newly exported field does not turn unrelated stop/leave gates red too.
    raw_dest_provenance = (
        same_three
        and all(_matching_raw_dest([first_three[role][index]
                                    for role in ("owner", "far", "near")])
                for index in (0, 2))
        and first_three["owner"][0].get("raw_dest") == source_path["request_end"]
        and first_three["owner"][2].get("raw_dest")
        == report["after_leave_geometry"]["path"]["request_end"]
        and first_three["owner"][2]["endpoint"]
        == report["after_leave_geometry"]["path"]["effective_end"]
        and first_three["owner"][2]["waypoint_count"]
        == len(report["after_leave_geometry"]["path"]["waypoints"])
        and (not owner_after_leave_plans and not near_after_leave_plans or (
            len(owner_after_leave_plans) == len(near_after_leave_plans) == 1
            and _matching_raw_dest(owner_after_leave_plans + near_after_leave_plans)
        ))
    )
    checks = {
        "four_distinct_authenticated_rendered_accounts": (
            len({fixture[role]["account"] for role in roles}) == 4
            and len({fixture[role]["name"] for role in roles}) == 4
            and all(report["websockets"][role]["opened"] is True for role in roles)
            and all(baseline[role]["player_name"] == fixture[role]["name"]
                    and baseline[role]["point"] == fixture[role]["point"]
                    and baseline[role]["map"] == fixture[role]["map"]
                    and baseline[role]["player_drawn"] is True
                    and baseline[role]["assets_loaded"] is True for role in roles)
            and baseline["owner"]["map"] == baseline["far"]["map"]
            == baseline["near"]["map"] == CITY
            and baseline["other"]["map"] == OTHER_MAP
        ),
        "far_same_map_teammate_introduced_before_assistant_start": (
            abs(fixture["far"]["point"][0] - fixture["owner"]["point"][0])
            >= SOURCE_VIEW[0]
            and abs(fixture["far"]["point"][1] - fixture["owner"]["point"][1])
            >= SOURCE_VIEW[1]
            and _entity(baseline["owner"], far_id) is None
            and _entity(baseline["far"], owner_id) is None
            and _rendered_player(joined["owner"], far_id)
            and _rendered_player(joined["far"], owner_id)
            and joined["owner"]["team"] == joined["far"]["team"]
            == [owner_name, far_name]
            and not _motion(report["pre_start_events"]["owner"], owner_id)
            and not _motion(report["pre_start_events"]["far"], owner_id)
        ),
        "initial_plan_exactly_matches_far_private_and_near_public": (
            same_three
            and raw_dest_provenance
            and first_three["owner"][0]["map_id"] == CITY
            and first_three["owner"][0]["movement_id"] > 0
            and first_three["owner"][0]["from"] == fixture["owner"]["point"]
            and first_three["owner"][0]["endpoint"] == source_path["effective_end"]
            and first_three["owner"][0]["waypoint_count"]
            == len(source_path["waypoints"]) > 3
            and first_three["owner"][0]["speed"] == 4
            and report["phase_views"]["initial_far"]["owner_motion_state"] == 2
            and report["phase_views"]["initial_far"]["owner_has_sprite"] is True
        ),
        "blocked_stop_and_new_plan_keep_identical_order_and_ids": (
            same_three
            and first_three["owner"][1]["reason"] == "blocked"
            and first_three["owner"][1]["movement_id"]
            == first_three["owner"][0]["movement_id"]
            and first_three["owner"][2]["movement_id"]
            > first_three["owner"][0]["movement_id"]
            and first_three["owner"][2]["from"]
            == first_three["owner"][1]["position"]
            and all(first_three[role][0]["seq"] < first_three[role][1]["seq"]
                    < first_three[role][2]["seq"] for role in ("owner", "far", "near"))
            and report["assistant_run_id"] == report["assistant_run_id_after"] > 0
        ),
        "no_private_leak_to_unrelated_or_other_map_control": (
            _entity(baseline["near"], owner_id) is not None
            and _entity(baseline["near"], far_id) is None
            and _entity(joined["near"], far_id) is None
            and _entity(baseline["other"], owner_id) is None
            and _entity(joined["other"], owner_id) is None
            and not routed["other"]
            and len(routed["near"]) == 3  # one public copy, never a private duplicate
            and joined["near"]["team"] == []
            and joined["other"]["team"] == []
        ),
        "leaving_roster_retains_actor_but_ends_far_private_stop_relay": (
            report["after_leave"]["far_team"] == []
            and report["after_leave"]["owner_team"] == [owner_name]
            and report["after_leave"]["far_still_has_owner"] is True
            and same_post_leave
            and post_leave["far"] == []
            and post_leave["other"] == []
            and report["after_leave"]["owner_stop"]["event"] == "motion_stopped"
            and report["after_leave"]["near_stop"]["event"] == "motion_stopped"
            and _signature(report["after_leave"]["owner_stop"])
            == _signature(report["after_leave"]["near_stop"])
            and report["after_leave"]["far_private_motion"] == []
        ),
        "source_half_window_refresh_prunes_former_distant_member": (
            report["after_refresh"]["member_point"][0]
            - fixture["far"]["point"][0] > SOURCE_REFRESH[0]
            # Ordinary pathfinding can snap the initially exact Y to a
            # tile center; this fixture's shift is at most half a 32px cell.
            and abs(report["after_refresh"]["member_point"][1]
                    - fixture["far"]["point"][1]) <= 16
            and report["after_refresh"]["far_owner_actor"] is None
            and report["after_refresh"]["far_team"] == []
            and any(event["event"] == "resync"
                    and event.get("reason") == "npc_visibility"
                    for event in report["after_refresh"]["transport"])
        ),
        "typed_histories_complete_without_gap": (
            all(report["transport_gap"][role] is False for role in roles)
            and all(report["pre_start_transport_gap"][role] is False
                    for role in roles)
            and all(len(routed[role]) == 3 for role in ("owner", "far", "near"))
            and report["after_leave"]["far_transport_gap"] is False
            and report["after_refresh"]["transport_gap"] is False
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks
