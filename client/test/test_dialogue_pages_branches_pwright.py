import importlib.util
from pathlib import Path


def load_subject():
    path = Path(__file__).with_name("dialogue-pages-branches-pwright.py")
    spec = importlib.util.spec_from_file_location("dialogue_pages_branches_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def dialogue(interaction, node, pages=1, options=None):
    return {
        "interaction_id": interaction,
        "node_id": node,
        "page_count": pages,
        "options": options or [],
    }


def passing_checkpoints():
    return {
        "opening": dialogue("opening", "line"),
        "choice": dialogue("opening", "choice", options=["听", "不听"]),
        "first_branch": dialogue("opening", "listen", pages=3),
        "local_pages": [
            dialogue("opening", "listen", pages=3),
            dialogue("opening", "listen", pages=3),
        ],
        "reconnected": None,
        "fresh": dialogue("fresh", "line"),
        "alternate_branch": dialogue("alternate", "decline"),
        "invalid_messages": [],
    }


def pointer_actions():
    return [
        {"driver": "real-pointer", "click_count": count}
        for count in [1, 2, 1, 1, 2, 1, 2]
    ]


def test_full_dialogue_capability_journey_passes_without_invalid_response():
    # Arrange
    checkpoints = passing_checkpoints()

    # Act
    result = SUBJECT.assess(checkpoints, pointer_actions())

    # Assert
    assert result["passed"]


def test_stale_or_duplicate_response_message_fails_the_journey():
    # Arrange
    checkpoints = passing_checkpoints()
    checkpoints["invalid_messages"] = ["对话响应无效，请使用当前显示的选项"]

    # Act
    result = SUBJECT.assess(checkpoints, pointer_actions())

    # Assert
    assert not result["passed"]
    assert not result["checks"]["no_invalid_response_chat"]


def test_local_pagination_cannot_change_authoritative_capability():
    # Arrange
    checkpoints = passing_checkpoints()
    checkpoints["local_pages"][1]["node_id"] = "advanced-too-early"

    # Act
    result = SUBJECT.assess(checkpoints, pointer_actions())

    # Assert
    assert not result["passed"]
    assert not result["checks"]["local_pages_preserve_capability"]
