import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-filter-groups-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_filter_groups_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def evidence() -> dict:
    saved = SUBJECT.expected()
    return {
        "saved": saved,
        "persisted": {kind: dict(value) for kind, value in saved.items()},
        "transitions": [
            {
                "kind": kind,
                "filter_stayed_disabled_while_typing": True,
                "other_groups_unchanged": True,
            }
            for kind, _, _ in SUBJECT.GROUPS
        ],
        "drivers": ["real-pointer", "real-keyboard"],
        "visible_controls": [
            f"assistant.filters.{activity}.{suffix}"
            for _, activity, _ in SUBJECT.GROUPS
            for suffix in ("enabled", "lines")
        ],
        "render_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
            }
        ],
    }


def test_assess_accepts_four_exact_independent_persisted_groups():
    # Arrange / Act
    checks = SUBJECT.assess(evidence())

    # Assert
    assert checks and all(checks.values())


@pytest.mark.parametrize(
    "mutate",
    [
        lambda value: value["saved"]["pickup"].update(activity_enabled=True),
        lambda value: value["transitions"].pop(),
        lambda value: value["transitions"][0].update(other_groups_unchanged=False),
        lambda value: value["transitions"][0].update(
            filter_stayed_disabled_while_typing=False
        ),
        lambda value: value["saved"]["combat"].update(lines=["错误"]),
        lambda value: value["saved"]["gather"].update(filter_enabled=False),
        lambda value: value["persisted"]["mine"].update(lines=[]),
        lambda value: value["drivers"].append("semantic-ui"),
        lambda value: value["visible_controls"].pop(),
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
