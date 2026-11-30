import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-config-conflict-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_config_conflict_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def evidence() -> dict:
    return {
        "initial_save": {"driver": "real-pointer"},
        "conflict": {
            "conflict": True,
            "server_revision": 1,
            "saved_mine": False,
            "draft_mine": True,
            "reload_visible": True,
            "save_visible": False,
        },
        "reload_action": {"driver": "real-pointer"},
        "recovered": {
            "conflict": False,
            "dirty": False,
            "base_revision": 1,
            "saved_mine": False,
            "draft_mine": False,
        },
        "second_save": {"driver": "real-pointer"},
        "persisted": {
            "server_revision": 2,
            "saved_pickup": False,
            "saved_mine": False,
            "after_browser_reload": True,
        },
        "render_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
            }
        ],
    }


def test_assess_accepts_complete_stale_reject_reload_and_resave():
    # Arrange / Act
    checks = SUBJECT.assess(evidence())

    # Assert
    assert checks and all(checks.values())


@pytest.mark.parametrize(
    "mutate",
    [
        lambda value: value["initial_save"].update(driver="semantic-ui"),
        lambda value: value["conflict"].update(conflict=False),
        lambda value: value["conflict"].update(server_revision=2),
        lambda value: value["conflict"].update(saved_mine=True),
        lambda value: value["conflict"].update(draft_mine=False),
        lambda value: value["conflict"].update(reload_visible=False),
        lambda value: value["conflict"].update(save_visible=True),
        lambda value: value["reload_action"].update(driver="console"),
        lambda value: value["recovered"].update(conflict=True),
        lambda value: value["recovered"].update(dirty=True),
        lambda value: value["recovered"].update(base_revision=0),
        lambda value: value["recovered"].update(draft_mine=True),
        lambda value: value["second_save"].update(driver="console"),
        lambda value: value["persisted"].update(server_revision=1),
        lambda value: value["persisted"].update(saved_pickup=True),
        lambda value: value["persisted"].update(after_browser_reload=False),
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
