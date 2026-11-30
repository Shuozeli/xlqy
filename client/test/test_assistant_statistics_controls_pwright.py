import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-statistics-controls-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_statistics_controls_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def snapshot(sequence: int, populated: bool) -> dict:
    values = SUBJECT.source_counters() if populated else {
        "running_ms": 0,
        "kills": 0,
        "experience": 0,
        "numen": 0,
        "pickup_attempts": 0,
        "gather_attempts": 0,
        "mining_attempts": 0,
        "skinning_attempts": 0,
        "named_items": [],
        "named_kills": [],
        "named_uses": [],
    }
    return {"sequence": sequence, **values}


def evidence() -> dict:
    cleared = snapshot(3, False)
    return {
        "imported": snapshot(1, True),
        "refreshed": snapshot(2, True),
        "cleared": cleared,
        "persisted": dict(cleared),
        "autosave": {"interaction": "typed_input_event"},
        "drivers": ["real-pointer", "real-file-upload"],
        "render_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
            }
        ],
    }


def test_assess_accepts_authoritative_refresh_clear_and_persistence():
    # Arrange / Act
    checks = SUBJECT.assess(evidence())

    # Assert
    assert checks and all(checks.values())


@pytest.mark.parametrize(
    "mutate",
    [
        lambda value: value["imported"].update(kills=0),
        lambda value: value["imported"].update(named_items=[]),
        lambda value: value["refreshed"].update(kills=0),
        lambda value: value["refreshed"].update(sequence=1),
        lambda value: value["cleared"].update(kills=1),
        lambda value: value["cleared"].update(named_uses=[{"name": "残留", "amount": 1}]),
        lambda value: value["cleared"].update(sequence=2),
        lambda value: value["persisted"].update(sequence=4),
        lambda value: value["autosave"].update(interaction="disabled"),
        lambda value: value["drivers"].append("javascript-state-write"),
        lambda value: value["render_gates"][0].update(player=False),
        lambda value: value["render_gates"][0]["actors"].update(failed=1),
    ],
)
def test_assess_rejects_each_false_positive(mutate):
    # Arrange
    value = evidence()
    mutate(value)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(value)
