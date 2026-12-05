"""AAA contracts for where the movement E2E expects a ground click to end."""

from __future__ import annotations

import importlib.util
from pathlib import Path


def load_module():
    script = Path(__file__).with_name("movement-interrupts-pwright.py")
    spec = importlib.util.spec_from_file_location("movement_interrupts_pwright", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_a_click_without_a_recorded_landing_aims_at_the_clicked_spot() -> None:
    # Arrange
    movement = load_module()
    click = {"driver": "xlqy_cmd walk", "at": [100, 200]}

    # Act
    goal = movement.arrival_goal(click, (100, 200))

    # Assert
    assert tuple(goal) == (100, 200)


def test_a_landing_within_the_drift_limit_is_the_goal() -> None:
    # Arrange
    movement = load_module()
    click = {"driver": "real-pointer", "landed": [100, 104], "camera_shift": 0.0}

    # Act
    goal = movement.arrival_goal(click, (100, 200))

    # Assert
    assert goal == [100, 104]


def test_a_landing_the_moving_camera_explains_is_the_goal() -> None:
    # Arrange: the camera moved 160 px north while the pointer travelled.
    movement = load_module()
    click = {"driver": "real-pointer", "landed": [10144, 10320], "camera_shift": 160.0}

    # Act
    goal = movement.arrival_goal(click, (10144, 10480))

    # Assert
    assert goal == [10144, 10320]


def test_a_landing_far_beyond_the_camera_shift_aims_at_the_clicked_spot() -> None:
    # Arrange: a still camera cannot explain a landing 400 px away.
    movement = load_module()
    click = {"driver": "real-pointer", "landed": [10144, 10080], "camera_shift": 0.0}

    # Act
    goal = movement.arrival_goal(click, (10144, 10480))

    # Assert
    assert tuple(goal) == (10144, 10480)
