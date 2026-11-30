import importlib.util
from pathlib import Path


def load_module():
    path = Path(__file__).with_name("right-click-skill-pwright.py")
    spec = importlib.util.spec_from_file_location("right_click_skill_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_scenario_url_uses_dynamic_server_for_assets_and_websocket() -> None:
    # Arrange
    module = load_module()

    # Act
    url = module.scenario_url(
        "http://host:9394/client/?stale=1",
        account="account",
        password="password",
        character="character",
        ws_url="ws://host:15123/ws",
        server_http_base="http://host:15123",
    )

    # Assert
    assert "asset-base=http%3A%2F%2Fhost%3A15123" in url
    assert "ws-url=ws%3A%2F%2Fhost%3A15123%2Fws" in url
    assert "server-http-base=http%3A%2F%2Fhost%3A15123" in url


def test_scenario_url_prefers_the_static_asset_base_when_given() -> None:
    # Arrange
    module = load_module()

    # Act
    url = module.scenario_url(
        "http://host:9394/client/",
        account="account",
        password="password",
        character="character",
        ws_url="ws://host:15123/ws",
        server_http_base="http://host:15123",
        asset_base="http://host:18080/",
    )

    # Assert
    assert "asset-base=http%3A%2F%2Fhost%3A18080&" in url
    assert "server-http-base=http%3A%2F%2Fhost%3A15123" in url
