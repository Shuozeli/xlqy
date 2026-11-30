import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-manual-override-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_manual_override_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def test_manual_override_browser_url_requires_debug_history_before_opening():
    # Arrange
    url = 'http://dev-host.example-tailnet.ts.net:9399/xlqy-game/'
    # Act / Assert
    with pytest.raises(ValueError, match='debug-simulation=1'):
        SUBJECT.require_debug_simulation_url(url)
    SUBJECT.require_debug_simulation_url(url + '?debug-simulation=1')


def evidence() -> dict:
    status = {
        "assistant": {
            "running": True,
            "phase": "searching",
            "run_id": 7,
            "runtime_revision": 3,
            "stop_reason": "none",
            "statistics": {"running_ms": 0},
        },
        "player": {"sprite_drawn": True},
        "actors": {"failed": 0},
    }
    return {
        "pointer_action": {"driver": "real-pointer", "target": "map-ground"},
        "before_click": {**status, "assistant": dict(status["assistant"])},
        "after_click": {**status, "assistant": dict(status["assistant"])},
        "after_callback": {
            **status,
            "assistant": {
                **status["assistant"],
                "statistics": {"running_ms": 1000},
            },
        },
        "transport": {"gap": False},
        "assistant_window_closed": True,
    }


def test_assess_accepts_source_assistant_running_after_ground_click():
    # Arrange / Act
    checks = SUBJECT.assess(evidence())

    # Assert
    assert checks and all(checks.values())


@pytest.mark.parametrize(
    "mutate",
    [
        lambda value: value["pointer_action"].update(driver="semantic-ui"),
        lambda value: value["pointer_action"].update(target="hud"),
        lambda value: value["after_click"]["assistant"].update(running=False),
        lambda value: value["after_click"]["assistant"].update(run_id=8),
        lambda value: value["after_click"]["assistant"].update(
            stop_reason="manual_override"
        ),
        lambda value: value["after_callback"]["assistant"].update(running=False),
        lambda value: value["after_callback"]["assistant"].update(run_id=8),
        lambda value: value["after_callback"]["assistant"]["statistics"].update(
            running_ms=0
        ),
        lambda value: value["after_click"]["player"].update(
            sprite_drawn=False
        ),
        lambda value: value["after_click"]["actors"].update(failed=1),
        lambda value: value["transport"].update(gap=True),
        lambda value: value.update(assistant_window_closed=False),
    ],
)
def test_assess_rejects_each_false_positive(mutate):
    # Arrange
    value = evidence()
    mutate(value)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(value)
