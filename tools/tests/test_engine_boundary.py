"""The engine boundary check passes on the tree and catches violations."""

from __future__ import annotations

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("check_engine_boundary", ROOT / "tools/check_engine_boundary.py")
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def test_the_engine_does_not_depend_on_or_name_the_game() -> None:
    # Arrange / Act
    found = SUBJECT.violations(ROOT)

    # Assert
    assert found == []


def test_a_game_dependency_and_a_game_name_are_reported(tmp_path: Path) -> None:
    # Arrange
    crate = tmp_path / "server" / "engine" / "leaky"
    (crate / "src").mkdir(parents=True)
    (tmp_path / "server" / "crates" / "game").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "leaky"\nversion = "0.1.0"\n\n'
        '[dependencies]\ngame = { path = "../../crates/game" }\n',
        encoding="utf-8",
    )
    (crate / "src" / "lib.rs").write_text("// the xlqy client\n", encoding="utf-8")

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert any("publish = false" in line for line in found)
    assert any("dependencies.game" in line for line in found)
    assert any("lib.rs:1" in line for line in found)


def test_an_example_game_may_depend_only_on_engine_crates(tmp_path: Path) -> None:
    # Arrange
    (tmp_path / "server" / "engine" / "clock").mkdir(parents=True)
    (tmp_path / "server" / "crates" / "game").mkdir(parents=True)
    example = tmp_path / "server" / "examples" / "demo"
    (example / "src").mkdir(parents=True)
    (example / "Cargo.toml").write_text(
        '[package]\nname = "demo"\nversion = "0.1.0"\npublish = false\n\n'
        '[dependencies]\nengine-clock = { path = "../../engine/clock" }\n'
        'game = { path = "../../crates/game" }\n',
        encoding="utf-8",
    )

    # Act
    found = SUBJECT.violations(tmp_path)

    # Assert
    assert found == ["server/examples/demo: dependencies.game reaches outside the engine"]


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
