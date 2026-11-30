"""Offline AAA for source-grid placement used by the real Chrome runner."""

from __future__ import annotations

import importlib.util
import json
import struct
from pathlib import Path

PATH = Path(__file__).with_name("assistant-shared-counter-geometry.py")
SPEC = importlib.util.spec_from_file_location("assistant_shared_counter_geometry", PATH)
assert SPEC is not None and SPEC.loader is not None
GEOMETRY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GEOMETRY)


def test_source_grid_plan_has_blocked_herb_and_nonzero_same_cell_enemy() -> None:
    # Arrange
    starter = (10015, 11534)
    catalogue = json.loads((GEOMETRY.ROOT / "data/maps/obstacles/catalogue.json").read_text())
    entry = next(row for row in catalogue["maps"] if row["name"] == "杭州城")
    data = (GEOMETRY.ROOT / "data/maps" / entry["file"]).read_bytes()

    def collision(point: list[int]) -> int:
        col, row = point[0] // 64, point[1] // 32
        return struct.unpack_from("<H", data, 2 * (row * entry["cols"] + col))[0]

    # Act
    result = GEOMETRY.plan(starter)
    stage, herb, near, far, replacement = (
        result[name] for name in ("stage", "herb", "near_enemy", "far_enemy", "replacement")
    )

    # Assert
    assert stage == [10102, 11376] and herb == [10208, 11376]
    assert collision(stage) == 0 and collision(near) == 0
    assert collision(herb) == GEOMETRY.MAP_OBST
    assert stage != near and [stage[0] // 64, stage[1] // 32] == [near[0] // 64, near[1] // 32]
    assert 17 <= stage[0] - near[0] <= 27
    assert abs(32 - (stage[0] - near[0])) <= 16  # first source projectile sweep intersects
    assert herb[0] - stage[0] > 100  # source gather cannot complete in place
    assert 100 < abs(far[0] - stage[0]) < 400 and abs(far[1] - stage[1]) < 200
    assert abs(replacement[0] - stage[0]) >= 1_024
    assert result["stage_path_depth"] > 0
