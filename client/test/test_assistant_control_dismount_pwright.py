import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-control-dismount-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_control_dismount_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def observation(*, mounted=False, ui_mounted=False, action="站立", mount_sprite=False):
    return {
        "mounted": mounted,
        "ui_mounted": ui_mounted,
        "player": {"action": action, "mount_sprite_drawn": mount_sprite},
    }


def test_dismounted_accepts_all_four_agreeing_source_projections():
    # Arrange
    value = observation()

    # Act / Assert
    SUBJECT.assert_dismounted(value, "test", require_stand=True)


@pytest.mark.parametrize(
    ("value", "message"),
    [
        (observation(mounted=True), "remained mounted"),
        (observation(ui_mounted=True), "remained mounted"),
        (observation(action="跑步"), "did not stand"),
        (observation(mount_sprite=True), "retained the mount sprite"),
    ],
)
def test_dismounted_rejects_each_disagreeing_projection(value, message):
    # Arrange / Act / Assert
    with pytest.raises(AssertionError, match=message):
        SUBJECT.assert_dismounted(value, "test", require_stand=True)


def test_dismounted_allows_source_random_move_after_start():
    # Arrange
    value = observation(action="跑步")

    # Act / Assert
    SUBJECT.assert_dismounted(value, "start", require_stand=False)


def test_transport_requires_first_player_pose_to_be_stand():
    # Arrange
    history = {
        "events": [
            {"event": "pose", "id": "entity/player/甲", "pose": "stand"},
            {"event": "pose", "id": "entity/player/甲", "pose": "run"},
        ]
    }

    # Act / Assert
    SUBJECT.assert_stand_was_published(history, "entity/player/甲", "start")


@pytest.mark.parametrize(
    "events",
    [
        [],
        [{"event": "pose", "id": "entity/player/乙", "pose": "stand"}],
        [{"event": "pose", "id": "entity/player/甲", "pose": "run"}],
    ],
)
def test_transport_rejects_missing_or_late_player_stand(events):
    # Arrange
    history = {"events": events}

    # Act / Assert
    with pytest.raises(AssertionError, match="did not publish stand first"):
        SUBJECT.assert_stand_was_published(history, "entity/player/甲", "start")


def test_stop_order_accepts_motion_stop_then_stand_without_later_plan():
    # Arrange
    history = {
        "events": [
            {
                "event": "motion_stopped",
                "id": "entity/player/甲",
                "seq": 10,
            },
            {"event": "pose", "id": "entity/player/甲", "pose": "stand", "seq": 11},
        ]
    }

    # Act / Assert
    SUBJECT.assert_stop_order(history, "entity/player/甲")


@pytest.mark.parametrize(
    "events",
    [
        [{"event": "pose", "id": "entity/player/甲", "pose": "stand", "seq": 11}],
        [
            {"event": "pose", "id": "entity/player/甲", "pose": "stand", "seq": 10},
            {"event": "motion_stopped", "id": "entity/player/甲", "seq": 11},
        ],
        [
            {"event": "motion_stopped", "id": "entity/player/甲", "seq": 10},
            {"event": "pose", "id": "entity/player/甲", "pose": "stand", "seq": 11},
            {"event": "motion_plan", "id": "entity/player/甲", "seq": 12},
        ],
    ],
)
def test_stop_order_rejects_missing_reversed_or_restarted_motion(events):
    # Arrange
    history = {"events": events}

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assert_stop_order(history, "entity/player/甲")


def test_added_chat_texts_keeps_only_new_occurrences():
    # Arrange
    before = [{"channel": 5, "text": "甲"}, {"channel": 5, "text": "甲"}]
    after = [
        {"channel": 5, "text": "甲"},
        {"channel": 5, "text": "乙"},
        {"channel": 5, "text": "甲"},
    ]

    # Act
    added = SUBJECT.added_chat_texts(before, after)

    # Assert
    assert added == ["乙"]


def test_stop_mount_result_accepts_a_complete_dismount():
    # Arrange
    value = observation()
    value["chat"] = []

    # Act
    result = SUBJECT.assert_stop_mount_result(value, [])

    # Assert
    assert result == {"outcome": "dismounted", "reason": None}


@pytest.mark.parametrize("reason", ["上下坐骑过于频繁", "不能在这里下坐骑"])
def test_stop_mount_result_accepts_exact_source_transient_refusal(reason):
    # Arrange
    value = observation(
        mounted=True, ui_mounted=True, action="骑站", mount_sprite=True
    )
    value["chat"] = [{"channel": 5, "text": reason}]

    # Act
    result = SUBJECT.assert_stop_mount_result(value, [])

    # Assert
    assert result == {"outcome": "ordinary-dismount-refused", "reason": reason}


@pytest.mark.parametrize(
    "value,messages",
    [
        (
            observation(
                mounted=True, ui_mounted=False, action="骑站", mount_sprite=True
            ),
            ["不能在这里下坐骑"],
        ),
        (
            observation(
                mounted=True, ui_mounted=True, action="骑站", mount_sprite=True
            ),
            [],
        ),
        (
            observation(
                mounted=True, ui_mounted=True, action="骑站", mount_sprite=True
            ),
            ["只能在站立状态上下坐骑"],
        ),
    ],
)
def test_stop_mount_result_rejects_projection_or_unexpected_refusal(value, messages):
    # Arrange
    value["chat"] = [{"channel": 5, "text": message} for message in messages]

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assert_stop_mount_result(value, [])
