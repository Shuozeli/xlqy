"""Fail-closed offline assessor for the source Assistant RunCheck browser proof.

The render report and transport history are test-only views of typed runtime
state. They are never sent to or consumed by the game server.
"""

from __future__ import annotations


def _integer(value: object, label: str) -> int:
    assert type(value) is int and value >= 0, f"{label}: expected unsigned integer"
    return value


def _visible_node(nodes: list[dict], identifier: str) -> dict:
    matches = [node for node in nodes if node.get("id") == identifier]
    assert len(matches) == 1, f"{identifier}: expected one trace node"
    node = matches[0]
    rect = node.get("rect")
    assert node.get("visible") is True and isinstance(rect, dict), \
        f"{identifier}: not visibly targetable"
    assert all(type(rect.get(key)) in (int, float) and rect[key] > 0
               for key in ("width", "height")), f"{identifier}: invalid hit rectangle"
    assert node.get("interaction") == "typed_ui_event", \
        f"{identifier}: disabled or untyped interaction"
    return node


def assess_render(
    view: dict, character: str, expected_phase: str, expected_checked: bool
) -> dict:
    """Require real art, a synchronized typed status, and the source checkbox."""
    assert view.get("frame_rendered") is True, "game render frame missing"
    assert view.get("hud", {}).get("name") == character, "wrong character render"
    map_view = view.get("map") or {}
    background = map_view.get("background") or {}
    textures = map_view.get("textures") or {}
    assert map_view.get("ready") is True, "map render not ready"
    expected = _integer(background.get("expected"), "background expected")
    assert expected > 0 and background.get("loaded") == expected \
        and background.get("failed") == 0, "map background render incomplete"
    assert textures.get("failed") == 0, "map texture render failed"
    assert (view.get("player") or {}).get("sprite_drawn") is True, \
        "player sprite not rendered"
    actor_count = _integer(view.get("actor_count"), "actor count")
    sprites = view.get("actor_sprites") or {}
    assert sprites.get("loaded") == actor_count and all(
        sprites.get(key) == 0 for key in ("failed", "loading", "not_loaded")
    ), "actor sprite render incomplete"
    assert (view.get("assistant_config_ui") or {}).get("initialized") is True, \
        "assistant config not initialized"

    status = view.get("assistant_status_ui") or {}
    assert status.get("synchronized") is True, "assistant runtime not synchronized"
    assert status.get("phase") == expected_phase, "wrong assistant phase"
    assert status.get("running") is (expected_phase != "idle"), \
        "assistant running flag disagrees with phase"
    run_id = _integer(status.get("run_id"), "run ID")
    revision = _integer(status.get("runtime_revision"), "runtime revision")
    assert "started_at_server_ms" in status, "snapshot start observation field missing"
    started_at_raw = status["started_at_server_ms"]
    started_at = (None if started_at_raw is None else
                  _integer(started_at_raw, "started_at_server_ms"))
    if expected_phase != "idle":
        assert run_id > 0, "active assistant has no run identity"
    if "run_checkbox_checked" in status:
        assert status["run_checkbox_checked"] is expected_checked, \
            "typed checkbox disagrees with source control"
    assert status.get("last_control_reason") in (None, ""), \
        "assistant control was rejected"

    nodes = (view.get("ui_trace") or {}).get("nodes")
    assert isinstance(nodes, list), "missing source UI trace"
    # assistant.running.control is an egui widget ID, not a semantic trace
    # node. The footer records its visible click target as one direction below.
    active_id = "assistant.stop" if expected_checked else "assistant.start"
    inactive_id = "assistant.start" if expected_checked else "assistant.stop"
    _visible_node(nodes, active_id)
    assert not any(node.get("id") == inactive_id and node.get("visible") is True
                   for node in nodes), "source checkbox exposes both directions"
    return {
        "phase": expected_phase,
        "running": expected_phase != "idle",
        "checked": expected_checked,
        "control": active_id,
        "run_id": run_id,
        "runtime_revision": revision,
        "started_at_server_ms": started_at,
        "stop_reason": status.get("stop_reason"),
    }


def assess_transition(before: dict, after: dict, edge: str) -> dict:
    """Require one server revision per exact source UI edge."""
    expected = {
        "idle_exchange": (("idle", False), ("exchanging", False), False),
        "normal_start": (("idle", False), ("searching", True), False),
        "exchange_to_normal": (("exchanging", False), ("searching", True), True),
        "normal_exchange": (("searching", True), ("exchanging", True), True),
        "runcheck_stop": (("searching", True), ("idle", False), True),
        "exchange_runcheck_stop": (("exchanging", True), ("idle", False), True),
    }
    assert edge in expected, f"unknown source edge {edge}"
    old, new, same_run = expected[edge]
    assert (before["phase"], before["checked"]) == old, f"{edge}: wrong origin"
    assert (after["phase"], after["checked"]) == new, f"{edge}: wrong destination"
    assert after["runtime_revision"] == before["runtime_revision"] + 1, \
        f"{edge}: runtime revision skipped or did not advance"
    if same_run:
        assert after["run_id"] == before["run_id"], f"{edge}: run ID changed"
        compared = (after["started_at_server_ms"] is not None
                    and before["started_at_server_ms"] is not None)
        if compared:
            assert after["started_at_server_ms"] == before["started_at_server_ms"], \
                f"{edge}: started_at_server_ms changed"
    else:
        assert after["run_id"] > before["run_id"], f"{edge}: new run ID missing"
        compared = False
    if edge.endswith("runcheck_stop"):
        assert after["stop_reason"] == "user_requested", \
            f"{edge}: checkbox stop reason was not user_requested"
    else:
        assert after["stop_reason"] == "none", f"{edge}: unexpected stop reason"
    return {"edge": edge, "run_id": after["run_id"],
            "revision": after["runtime_revision"],
            "started_at_compared": compared}


def assess_transport(batch: dict, cursor: int, epoch: int) -> int:
    """Reject dropped or reordered events from the bounded browser history."""
    assert batch.get("schema_version") == 1, "transport schema changed"
    assert batch.get("epoch") == epoch, "transport epoch changed"
    assert batch.get("after") == cursor, "transport cursor changed"
    assert batch.get("gap") is False, "transport history gap"
    latest = _integer(batch.get("latest"), "transport latest")
    assert latest >= cursor, "transport history moved backward"
    events = batch.get("events")
    assert isinstance(events, list), "transport events missing"
    assert [row.get("seq") for row in events] == list(range(cursor + 1, latest + 1)), \
        "transport event order changed"
    return latest


def assess_assistant_edge(events: list[dict], after: dict) -> dict:
    """Match exactly one typed server state edge to its rendered checkbox."""
    states = [row for row in events if row.get("event") == "assistant_state"]
    assert len(states) == 1, "expected exactly one assistant state edge"
    state = states[0]
    assert state.get("source") == "state_changed", "assistant edge has wrong source"
    assert state.get("run_id") == after["run_id"], "assistant transport run ID changed"
    assert state.get("runtime_revision") == after["runtime_revision"], \
        "assistant transport revision disagrees with render"
    phase_code = {"idle": 0, "searching": 1, "exchanging": 12}[after["phase"]]
    assert state.get("phase") == phase_code, "assistant transport phase disagrees with render"
    assert state.get("run_checkbox_checked") is after["checked"], \
        "assistant transport checkbox disagrees with render"
    if (state.get("started_at_server_ms") is not None
            and after["started_at_server_ms"] is not None):
        assert state["started_at_server_ms"] == after["started_at_server_ms"], \
            "assistant transport started_at disagrees with render"
    return state
