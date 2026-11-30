import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-chat-cycle-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_chat_cycle_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def evidence() -> dict:
    return {
        "chat_before_clock": [],
        "saved_enabled": SUBJECT.expected_chat(True),
        "assistant_running_samples": [False, False, False, False],
        "cycle_counts": [0, 1, 1, 1, 2],
        "emitted_texts": ["甲", "乙"],
        "disabled_counts": [2, 2],
        "persisted": SUBJECT.expected_chat(False),
        "revisions": [1, 2],
        "drivers": ["real-pointer", "real-keyboard"],
        "render_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
            }
        ],
    }


def test_assess_accepts_exact_idle_chat_cycle_and_disabled_persistence():
    # Arrange / Act
    checks = SUBJECT.assess(evidence())

    # Assert
    assert checks and all(checks.values())


@pytest.mark.parametrize(
    "mutate",
    [
        lambda value: value["chat_before_clock"].append({"text": "误发"}),
        lambda value: value["saved_enabled"].update(channel=0),
        lambda value: value["saved_enabled"].update(lines=["甲", "乙"]),
        lambda value: value["assistant_running_samples"].__setitem__(0, True),
        lambda value: value.update(cycle_counts=[0, 0, 1, 1, 2]),
        lambda value: value.update(cycle_counts=[0, 1, 2, 2, 3]),
        lambda value: value.update(cycle_counts=[0, 1, 1, 2, 3]),
        lambda value: value.update(emitted_texts=["甲", "x", "乙"]),
        lambda value: value.update(disabled_counts=[2, 3]),
        lambda value: value["persisted"].update(enabled=True),
        lambda value: value.update(revisions=[1, 3]),
        lambda value: value["drivers"].append("semantic-ui"),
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
