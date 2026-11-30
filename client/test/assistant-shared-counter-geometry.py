"""Source-grid-only placement for the shared-counter Chrome scenario.

This is a build-input reader, not a gameplay data endpoint. A live runner must
still confirm the authoritative player point and every spawned actor in Chrome.
"""

from __future__ import annotations

import json
import struct
from collections import deque
from math import isqrt
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CITY = "杭州城"
CELL_X = 64
CELL_Y = 32
MAP_OBST = 65_535


def _inside_city(x: int, y: int, quad: list[list[int]]) -> bool:
    top = min(quad, key=lambda point: point[1])
    left = min(quad, key=lambda point: point[0])
    bottom = max(quad, key=lambda point: point[1])
    right = max(quad, key=lambda point: point[0])
    if not (left[0] <= x <= right[0] and top[1] <= y <= bottom[1]):
        return False
    points = [top, left, bottom, right]
    relative = [(point[0] - x, point[1] - y) for point in points]
    return all(
        first[0] * second[1] <= second[0] * first[1]
        for first, second in zip(relative, relative[1:] + relative[:1], strict=True)
    )


def plan(starter: tuple[int, int]) -> dict:
    """Find nearby connected player ground, blocked herb, and two real NPC cells."""
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    entries = [entry for entry in catalogue["maps"] if entry["name"] == CITY]
    assert len(entries) == 1 and entries[0]["client_server_match"] is True
    entry = entries[0]
    assert (entry["cell_width"], entry["cell_height"]) == (CELL_X, CELL_Y)
    data = (ROOT / "data/maps" / entry["file"]).read_bytes()
    width, height = entry["cols"], entry["rows"]
    assert len(data) == width * height * 2
    quad = entry["city_quad"]
    assert _inside_city(*starter, quad), starter

    def collision(col: int, row: int) -> int:
        if not (0 <= col < width and 0 <= row < height):
            return MAP_OBST
        return struct.unpack_from("<H", data, 2 * (row * width + col))[0]

    def centre(col: int, row: int) -> tuple[int, int]:
        return (col * CELL_X + CELL_X // 2, row * CELL_Y + CELL_Y // 2)

    origin = (starter[0] // CELL_X, starter[1] // CELL_Y)
    assert collision(*origin) == 0, "starter cell is not source-passable"
    queue = deque([(origin, 0)])
    seen = {origin}
    candidates = []
    while queue:
        (col, row), depth = queue.popleft()
        if depth > 24:
            continue
        # The chosen source projectile's first collision sweep starts 32
        # units ahead of the caster and has 16-unit half-width. Keep the
        # player 17..27 units east of this cell's centred enemy, while the
        # blocked herb two cells east remains strictly beyond gather range.
        stage = (centre(col, row)[0] + 22, centre(col, row)[1])
        herb = centre(col + 2, row)
        if (
            collision(col, row) == collision(col + 1, row) == 0
            and collision(col + 2, row) == MAP_OBST
            and _inside_city(*stage, quad)
            and _inside_city(*herb, quad)
            and 0 <= stage[0] <= 65_535
            and 0 <= herb[0] <= 65_535
        ):
            candidates.append((depth, abs(stage[0] - starter[0]) + 2 * abs(stage[1] - starter[1]), stage, herb))
        if depth >= 24:
            continue
        for dx, dy in ((1, 0), (0, 1), (-1, 0), (0, -1)):
            other = (col + dx, row + dy)
            if other not in seen and collision(*other) == 0:
                seen.add(other)
                queue.append((other, depth + 1))
    assert candidates, f"no source blocked-neighbour stage reachable from {starter}"
    _, _, stage, herb = min(candidates)
    near_enemy = (stage[0] - 22, stage[1])
    assert near_enemy == centre(stage[0] // CELL_X, stage[1] // CELL_Y)

    far_candidates = []
    replacement_candidates = []
    stage_col, stage_row = stage[0] // CELL_X, stage[1] // CELL_Y
    for col in range(max(0, stage_col - 38), min(width, stage_col + 39)):
        for row in range(max(0, stage_row - 24), min(height, stage_row + 25)):
            if collision(col, row) != 0:
                continue
            point = centre(col, row)
            if not _inside_city(*point, quad):
                continue
            dx, dy = abs(point[0] - stage[0]), abs(point[1] - stage[1])
            distance = isqrt(dx * dx + 4 * dy * dy)
            if 310 <= dx < 400 and dy < 100 and distance > 120:
                far_candidates.append((abs(dx - 360) + dy, point))
            if dx >= 1_024 and dy < 768 and point[0] + 392 <= 65_535:
                replacement_candidates.append((dx + dy, point))
    assert far_candidates, f"no aggro-preserving distant actor point near {stage}"
    assert replacement_candidates, f"no out-of-view replacement point near {stage}"
    far_enemy = min(far_candidates)[1]
    replacement = min(replacement_candidates)[1]
    assert collision(herb[0] // CELL_X, herb[1] // CELL_Y) == MAP_OBST
    assert collision(near_enemy[0] // CELL_X, near_enemy[1] // CELL_Y) == 0
    return {
        "starter": list(starter), "stage": list(stage), "herb": list(herb),
        "near_enemy": list(near_enemy), "far_enemy": list(far_enemy),
        "replacement": list(replacement), "obstacle_file": entry["file"],
        "stage_path_depth": min(candidates)[0],
    }
