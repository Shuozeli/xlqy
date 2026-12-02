"""Offline AAA guards for the two-player source-skill visibility browser proof."""

from __future__ import annotations

import importlib.util
import json
import sqlite3
from contextlib import closing
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-source-skill-pickup-visibility-pwright.py")
SPEC = importlib.util.spec_from_file_location("source_skill_pickup_visibility", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)
DROP_ID = "debug-pickup/ArtActor/unreachable/ArtPeer/123/0"


def state(point, *, item=False, bag=0):
    return {
        "confirmed": list(point), "bag": bag,
        "items": ([{"id": DROP_ID, "name": SUBJECT.ITEM, "item_icon": SUBJECT.ICON}]
                  if item else []),
    }


def case():
    return {
        "pre_cast": state(SUBJECT.WALK_MIDPOINT),
        "after_cast": state(SUBJECT.SKILL_DESTINATION),
        "peer_after_cast": state(SUBJECT.PEER_ORIGIN, item=True),
        "final_actor": state(SUBJECT.SKILL_DESTINATION),
        "final_peer": state(SUBJECT.PEER_ORIGIN, bag=2),
        "events": [{"event": "resync", "reason": "npc_visibility"}],
        "actions": [{"kind": "skill", "result": "accepted", "skill_id": SUBJECT.SKILL}],
        "peer_actions": [{"kind": "pickup", "result": "accepted", "target_id": DROP_ID,
                          "item_name": SUBJECT.ITEM, "quantity": 2}],
        "drop_id": DROP_ID,
    }


def test_source_geometry_has_source_cells_and_visibility_crossing() -> None:
    # Arrange
    expected = {"actor_origin": SUBJECT.ACTOR_ORIGIN, "peer_origin": SUBJECT.PEER_ORIGIN,
                "skill_destination": SUBJECT.SKILL_DESTINATION}

    # Act
    geometry = SUBJECT.validate_geometry()

    # Assert
    assert all(tuple(geometry[key]) == value for key, value in expected.items())
    assert geometry["collision_values"] == [0, 0, 0, 0]
    assert len(geometry["obstacle_sha256"]) == 64
    assert geometry["source_path_unit_proof"] == (
        "source_hangzhou_unreachable_pickup_allows_a_real_nearby_refresh_excursion"
    )


def test_full_two_player_skill_refresh_and_peer_pickup_is_required() -> None:
    # Arrange
    evidence = case()

    # Act
    result = SUBJECT.assess(**evidence)

    # Assert
    assert result == {
        "passed": True, "local_suppression_survived_skill_refresh": True,
        "peer_held_drop_until_pickup": True, "peer_bag_delta": 2,
        "actor_bag_delta": 0,
    }


@pytest.mark.parametrize("mutation", [
    lambda evidence: evidence["after_cast"]["items"].append(
        {"id": DROP_ID, "name": SUBJECT.ITEM, "item_icon": SUBJECT.ICON}),
    lambda evidence: evidence.update(events=[]),
    lambda evidence: evidence.update(actions=[]),
    lambda evidence: evidence.update(peer_actions=[]),
    lambda evidence: evidence["peer_actions"].append(
        {"kind": "pickup", "result": "accepted", "target_id": "another", "quantity": 2}),
    lambda evidence: evidence["peer_actions"][0].update(target_id="another"),
    lambda evidence: evidence["peer_actions"][0].update(quantity=4),
    lambda evidence: evidence["peer_after_cast"].update(items=[]),
    lambda evidence: evidence["final_peer"].update(bag=0),
    lambda evidence: evidence["final_peer"].update(bag=4),
    lambda evidence: evidence["final_actor"].update(bag=2),
    lambda evidence: evidence["after_cast"].update(confirmed=[12_000, 10_736]),
])
def test_assessment_rejects_incomplete_or_false_positive_evidence(mutation) -> None:
    # Arrange
    evidence = case()
    mutation(evidence)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(**evidence)


def test_isolated_url_guard_refuses_public_backend_before_process_access() -> None:
    # Arrange
    page = ("http://dev.example.com:9391/"
            "xlqy-assistant-exchange-20261010a/?debug-simulation=1&server-port=14823"
            "&asset-base=http%3A%2F%2Fdev.example.com%3A14823")

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.validate_isolated_backend(
            page, "http://dev.example.com:14823", 25401
        )


def test_staging_rejects_non_test_accounts_without_storage_access(monkeypatch, tmp_path) -> None:
    # Arrange
    monkeypatch.setattr(SUBJECT, "stored_record", lambda *args: pytest.fail("storage read"))
    monkeypatch.setattr(SUBJECT, "write_record", lambda *args: pytest.fail("storage write"))

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.stage_fresh_character(
            tmp_path / "save.sqlite3", "real-account", "ArtReal", SUBJECT.ACTOR_ORIGIN
        )


def test_staging_preserves_versioned_player_and_only_changes_position(tmp_path) -> None:
    # Arrange: a save with one closed, test-created character at revision 1.
    account = "sv12345678"
    name = "Art2345678"
    original = {
        "format": "xlqy3-player", "version": 9, "saved_at_unix_ms": 1,
        "player": {"name": name, "map": SUBJECT.MAP, "x": 18_184, "y": 5_944,
                   "gold": 10_000_000},
    }
    storage = tmp_path / "save.sqlite3"
    with closing(sqlite3.connect(storage)) as connection, connection:
        connection.execute(
            "CREATE TABLE characters (account TEXT NOT NULL, name TEXT NOT NULL, "
            "data TEXT NOT NULL, revision INTEGER NOT NULL, deleted INTEGER NOT NULL DEFAULT 0, "
            "PRIMARY KEY (account, name))"
        )
        connection.execute(
            "INSERT INTO characters (account, name, data, revision) VALUES (?, ?, ?, 1)",
            (account, name, json.dumps(original, ensure_ascii=False)),
        )

    # Act
    receipt = SUBJECT.stage_fresh_character(storage, account, name, SUBJECT.ACTOR_ORIGIN)

    # Assert
    revision, data = SUBJECT.stored_record(storage, account, name)
    changed = json.loads(data)
    assert receipt["to"] == SUBJECT.ACTOR_ORIGIN
    assert receipt["revision"] == revision == 2
    assert changed["format"] == original["format"] and changed["version"] == 9
    assert changed["player"]["gold"] == original["player"]["gold"]
    assert (changed["player"]["x"], changed["player"]["y"]) == SUBJECT.ACTOR_ORIGIN
    assert original["player"]["x"] == 18_184
