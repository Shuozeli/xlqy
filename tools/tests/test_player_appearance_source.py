from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from player_appearance_source import parse_action_ini


class PlayerAppearanceManifestTests(unittest.TestCase):
    def test_source_ini_parser_keeps_single_and_double_tables_separate(self) -> None:
        # Arrange
        raw = (
            b"[source-single]\r\n"
            + b"\r\n".join(f"{index}={20 + index}".encode() for index in range(9))
            + b"\r\n\r\n[source-double]\r\n"
            + b"\r\n".join(f"{index}={10 + index}".encode() for index in range(10))
            + b"\r\n\r\n[20]\r\nother=1\r\n"
        )

        # Act
        single, double = parse_action_ini(raw)

        # Assert
        self.assertEqual({str(index): 20 + index for index in range(9)}, single)
        self.assertEqual({str(index): 10 + index for index in range(10)}, double)

    def test_every_player_variant_declares_the_nine_source_single_actions(self) -> None:
        # Arrange
        manifest = json.loads((ROOT / "assets/player/manifest.json").read_text())
        expected = {
            "抱拳",
            "跪拜",
            "睡觉",
            "吹笛子",
            "吹萧",
            "弹琴",
            "坐椅子",
            "打伞",
            "提灯笼",
        }

        # Act
        declared = {
            variant: expected.intersection(value["actions"])
            for variant, value in manifest["variants"].items()
        }

        # Assert
        self.assertTrue(declared)
        self.assertEqual({variant: expected for variant in declared}, declared)


if __name__ == "__main__":
    unittest.main()
