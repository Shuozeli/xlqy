import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DECLARATION = ROOT / "assets/data/assistant-form.json"

ORIGINAL_FOOTER_CONTROLS = {
    "Button4": {
        "Left": 270,
        "Top": 336,
        "Width": 75,
        "Height": 25,
        "Caption": "应用设置",
        "TabOrder": 1,
    },
    "Button3": {
        "Left": 350,
        "Top": 336,
        "Width": 75,
        "Height": 25,
        "Caption": "关闭助手",
        "TabOrder": 2,
    },
    "RunCheck": {
        "Left": 8,
        "Top": 340,
        "Width": 225,
        "Height": 17,
        "Caption": "启动仙侣助手，游戏快捷键：CTRL＋K",
        "TabOrder": 3,
    },
}


def test_form_level_controls_match_original_client_coordinates():
    # Arrange
    declaration = json.loads(DECLARATION.read_text())
    controls = {control["name"]: control for control in declaration["form_controls"]}

    # Act
    actual = {
        name: {field: controls[name][field] for field in expected}
        for name, expected in ORIGINAL_FOOTER_CONTROLS.items()
    }

    # Assert
    assert actual == ORIGINAL_FOOTER_CONTROLS


def test_form_level_controls_fit_inside_original_client_area():
    # Arrange
    declaration = json.loads(DECLARATION.read_text())
    client_width = declaration["client_width"]
    client_height = declaration["client_height"]

    # Act
    out_of_bounds = [
        control["name"]
        for control in declaration["form_controls"]
        if control["Left"] < 0
        or control["Top"] < 0
        or control["Left"] + control["Width"] > client_width
        or control["Top"] + control["Height"] > client_height
    ]

    # Assert
    assert out_of_bounds == []


def test_form_control_count_matches_declared_controls():
    # Arrange
    declaration = json.loads(DECLARATION.read_text())

    # Act
    actual_count = len(declaration["form_controls"])

    # Assert
    assert actual_count == declaration["form_control_count"]


def test_event_controls_and_count_are_declared_once():
    # Arrange
    declaration = json.loads(DECLARATION.read_text())
    declared_controls = {
        "AutoForm",
        *(control["name"] for control in declaration["form_controls"]),
        *(
            control["name"]
            for tab in declaration["tabs"]
            for control in tab["controls"]
        ),
    }

    # Act
    events = declaration["events"]
    identities = [
        (event["control"], event["property"], event["handler"])
        for event in events
    ]

    # Assert
    assert len(events) == declaration["event_count"]
    assert len(identities) == len(set(identities))
    assert {event["control"] for event in events} <= declared_controls
