"""The list the client builds check must name every picture an original client has."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_the_list_names_every_original_item_picture():
    # Arrange
    listed = (ROOT / "build_support/item_picture_ids.txt").read_text().splitlines()
    found = [
        entry["id"].removeprefix("item-visual/")
        for name in ("item-icon-mapping.json", "item-icon-later-originals.json")
        for entry in json.loads((ROOT / "tools" / name).read_text())["entries"]
    ]

    # Act
    expected = sorted(found)

    # Assert
    assert listed == expected
