"""Offline red-first checks for the real-Chrome RunCheck assessor."""

import importlib.util
from pathlib import Path
from urllib.parse import urlencode

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-exchange-checkbox-contract.py")
    spec = importlib.util.spec_from_file_location("assistant_exchange_checkbox_contract", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def load_browser_script():
    path = Path(__file__).with_name("assistant-exchange-checkbox-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_exchange_checkbox_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SCRIPT = load_browser_script()
BACKEND = "http://dev.example.com:8088"
ASSETS = (
    "http://dev.example.com:9399/"
    "xlqy-web-strict-original-20261011e"
)


def review_url(asset_base=ASSETS, backend=BACKEND):
    return ASSETS + "/index.html?" + urlencode({
        "account": "exchange-browser-account",
        "password": "seed-only",
        "char": "兑换助手停止",
        "debug-simulation": "1",
        "asset-base": asset_base,
        "server-http-base": backend,
        "ws-url": "ws://dev.example.com:8088/ws",
    })


def test_distinct_strict_asset_route_and_isolated_backend_are_accepted():
    # Arrange
    url = review_url()

    # Act
    SCRIPT.validate_urls(url, BACKEND, ASSETS)

    # Assert
    assert SCRIPT.url_for_character(url, "兑换助手甲") != url


def test_asset_base_route_mismatch_fails_closed():
    # Arrange
    url = review_url(asset_base=ASSETS + "-stale")

    # Act / Assert
    with pytest.raises(AssertionError, match="asset-base"):
        SCRIPT.validate_urls(url, BACKEND, ASSETS)


def view(phase="idle", checked=False, run_id=0, revision=0, started_at=0,
         stop_reason="none"):
    active_id = "assistant.stop" if checked else "assistant.start"
    status = {
        "synchronized": True,
        "phase": phase,
        "running": phase != "idle",
        "run_id": run_id,
        "runtime_revision": revision,
        "started_at_server_ms": started_at,
        "run_checkbox_checked": checked,
        "stop_reason": stop_reason,
        "last_control_reason": "",
    }
    return {
        "frame_rendered": True,
        "hud": {"name": "兑换助手停止"},
        "map": {"ready": True, "background": {"expected": 1, "loaded": 1, "failed": 0},
                "textures": {"failed": 0}},
        "player": {"sprite_drawn": True},
        "actor_count": 1,
        "actor_sprites": {"loaded": 1, "loading": 0, "failed": 0, "not_loaded": 0},
        "assistant_status_ui": status,
        "assistant_config_ui": {"initialized": True},
        "ui_trace": {"nodes": [
            {"id": active_id, "visible": True,
             "rect": {"x": 1, "y": 2, "width": 3, "height": 4},
             "interaction": "typed_ui_event"},
        ]},
    }


def assess(raw, phase, checked):
    return SUBJECT.assess_render(raw, "兑换助手停止", phase, checked)


def test_source_sequence_preserves_one_run_and_started_at():
    # Arrange
    idle = assess(view(), "idle", False)
    exchanging = assess(view("exchanging", False, 9, 1, 1_000), "exchanging", False)
    normal = assess(view("searching", True, 9, 2, 1_000), "searching", True)
    stopped = assess(view("idle", False, 9, 3, 1_000, "user_requested"), "idle", False)

    # Act / Assert
    SUBJECT.assess_transition(idle, exchanging, "idle_exchange")
    assert SUBJECT.assess_transition(exchanging, normal, "exchange_to_normal")[
        "started_at_compared"
    ] is True
    SUBJECT.assess_transition(normal, stopped, "runcheck_stop")


def test_normal_origin_exchange_keeps_checkbox_checked():
    # Arrange
    normal = assess(view("searching", True, 7, 1, 2_000), "searching", True)
    exchange = assess(view("exchanging", True, 7, 2, 2_000), "exchanging", True)

    # Act / Assert
    SUBJECT.assess_transition(normal, exchange, "normal_exchange")


@pytest.mark.parametrize("damage", [
    lambda raw: raw["player"].update(sprite_drawn=False),
    lambda raw: raw["actor_sprites"].update(failed=1),
    lambda raw: raw["map"]["background"].update(loaded=0),
    lambda raw: raw.update(frame_rendered=False),
])
def test_missing_render_fails_closed(damage):
    # Arrange
    raw = view()
    damage(raw)

    # Act / Assert
    with pytest.raises(AssertionError, match="render|sprite|background"):
        assess(raw, "idle", False)


def test_missing_or_wrong_checkbox_semantics_fail_closed():
    # Arrange
    raw = view("exchanging", False, 9, 1, 1_000)
    raw["ui_trace"]["nodes"] = []

    # Act / Assert
    with pytest.raises(AssertionError, match="assistant.start"):
        assess(raw, "exchanging", False)
    with pytest.raises(AssertionError, match="checkbox"):
        assess(view("exchanging", True, 9, 1, 1_000), "exchanging", False)


def test_visible_direction_is_enough_without_the_internal_widget_id():
    # Arrange: source_checkbox uses this ID internally; only the direction is
    # recorded in the semantic UI trace by the Assistant footer renderer.
    raw = view("idle", False)
    assert all(node["id"] != "assistant.running.control"
               for node in raw["ui_trace"]["nodes"])

    # Act
    observed = assess(raw, "idle", False)

    # Assert
    assert observed["control"] == "assistant.start"


def test_different_run_or_restarted_timer_fails_closed():
    # Arrange
    before = assess(view("exchanging", False, 9, 1, 1_000), "exchanging", False)
    wrong_id = assess(view("searching", True, 10, 2, 1_000), "searching", True)
    wrong_start = assess(view("searching", True, 9, 2, 1_001), "searching", True)

    # Act / Assert
    with pytest.raises(AssertionError, match="run ID"):
        SUBJECT.assess_transition(before, wrong_id, "exchange_to_normal")
    with pytest.raises(AssertionError, match="started_at"):
        SUBJECT.assess_transition(before, wrong_start, "exchange_to_normal")


def test_missing_snapshot_start_is_reported_without_fabricating_proof():
    # Arrange
    before = assess(view("exchanging", False, 9, 1, 1_000), "exchanging", False)
    missing = view("searching", True, 9, 2, 1_000)
    missing["assistant_status_ui"]["started_at_server_ms"] = None
    jump = assess(view("searching", True, 9, 3, 1_000), "searching", True)

    # Act / Assert
    after = assess(missing, "searching", True)
    assert SUBJECT.assess_transition(before, after, "exchange_to_normal")[
        "started_at_compared"
    ] is False
    with pytest.raises(AssertionError, match="revision"):
        SUBJECT.assess_transition(before, jump, "exchange_to_normal")


def test_transport_epoch_gap_and_order_are_checked():
    # Arrange
    good = {"schema_version": 1, "epoch": 4, "after": 10, "latest": 12,
            "gap": False, "events": [{"seq": 11}, {"seq": 12}]}

    # Act / Assert
    assert SUBJECT.assess_transport(good, 10, 4) == 12
    with pytest.raises(AssertionError, match="gap"):
        SUBJECT.assess_transport({**good, "gap": True}, 10, 4)
    with pytest.raises(AssertionError, match="epoch"):
        SUBJECT.assess_transport({**good, "epoch": 5}, 10, 4)
    with pytest.raises(AssertionError, match="order"):
        SUBJECT.assess_transport({**good, "events": [{"seq": 12}]}, 10, 4)


def test_typed_assistant_edge_matches_the_painted_runtime():
    # Arrange
    after = assess(view("searching", True, 9, 2, 1_000), "searching", True)
    events = [{"event": "assistant_state", "source": "state_changed", "seq": 11,
               "run_id": 9, "runtime_revision": 2, "phase": 1,
               "run_checkbox_checked": True, "started_at_server_ms": 1_000}]

    # Act / Assert
    assert SUBJECT.assess_assistant_edge(events, after) == events[0]
    with pytest.raises(AssertionError, match="run ID"):
        SUBJECT.assess_assistant_edge([{**events[0], "run_id": 10}], after)
    with pytest.raises(AssertionError, match="source"):
        SUBJECT.assess_assistant_edge([{**events[0], "source": "snapshot"}], after)
    with pytest.raises(AssertionError, match="state edge"):
        SUBJECT.assess_assistant_edge([], after)
