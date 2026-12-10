"""The engine boundary check passes on the tree and catches violations."""

from __future__ import annotations

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("check_engine_boundary", ROOT / "tools/check_engine_boundary.py")
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)
REPO = SUBJECT.ENGINE_REPOSITORY


def test_the_tree_keeps_the_engine_boundary() -> None:
    # Arrange / Act
    found = SUBJECT.violations(ROOT)

    # Assert
    assert found == []


def test_an_engine_crate_by_path_is_reported(tmp_path: Path) -> None:
    # Arrange: a copy of the engine back inside the game.
    crate = tmp_path / "server" / "crates" / "game"
    crate.mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "game"\nversion = "0.1.0"\n\n'
        '[dependencies]\nengine-host = { path = "../../engine/host" }\n',
        encoding="utf-8",
    )

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert found == [f"server/crates/game/Cargo.toml: engine-host must come from {REPO} at a pinned rev"]


def test_server_and_client_pinned_at_different_revs_are_reported(tmp_path: Path) -> None:
    # Arrange
    for tree, rev in (("server", "aaa"), ("client", "bbb")):
        (tmp_path / tree).mkdir()
        (tmp_path / tree / "Cargo.toml").write_text(
            f'[package]\nname = "{tree}"\nversion = "0.1.0"\n\n'
            f'[dependencies]\nengine-wire = {{ git = "{REPO}", rev = "{rev}" }}\n',
            encoding="utf-8",
        )

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert len(found) == 1
    assert found[0].startswith("engine crates are pinned at different revs")


def test_the_world_naming_the_session_layer_is_reported(tmp_path: Path) -> None:
    # Arrange: world code calls into session; its test module may.
    src = tmp_path / "server" / "crates" / "server" / "src"
    (src / "world").mkdir(parents=True)
    (src / "world.rs").write_text(
        "fn tick() {\n    crate::session::expire(1);\n}\n\n"
        "#[cfg(test)]\nmod tests {\n    fn t() {\n        crate::session::help();\n    }\n}\n",
        encoding="utf-8",
    )
    (src / "world" / "lanes_tests.rs").write_text("use crate::session::x;\n", encoding="utf-8")
    (src / "world" / "lanes.rs").write_text("// see crate::session::y\n", encoding="utf-8")

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert found == ["server/crates/server/src/world.rs:2: the world names the session layer"]


def test_a_kit_crate_depending_on_the_game_is_reported(tmp_path: Path) -> None:
    # Arrange
    crate = tmp_path / "server" / "kit" / "save"
    (crate / "src").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "kit-save"\nversion = "0.1.0"\n\n'
        '[dependencies]\nxlqy3-shared = { path = "../../crates/shared" }\n',
        encoding="utf-8",
    )
    (crate / "src" / "lib.rs").write_text("// generic\nuse xlqy3_shared::models;\n", encoding="utf-8")

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert found == [
        "server/kit/save/Cargo.toml: kit crate depends on the game crate xlqy3-shared",
        "server/kit/save/src/lib.rs:2: kit source names the game",
    ]
