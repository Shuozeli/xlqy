import importlib.util
from pathlib import Path


def load_module():
    path = Path(__file__).with_name("right-click-entity-pwright.py")
    spec = importlib.util.spec_from_file_location("right_click_entity_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_source_direction_matches_original_eight_way_thresholds() -> None:
    # Arrange
    module = load_module()
    vectors = [
        ((0, 32), 0),
        ((-64, 32), 1),
        ((-64, 0), 2),
        ((-64, -32), 3),
        ((0, -32), 4),
        ((64, -32), 5),
        ((64, 0), 6),
        ((64, 32), 7),
    ]

    # Act
    actual = [module.source_direction(dx, dy) for (dx, dy), _ in vectors]

    # Assert
    assert actual == [expected for _, expected in vectors]


def test_enemy_pointer_aims_at_the_upper_body_of_the_drawn_frame() -> None:
    # Arrange: KmObj::PtInObj hit-tests the drawn frame box, so the click
    # lands a fifth of the way down from the frame top, not at the feet.
    module = load_module()
    seen: list[str] = []

    class Browser:
        def ev(self, expression: str) -> dict:
            seen.append(expression)
            return {}

    # Act
    module.isolated_enemy_point(Browser())

    # Assert
    assert "e.pick_frame" in seen[0]
    assert "ay=f.min[1]+(f.max[1]-f.min[1])/5" in seen[0]
