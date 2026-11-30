from __future__ import annotations

import json
import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace


GAME_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(GAME_ROOT / "tools"))
import rebuild_client_trap_catalogue as source  # noqa: E402


CATALOGUE_PATH = GAME_ROOT / "data/maps/client_traps/catalogue.json"
OBSTACLE_PATH = GAME_ROOT / "data/maps/obstacles/catalogue.json"
SERVER_PORTAL_PATH = GAME_ROOT / "data/maps/interactions/catalogue.json"


class ClientTrapCatalogueTests(unittest.TestCase):
    def test_missing_declared_section_keeps_source_zero_quad(self) -> None:
        # Arrange: KmMapTrap::Load allocates both TrapN nodes, although Trap1
        # has no section in the map file.
        body = (
            b"[Init]\r\nWidth=640\r\nHeight=320\r\nTrap=2\r\n"
            b"[Trap0]\r\nX1=200\r\nY1=40\r\nX2=100\r\nY2=80\r\n"
            b"X3=200\r\nY3=120\r\nX4=300\r\nY4=80\r\nFile=\\trap\\door.txt\r\n"
        )

        # Act
        parsed = source.parse_map(body, "test.map")

        # Assert
        self.assertEqual((parsed["width_px"], parsed["height_px"]), (640, 320))
        self.assertEqual(len(parsed["traps"]), 2)
        self.assertEqual(
            parsed["traps"][0]["quad"],
            [[200, 40], [100, 80], [200, 120], [300, 80]],
        )
        self.assertEqual(parsed["traps"][0]["script"], "\\trap\\door.txt")
        self.assertFalse(parsed["traps"][1]["section_present"])
        self.assertEqual(parsed["traps"][1]["quad"], [[0, 0]] * 4)
        self.assertEqual(parsed["traps"][1]["script"], "")

    def test_later_patch_replaces_the_complete_map_definition(self) -> None:
        # Arrange: map1 is a patch, so even a definition with no trap
        # sections replaces older map4 coordinates.
        older = SimpleNamespace(
            entries=[SimpleNamespace(virtual_path="/map/五行山/五行山山洞三.map", archive="map4")]
        )
        patch_entry = SimpleNamespace(virtual_path="/map/五行山/五行山山洞三.map", archive="map1")
        patch = SimpleNamespace(entries=[patch_entry])

        # Act
        selected = source.select_map_entries([older, patch])

        # Assert
        self.assertIs(selected[patch_entry.virtual_path], patch_entry)

    def test_checked_in_catalogue_has_exact_selected_client_inventory(self) -> None:
        # Arrange
        catalogue = json.loads(CATALOGUE_PATH.read_text(encoding="utf-8"))
        obstacles = json.loads(OBSTACLE_PATH.read_text(encoding="utf-8"))
        maps = {record["name"]: record for record in catalogue["maps"]}

        # Act
        missing = {
            record["name"]: [
                trap["source_index"]
                for trap in record["traps"]
                if not trap["section_present"]
            ]
            for record in catalogue["maps"]
            if any(not trap["section_present"] for trap in record["traps"])
        }

        # Assert
        self.assertEqual(catalogue["version"], 1)
        self.assertEqual(catalogue["counts"], source.EXPECTED_COUNTS)
        self.assertEqual(set(maps), {record["name"] for record in obstacles["maps"]})
        self.assertEqual(
            {archive: sum(record["source_archive"] == archive for record in maps.values())
             for archive in ("map1.big", "map4.big")},
            {"map1.big": 63, "map4.big": 29},
        )
        self.assertEqual(
            missing,
            {
                "五行山山洞三": [0, 1],
                "天目山": [3],
                "武夷山": [3, 4],
                "武当山": [3],
                "江陵府": list(range(5, 16)),
            },
        )
        self.assertEqual(maps["青水五层"]["declared_trap_count"], 0)
        self.assertEqual(maps["杭州城"]["traps"][0]["quad"],
                         [[386, 239], [235, 314], [384, 389], [535, 314]])

    def test_client_traps_are_not_the_server_portal_regions(self) -> None:
        # Arrange
        client = json.loads(CATALOGUE_PATH.read_text(encoding="utf-8"))
        server = json.loads(SERVER_PORTAL_PATH.read_text(encoding="utf-8"))
        client_maps = {record["name"]: record for record in client["maps"]}
        server_regions = {(region["map"], region["source_index"]): region
                          for region in server["regions"]}

        # Act
        taihu_client = client_maps["太湖"]["traps"][0]["quad"]
        taihu_server = server_regions[("太湖", 0)]["quad"]

        # Assert: client map1 patch has a different Taihu gateway and seven
        # region indices absent from the server map catalogue.
        self.assertEqual(client_maps["太湖"]["declared_trap_count"], 1)
        self.assertIn(("太湖", 1), server_regions)
        self.assertNotEqual(taihu_client, taihu_server)
        extra = {
            name: sum((name, trap["source_index"]) not in server_regions
                      for trap in client_maps[name]["traps"])
            for name in ("万邪岭", "滇池", "滇池池底", "竹林沼泽", "苗疆竹林")
        }
        self.assertEqual(extra, {"万邪岭": 1, "滇池": 2, "滇池池底": 1,
                                 "竹林沼泽": 1, "苗疆竹林": 2})

    def test_checked_in_bytes_rebuild_from_original_archives(self) -> None:
        # Arrange: CI may not have the licensed source distribution. When it
        # does, this proves archive hashes, precedence and deterministic JSON.
        location = os.environ.get("XLQY_SOURCE_DIR")
        if location is None:
            self.skipTest("set XLQY_SOURCE_DIR to verify original BIG archives")
        source_dir = Path(location)

        # Act
        generated = source.build_catalogue(source_dir)
        encoded = (json.dumps(generated, ensure_ascii=False, indent=2) + "\n").encode("utf-8")

        # Assert
        self.assertEqual(encoded, CATALOGUE_PATH.read_bytes())


if __name__ == "__main__":
    unittest.main()
