"""AAA contracts for the level-up browser E2E harness."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

import pytest

PATH = Path(__file__).with_name("level-up-refill-pwright.py")
SPEC = importlib.util.spec_from_file_location("level_up_refill_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def test_scenario_url_loads_assets_from_the_dynamic_test_server() -> None:
    # Arrange / Act
    url = SUBJECT.scenario_url(
        "http://macbook.tailnet:9394/client-route/",
        account="level-account",
        password="dev",
        character="升级回满甲",
        ws_url="ws://macbook.tailnet:15033/ws",
        server_http_base="http://macbook.tailnet:15033",
    )
    query = parse_qs(urlsplit(url).query)

    # Assert
    assert query["asset-base"] == ["http://macbook.tailnet:15033"]
    assert query["server-http-base"] == ["http://macbook.tailnet:15033"]
    assert query["ws-url"] == ["ws://macbook.tailnet:15033/ws"]


def test_scenario_url_prefers_the_static_asset_base_when_given() -> None:
    # Arrange / Act
    url = SUBJECT.scenario_url(
        "http://macbook.tailnet:9394/client-route/",
        account="level-account",
        password="dev",
        character="升级回满甲",
        ws_url="ws://macbook.tailnet:15033/ws",
        server_http_base="http://macbook.tailnet:15033",
        asset_base="http://macbook.tailnet:18080/",
    )
    query = parse_qs(urlsplit(url).query)

    # Assert
    assert query["asset-base"] == ["http://macbook.tailnet:18080"]
    assert query["server-http-base"] == ["http://macbook.tailnet:15033"]


def test_refill_assertion_accepts_only_three_full_nontrivial_pools() -> None:
    # Arrange
    complete = {
        "hud": {
            "life": 760,
            "life_max": 760,
            "thew": 10150,
            "thew_max": 10150,
            "mana": 700,
            "mana_max": 700,
        }
    }
    incomplete = {
        "hud": {
            **complete["hud"],
            "mana": 699,
        }
    }

    # Act / Assert
    SUBJECT.assert_refilled(complete)
    with pytest.raises(AssertionError):
        SUBJECT.assert_refilled(incomplete)
