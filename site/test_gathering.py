"""Regression checks for the player guide, using the game's build inputs."""
from collections import Counter
from pathlib import Path
import unittest

import gathering
from build import guide_page


class GatheringGuideTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        data = Path(__file__).resolve().parents[1] / "data"
        cls.targets = {(kind, name): (level, maps, items)
                       for kind, name, level, maps, items in gathering.rows(data)}

    def test_catalogue_and_additions(self):
        self.assertEqual(Counter(k for k, _ in self.targets), {"采集": 23, "挖矿": 18, "剥取": 45})
        self.assertIn("鹿茸", self.targets["采集", "六级药草"][2])
        self.assertIn("一级矿藏", self.targets["挖矿", "一级矿藏"][2])

    def test_filter_names_and_map_policy(self):
        level, maps, items = self.targets["采集", "四级药草"]
        self.assertEqual(level, 4)
        self.assertEqual(maps, {"太湖湖底": True, "武夷山": True})
        self.assertIn("天麻", items)
        self.assertIn("钨金矿石", self.targets["挖矿", "四级矿藏"][2])
        self.assertEqual(self.targets["挖矿", "五级灵石"][1], {"江陵府": True, "桐柏山": False})
        level, maps, items = self.targets["剥取", "竹叶青"]
        self.assertEqual(level, 6)
        self.assertIn("武夷山", maps)
        self.assertIn("蛇胆", items)

    def test_guide_includes_static_table_and_separate_filter_examples(self):
        _, html = guide_page("gathering.md", "guide/gathering", "../../")
        self.assertEqual(html.count('class="harvest"'), 1)
        self.assertIn("桐柏山<em>手动</em>", html)
        self.assertIn("<p>四级药草<br>无根水</p>", html)
        self.assertIn("<p>四级矿藏</p>", html)
        for _, target in self.targets:
            self.assertIn(f"<strong>{target}</strong>", html)
