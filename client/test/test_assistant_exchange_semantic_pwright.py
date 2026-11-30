import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-exchange-semantic-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_exchange_semantic", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def node(identifier, label, *, visible=True):
    return {
        "id": identifier,
        "visible": visible,
        "rect": {"x": 1, "y": 2, "width": 3, "height": 4},
        "interaction": "typed_input_event",
        "paint": [{"kind": "text", "value": label}],
    }


def test_observed_controls_records_exact_painted_label():
    # Arrange
    expected = {"assistant.exchange.start": "开始兑换"}
    nodes = [node("assistant.exchange.start", "开始兑换")]

    # Act
    observed = SUBJECT.observed_controls(nodes, expected)

    # Assert
    assert observed == [
        {
            "id": "assistant.exchange.start",
            "label": "开始兑换",
            "interaction": "typed_input_event",
            "rect": {"x": 1, "y": 2, "width": 3, "height": 4},
        }
    ]


@pytest.mark.parametrize(
    ("nodes", "message"),
    [
        ([], "expected one trace node"),
        ([node("assistant.exchange.start", "错误")], "expected '开始兑换'"),
        ([node("assistant.exchange.start", "开始兑换", visible=False)], "not visibly"),
    ],
)
def test_observed_controls_rejects_missing_wrong_or_invisible_semantics(nodes, message):
    # Arrange
    expected = {"assistant.exchange.start": "开始兑换"}

    # Act / Assert
    with pytest.raises(AssertionError, match=message):
        SUBJECT.observed_controls(nodes, expected)
