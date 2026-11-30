"""Offline AAA checks for the late-pickup browser evidence contract."""

from __future__ import annotations

import copy
import io
import importlib.util
import sys
from pathlib import Path
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit

import pytest


PATH = Path(__file__).with_name("assistant-pickup-resource-resume-pwright.py")
sys.path.insert(0, str(PATH.parent))
SPEC = importlib.util.spec_from_file_location("assistant_pickup_resource_resume", PATH)
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def valid_report() -> dict:
    herb = {
        "id": MODULE.HERB_ID, "name": MODULE.HERB_NAME,
        "point": [1106, 1000], "hp": 100,
        "rendered_as": "sprite", "has_sprite": True,
    }
    alternative = {
        "id": MODULE.ALTERNATIVE_ID, "name": MODULE.ALTERNATIVE_NAME,
        "point": [826, 952], "hp": 100,
        "rendered_as": "sprite", "has_sprite": True,
    }
    drop = "debug-pickup/ArtPlayer/42/0"
    common = {
        "running": True, "run_id": 7,
        "map_ready": True, "map_background_ready": True,
        "player_sprite": True,
        "actors": {"loaded": 11, "failed": 0, "loading": 0, "not_loaded": 0},
        "actor_count": 11, "herb": herb, "alternative": alternative,
    }
    cached = {**copy.deepcopy(common), "target_id": MODULE.HERB_ID,
              "player_point": [1000, 1000], "ground": [],
              "inventory": {MODULE.ITEM_NAME: 0}}
    pickup = {**copy.deepcopy(common), "target_id": drop,
              "player_point": [1000, 1000],
              "ground": [{"id": drop, "name": MODULE.ITEM_NAME,
                          "point": [1200, 1100], "rendered_as": "sprite"}],
              "inventory": {MODULE.ITEM_NAME: 0}}
    resumed = {**copy.deepcopy(common), "target_id": MODULE.HERB_ID,
               "player_point": [940, 970], "ground": [],
               "inventory": {MODULE.ITEM_NAME: MODULE.ITEM_QUANTITY}}
    return {
        "player": "ArtPlayer", "run_id": 7, "drop_id": drop,
        "snapshots": {"cached": cached, "pickup": pickup, "resumed": resumed},
        "history": {
            "action": {"gap": False, "events": [{
                "kind": "pickup", "target_id": drop, "result": "accepted",
                "actor_id": "entity/player/ArtPlayer",
                "item_name": MODULE.ITEM_NAME, "quantity": MODULE.ITEM_QUANTITY,
            }]},
            "transport": {"gap": False, "events": []},
        },
    }


def test_assess_accepts_cached_herb_pickup_and_closer_competitor() -> None:
    # Arrange
    report = valid_report()

    # Act
    checks = MODULE.assess(report)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("change", "failed_check"),
    [
        (lambda r: r["snapshots"]["resumed"].update(target_id=MODULE.ALTERNATIVE_ID),
         "pickup_interrupted_cached_herb"),
        (lambda r: r["snapshots"]["pickup"].update(ground=[]),
         "late_drop_was_rendered_before_pickup"),
        (lambda r: r["snapshots"]["resumed"]["herb"]["point"].__setitem__(0, 900),
         "source_actor_identity_survived"),
        (lambda r: r["snapshots"]["resumed"].update(player_point=[1000, 1000]),
         "closer_alternative_was_available_on_resume"),
        (lambda r: r["snapshots"]["resumed"]["inventory"].update({MODULE.ITEM_NAME: 0}),
         "bag_reconciles_and_drop_disappears"),
        (lambda r: r["history"]["action"]["events"][0].update(result="rejected"),
         "one_authoritative_pickup"),
        (lambda r: r["history"]["transport"].update(gap=True),
         "wire_histories_complete"),
        (lambda r: r["snapshots"]["pickup"].update(run_id=8),
         "one_uninterrupted_run"),
    ],
)
def test_assess_rejects_missing_authoritative_evidence(change, failed_check: str) -> None:
    # Arrange
    report = copy.deepcopy(valid_report())
    change(report)

    # Act
    with pytest.raises(AssertionError) as error:
        MODULE.assess(report)

    # Assert
    assert error.value.args[0][failed_check] is False


def test_late_fixture_old_guard_is_reported_as_unavailable() -> None:
    # Arrange
    response = HTTPError("http://example.invalid", 409, "conflict", {},
                         io.BytesIO(b"stop assistant before arranging items"))

    # Act
    with patch.object(MODULE, "post", side_effect=response):
        with pytest.raises(MODULE.FixtureUnavailable) as error:
            MODULE.arrange_late_pickup("http://example.invalid", "ArtPlayer", 42)

    # Assert
    assert "HTTP 409" in str(error.value)


def test_late_fixture_stage_rejection_is_not_mistaken_for_missing_capability() -> None:
    # Arrange
    response = HTTPError("http://example.invalid", 409, "conflict", {},
                         io.BytesIO(b"late pickup showcase requires a pursued resource"))

    # Act
    with patch.object(MODULE, "post", side_effect=response):
        with pytest.raises(MODULE.FixtureGeometryError) as error:
            MODULE.arrange_late_pickup("http://example.invalid", "ArtPlayer", 42)

    # Assert
    assert "requires a pursued resource" in str(error.value)


