import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-medicine-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_medicine_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def evidence():
    before_pools = {resource: 1 for resource, _, _ in SUBJECT.ROWS}
    after_pools = {
        resource: 1 + recovery for resource, _, recovery in SUBJECT.ROWS
    }
    before_items = {item: 1 for _, item, _ in SUBJECT.ROWS}
    after_items = {item: 0 for _, item, _ in SUBJECT.ROWS}
    history = {
        "gap": False,
        "events": [
            {"kind": "item_use", "result": "accepted", "item_name": item}
            for _, item, _ in SUBJECT.ROWS
        ],
    }
    statistics = {
        "named_uses": [
            {"name": item, "amount": 1} for _, item, _ in SUBJECT.ROWS
        ]
    }
    return before_pools, after_pools, before_items, after_items, history, statistics


def test_assess_accepts_exact_source_order_recovery_consumption_and_statistics():
    # Arrange
    values = evidence()

    # Act
    checks = SUBJECT.assess(*values)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize("mutation", ["order", "recovery", "quantity", "statistics"])
def test_assess_rejects_each_false_green_family(mutation):
    # Arrange
    values = list(evidence())
    if mutation == "order":
        values[4]["events"][0], values[4]["events"][1] = (
            values[4]["events"][1],
            values[4]["events"][0],
        )
    elif mutation == "recovery":
        values[1]["life"] -= 1
    elif mutation == "quantity":
        values[3]["小还丹"] = 1
    else:
        values[5]["named_uses"][0]["amount"] = 2

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(*values)


def test_scaled_potions_restore_their_pool_percentage_and_pet_food_stays_flat():
    # Arrange
    maxima = {"life": 5617, "thew": 1600, "mana": 5625}

    # Act
    recoveries = SUBJECT.expected_recoveries(maxima)

    # Assert: 小还丹 5.2 %, 馒头 and 二锅头 4 %, 低级饲料 flat 100.
    assert recoveries == {"life": 292, "thew": 64, "mana": 225, "pet-life": 100}
