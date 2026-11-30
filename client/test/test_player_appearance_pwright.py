"""AAA false-green contracts for the ActionMenu browser evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("player-appearance-pwright.py")
SPEC = importlib.util.spec_from_file_location("player_appearance_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    def actor(name: str, *, local: bool) -> dict:
        value = {
            "action": name,
            "frame_url": "xlqy://generated/player/taoist-female/"
            + SUBJECT.action_segment(name)
            + "/3/0/1/0.png",
        }
        if local:
            value["sprite_drawn"] = True
        else:
            value.update(
                {
                    "appearance_action": SUBJECT.ACTIONS.index(name) + 20,
                    "has_sprite": True,
                    "rendered_as": "sprite",
                }
            )
        return value

    return {
        "actions": [
            {
                "name": name,
                "local": actor(name, local=True),
                "peer": actor(name, local=False),
            }
            for name in SUBJECT.ACTIONS
        ],
        "late_join_action": "吹萧",
        "late_join": actor("吹萧", local=False),
        "sprite_gates": [
            {
                "player_sprite_drawn": True,
                "map_ready": True,
                "map_failed": 0,
                "actors": {"failed": 0},
                "unavailable": [],
            }
        ],
        "screenshots": [
            {"file": f"{index}.png", "sha256": f"sha-{index}"} for index in range(9)
        ],
    }


def test_assessment_accepts_complete_local_peer_and_late_join_proof() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "check"),
    [
        ("missing-action", "all_source_actions_exercised"),
        ("local-dot", "all_local_actions_rendered"),
        ("peer-standing", "all_peer_actions_rendered"),
        ("peer-wrong-id", "all_peer_actions_rendered"),
        ("late-join-standing", "persistent_pose_reaches_late_joiner"),
        ("failed-asset", "render_gates_healthy"),
        ("duplicate-shot", "screenshots_are_distinct"),
    ],
)
def test_assessment_rejects_false_green_evidence(mutation: str, check: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-action":
        proof["actions"].pop()
    elif mutation == "local-dot":
        proof["actions"][0]["local"]["sprite_drawn"] = False
    elif mutation == "peer-standing":
        proof["actions"][0]["peer"]["action"] = "站立"
    elif mutation == "peer-wrong-id":
        proof["actions"][0]["peer"]["appearance_action"] = 28
    elif mutation == "late-join-standing":
        proof["late_join"]["action"] = "站立"
    elif mutation == "failed-asset":
        proof["sprite_gates"][0]["actors"]["failed"] = 1
    elif mutation == "duplicate-shot":
        proof["screenshots"][1]["sha256"] = proof["screenshots"][0]["sha256"]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][check] is False


def test_url_uses_dynamic_backend_and_valid_source_character_name() -> None:
    # Arrange / Act
    url = SUBJECT.build_url(
        "http://macbook.tailnet:9394/game",
        "http://macbook.tailnet:15023",
        "ws://macbook.tailnet:15023/ws",
        "appearance-account",
        "exprA123456",
    )

    # Assert
    assert "account=appearance-account" in url
    assert "char=exprA123456" in url
    assert "asset-base=http%3A%2F%2Fmacbook.tailnet%3A15023" in url
    assert "ws-url=ws%3A%2F%2Fmacbook.tailnet%3A15023%2Fws" in url


def test_a_frame_of_another_action_is_not_the_requested_action() -> None:
    # Arrange
    stand = "xlqy://generated/player/taoist-female/0/3/0/1/0.png"
    salute = "generated/player/taoist-female/1e68ab1e68bb3/0/0/1/0.png"

    # Act
    results = (SUBJECT.frame_shows(stand, "抱拳"), SUBJECT.frame_shows(salute, "抱拳"))

    # Assert
    assert results == (False, True)