def test_late_fixture_uses_existing_route_and_explicit_running_mode() -> None:
    # Arrange
    requests: list[tuple[str, dict]] = []

    def record(_backend: str, route: str, **params: object) -> None:
        requests.append((route, params))

    # Act
    with patch.object(MODULE, "post", side_effect=record):
        result = MODULE.arrange_late_pickup("http://example.invalid", "ArtPlayer", 42)

    # Assert
    assert requests == [("pickup/showcase", {
        "player": "ArtPlayer", "batch": 42, "corner": "true", "late": "true",
    })]
    assert result["status"] == 204


def test_validate_urls_rejects_production_backend() -> None:
    # Arrange
    backend = "http://dev-host.example-tailnet.ts.net:14823"
    page = (
        "http://dev-host.example-tailnet.ts.net:9391/x/?"
        "server-port=14823&"
        "asset-base=http%3A%2F%2Fdev-host.example-tailnet.ts.net%3A14823&"
        "debug-simulation=1"
    )

    # Act
    with pytest.raises(ValueError, match="isolated"):
        MODULE.validate_urls(page, backend)

    # Assert
    assert MODULE.validate_urls(page.replace("14823", "14824"), backend.replace("14823", "14824"))


@pytest.mark.parametrize("starter", [[10080, 11376], [8142, 7777], [18184, 5944]])
def test_source_stage_planner_finds_blocked_herb_and_reachable_corner(
    starter: list[int],
) -> None:
    # Arrange: this is a recorded source-city coordinate; no browser is opened.
    rows = MODULE.gather_rows()

    # Act
    placement = MODULE.plan_stage(starter)

    # Assert
    assert placement["herb"][0] == placement["centre"][0] + 128
    assert placement["herb"][1] == placement["centre"][1]
    assert placement["first_corner"] == [
        placement["stage_requested"][0] - 200,
        placement["stage_requested"][1] - 100,
    ]
    assert placement["alternative"] == [
        placement["herb"][0] - 280,
        placement["herb"][1] - 48,
    ]
    assert placement["gather_row_count"] == 23
    assert placement["path_depth"] <= MODULE.MAX_STAGE_DEPTH
    centre = placement["centre"]
    variants = [(centre[0] + dx, centre[1] + dy)
                for dx in range(20, 28) for dy in (-2, 0, 2)]
    assert MODULE.candidate_order(
        variants, placement["herb"], placement["alternative"], len(rows)
    )
    assert placement["obstacle_sha256"]


def test_source_gather_rows_prove_same_skill_level_and_actual_showcase_layout() -> None:
    # Arrange
    origin = [8032, 8560]

    # Act
    rows = MODULE.gather_rows()
    herb = MODULE.showcase_point(origin, MODULE.HERB_INDEX, count=len(rows))
    alternative = MODULE.showcase_point(origin, MODULE.ALTERNATIVE_INDEX, count=len(rows))

    # Assert
    assert len(rows) == 23
    assert (rows[4]["name"], rows[4]["required_level"]) == ("初级药草", 0)
    assert (rows[6]["name"], rows[6]["required_level"]) == ("直原木", 0)
    assert herb == origin
    assert alternative == [origin[0] - 280, origin[1] - 48]


def test_resource_showcase_request_and_204_response_focus_index_four() -> None:
    # Arrange: real source rows and the same projection fields as a browser.
    origin = [16864, 6736]
    rows = MODULE.gather_rows()
    entities = []
    for index, row in enumerate(rows):
        x, y = MODULE.showcase_point(origin, index, count=len(rows))
        entities.append({
            "id": f"entity/npc-spawn/debug-resource-showcase/gather/{index:03}",
            "name": row["name"], "world_x": x, "world_y": y,
        })
    view = {
        "player": {"confirmed": [origin[0] - 106, origin[1]]},
        "map": {"name": MODULE.GEOMETRY.CITY}, "entities": entities,
    }
    requests = []

    class Browser:
        def ev(self, _expression: str) -> dict:
            return view

        def wait(self, _expression: str) -> None:
            pass

        def ready(self) -> None:
            pass

    class Response:
        status = 204

        def __enter__(self):
            return self

        def __exit__(self, *_args):
            return False

        def read(self) -> bytes:
            return b""

    def respond(request, timeout: int):
        requests.append((request, timeout))
        return Response()

    # Act: exercise stage_resources -> post -> URL construction -> 204 parsing.
    with patch.object(MODULE, "urlopen", side_effect=respond):
        fixture = MODULE.stage_resources(
            Browser(), "http://isolated.example:14827",
            {"herb": origin, "alternative": [origin[0] - 280, origin[1] - 48]},
        )

    # Assert
    assert len(requests) == 1
    request, timeout = requests[0]
    parsed = urlsplit(request.full_url)
    assert request.get_method() == "POST" and timeout == 30
    assert parsed.path == "/debug/simulation/resources/showcase"
    assert parse_qs(parsed.query) == {
        "map": [MODULE.GEOMETRY.CITY], "x": [str(origin[0])], "y": [str(origin[1])],
        "mode": ["gather"], "index": [str(MODULE.HERB_INDEX)],
        "at_origin": ["true"], "full": ["true"],
    }
    assert fixture["candidate_ids"][0] == MODULE.HERB_ID


def test_existing_character_uses_ordinary_login_and_checks_art_identity() -> None:
    # Arrange
    class Browser:
        def __init__(self) -> None:
            self.logged_in: list[str] = []

        def login(self, account: str) -> None:
            self.logged_in.append(account)

        def ev(self, _expression: str) -> str:
            return "Art703d895"

    browser = Browser()

    # Act
    player = MODULE.login_character(browser, "prb703d895")

    # Assert
    assert player == "Art703d895"
    assert browser.logged_in == ["prb703d895"]
