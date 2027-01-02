from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

SCRIPT = Path(__file__).with_name("trade-pwright.py")
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("trade_pwright", SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
SPEC.loader.exec_module(MODULE)


def inventory(name: str, quantity: int) -> dict:
    return {"inventory_state": {"bag": [{"name": name, "quantity": quantity}]}}


def test_assess_accepts_atomic_positive_trade_journey() -> None:
    # Arrange
    checkpoints = {
        "render_gates": [
            {"player_sprite": True, "actor_failures": 0},
            {"player_sprite": True, "actor_failures": 0},
        ],
        "rejected": {"beta_prompt": None, "alpha_trade": None},
        "offered": {
            "alpha_mine": {"gold": 400, "items": [None] * 5 + ["止血散"]},
            "alpha_theirs": {"gold": 125},
            "beta_mine": {"gold": 125, "items": [None] * 9 + ["馒头"]},
            "beta_theirs": {"gold": 400},
        },
        "lock_invalidated": {
            "alpha_mine_locked": False,
            "beta_theirs_locked": False,
            "beta_gold": 126,
        },
        "cancelled": {
            "alpha": inventory("止血散", 2),
            "beta": inventory("馒头", 3),
            "alpha_gold": 10000,
            "beta_gold": 10000,
        },
        "completed": {
            "alpha": inventory("馒头", 3),
            "beta": inventory("止血散", 2),
            "alpha_gold": 9725,
            "beta_gold": 10275,
        },
    }
    actions = [
        {
            "driver": "pwright-cdp",
            "target": str(index),
            **({"typed": "1"} if index < 5 else {}),
        }
        for index in range(30)
    ]
    hovers = [
        {"role": role, "side": side, "lines": ["item"]}
        for role in ("alpha", "beta")
        for side in ("self", "partner")
    ]

    # Act
    result = MODULE.assess(checkpoints, actions, hovers)

    # Assert
    assert result["passed"] is True
    assert all(result["checks"].values())


def test_assess_fails_when_atomic_gold_conservation_is_wrong() -> None:
    # Arrange
    checkpoints = {
        "render_gates": [
            {"player_sprite": True, "actor_failures": 0},
            {"player_sprite": True, "actor_failures": 0},
        ],
        "rejected": {"beta_prompt": None, "alpha_trade": None},
        "offered": {
            "alpha_mine": {"gold": 400, "items": [None] * 5 + ["止血散"]},
            "alpha_theirs": {"gold": 125},
            "beta_mine": {"gold": 125, "items": [None] * 9 + ["馒头"]},
            "beta_theirs": {"gold": 400},
        },
        "lock_invalidated": {
            "alpha_mine_locked": False,
            "beta_theirs_locked": False,
            "beta_gold": 126,
        },
        "cancelled": {
            "alpha": inventory("止血散", 2),
            "beta": inventory("馒头", 3),
            "alpha_gold": 10000,
            "beta_gold": 10000,
        },
        "completed": {
            "alpha": inventory("馒头", 3),
            "beta": inventory("止血散", 2),
            "alpha_gold": 9724,
            "beta_gold": 10275,
        },
    }
    actions = [
        {
            "driver": "pwright-cdp",
            "target": str(index),
            **({"typed": "1"} if index < 5 else {}),
        }
        for index in range(30)
    ]
    hovers = [
        {"role": role, "side": side, "lines": ["item"]}
        for role in ("alpha", "beta")
        for side in ("self", "partner")
    ]

    # Act
    result = MODULE.assess(checkpoints, actions, hovers)

    # Assert
    assert result["passed"] is False
    assert result["checks"]["double_confirm_completes_atomic_exchange"] is False


def test_assess_negative_accepts_atomic_rejections_and_disconnect_cleanup() -> None:
    # Arrange
    full_bag = {
        "inventory_state": {
            "bag": [{"name": "馒头", "quantity": 1} for _ in range(1000)]
        }
    }
    checkpoints = {
        "render_gates": [
            {"player_sprite": True, "actor_failures": 0},
            {"player_sprite": True, "actor_failures": 0},
        ],
        "insufficient_gold": {
            "alpha_reason": "",
            "beta_reason": "",
            "alpha_gold": 10,
            "beta_partner_gold": 10,
        },
        "capacity_rejected": {
            "alpha_reason": "completed",
            "beta_reason": "completed",
            "alpha": {"inventory_state": {"bag": []}},
            "beta": full_bag,
            "alpha_gold": 0,
            "beta_gold": 110,
        },
        "disconnected": {
            "beta_reason": "partner-disconnected",
            "beta_partner": "",
            "beta": full_bag,
            "beta_gold": 110,
        },
    }
    actions = [
        {
            "driver": "pwright-cdp",
            "kind": "tab-close" if index == 24 else "semantic-pointer",
            **({"typed": "11"} if index == 0 else {}),
        }
        for index in range(25)
    ]

    # Act
    result = MODULE.assess_negative(checkpoints, actions)

    # Assert
    assert result["passed"] is True
    assert all(result["checks"].values())


def test_assess_negative_fails_when_full_receiver_gets_partial_item() -> None:
    # Arrange
    full_bag = {
        "inventory_state": {
            "bag": [
                {"name": "馒头", "quantity": 1} for _ in range(999)
            ]
            + [{"name": "金鳞刀", "quantity": 1}]
        }
    }
    checkpoints = {
        "render_gates": [
            {"player_sprite": True, "actor_failures": 0},
            {"player_sprite": True, "actor_failures": 0},
        ],
        "insufficient_gold": {
            "alpha_reason": "",
            "beta_reason": "",
            "alpha_gold": 10,
            "beta_partner_gold": 10,
        },
        "capacity_rejected": {
            "alpha_reason": "completed",
            "beta_reason": "completed",
            "alpha": {"inventory_state": {"bag": []}},
            "beta": full_bag,
            "alpha_gold": 0,
            "beta_gold": 110,
        },
        "disconnected": {
            "beta_reason": "partner-disconnected",
            "beta_partner": "",
            "beta": {"inventory_state": {"bag": full_bag["inventory_state"]["bag"]}},
            "beta_gold": 110,
        },
    }
    actions = [
        {
            "driver": "pwright-cdp",
            "kind": "tab-close" if index == 24 else "semantic-pointer",
            **({"typed": "11"} if index == 0 else {}),
        }
        for index in range(25)
    ]

    # Act
    result = MODULE.assess_negative(checkpoints, actions)

    # Assert
    assert result["passed"] is False
    assert result["checks"]["full_receiver_completes_into_trade_list"] is False
