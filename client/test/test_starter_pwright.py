import importlib.util
from pathlib import Path


def load_subject():
    path = Path(__file__).with_name("starter-pwright.py")
    spec = importlib.util.spec_from_file_location("starter_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def test_assess_movement_accepts_visible_source_run_and_position_change():
    # Arrange
    observation = {
        "moving_frames": 4,
        "invisible_frames": 0,
        "urls": ["xlqy://generated/player/taoist-female/1e8b791e6ada5/0/0/1/0.png"],
        "actor_failures": 0,
        "before": [10, 20],
        "after": [30, 20],
    }

    # Act
    errors = SUBJECT.assess_movement(observation)

    # Assert
    assert errors == []


def test_assess_movement_rejects_invisible_stationary_non_source_result():
    # Arrange
    observation = {
        "moving_frames": 0,
        "invisible_frames": 1,
        "urls": ["/player/taoist-female?a=站立&d=0"],
        "actor_failures": 1,
        "before": [10, 20],
        "after": [10, 20],
    }

    # Act
    errors = SUBJECT.assess_movement(observation)

    # Assert
    assert errors == [
        "real-pointer-click-produced-no-moving-frame",
        "player-sprite-disappeared-while-walking",
        "walking-did-not-use-source-run-action",
        "actor-sprite-failure-during-walk",
        "authoritative-position-did-not-change",
    ]
