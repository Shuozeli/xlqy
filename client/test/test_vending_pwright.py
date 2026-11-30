"""AAA contracts for the Pwright vending assessor."""

from __future__ import annotations

import importlib.util
from pathlib import Path


def load_module():
    path = Path(__file__).with_name("vending-pwright.py")
    spec = importlib.util.spec_from_file_location("vending_pwright", path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def passing_evidence():
    inventory_buyer = {
        "bag": [{"name": "馒头", "quantity": 2}],
        "cursor": None,
    }
    return {
        "listed": {
            "vending": {
                "sale": [
                    {"index": 0, "name": "馒头"},
                    {"index": 5, "name": "金鳞刀"},
                ],
                "advertisement": "HAOHUO",
            }
        },
        "buyer_view": {
            "seller": {
                "advertisement": "HAOHUO",
                "listings": [
                    {"slot": 0, "unit_price": 5000},
                    {"slot": 5, "unit_price": 120000},
                ],
            }
        },
        "started": {
            "player_action": "打坐",
            "local_sign": {"advertisement": "HAOHUO"},
            "buyer_signs": [
                {
                    "name": "摊主甲",
                    "background_visible": True,
                    "text_visible": True,
                    "logical_rect": {"width": 119, "height": 19},
                }
            ],
        },
        "purchase_modal": {
            "nodes": [
                {
                    "id": "modal",
                    "image_asset_state": "Loaded",
                    "image_path": "/panel-input_f000.png",
                    "paint_rect": {
                        "x": 30000,
                        "y": 25000,
                        "width": 20100,
                        "height": 10900,
                    },
                },
                {
                    "id": "modal.input",
                    "paint_rect": {
                        "x": 34300,
                        "y": 28400,
                        "width": 10800,
                        "height": 1300,
                    },
                },
                {"id": "modal.confirm", "image_asset_state": "Loaded"},
                {"id": "modal.cancel", "image_asset_state": "Loaded"},
            ]
        },
        "purchased": {
            "buyer": {
                **inventory_buyer,
                "gold": 40000,
                "seller_listings": [{"slot": 0, "quantity": 1}],
            },
            "seller": {
                "gold": 20000,
                "sale": [{"name": "馒头", "quantity": 1}],
            },
        },
        "backpack": {
            **inventory_buyer,
            "inventory_open": True,
            "bag_semantic": True,
        },
        "stopped": {"seller_local_sign": None, "buyer_signs": []},
    }


def actions():
    rows = [
        {"driver": "pwright-cdp", "button": "right"},
        {"driver": "pwright-cdp", "typed": "5000"},
        {"driver": "pwright-cdp", "typed": "120000"},
        {"driver": "pwright-cdp", "typed": "HAOHUO"},
        {"driver": "pwright-cdp", "typed": "2"},
    ]
    rows.extend({"driver": "pwright-cdp"} for _ in range(10))
    return rows


def test_assessor_accepts_complete_atomic_purchase_evidence():
    # Arrange
    module = load_module()
    evidence = passing_evidence()

    # Act
    result = module.assess(evidence, actions())

    # Assert
    assert result["passed"] is True
    assert all(result["checks"].values())


def test_assessor_rejects_purchase_that_never_reaches_backpack():
    # Arrange
    module = load_module()
    evidence = passing_evidence()
    evidence["purchased"]["buyer"]["bag"] = []

    # Act
    result = module.assess(evidence, actions())

    # Assert
    assert result["passed"] is False
    assert result["checks"]["partial_stack_purchase_is_atomic"] is False


def test_assessor_rejects_wrong_purchase_input_geometry():
    # Arrange
    module = load_module()
    evidence = passing_evidence()
    evidence["purchase_modal"]["nodes"][1]["paint_rect"]["width"] = 10700

    # Act
    result = module.assess(evidence, actions())

    # Assert
    assert result["passed"] is False
    assert result["checks"]["source_purchase_modal_geometry"] is False
