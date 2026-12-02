import json
import os
import subprocess
import sys
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
# The builder also reads the original server's item list beside the checkout
# (`../Usr/GameServer`), a private input. Without it the tests check the
# committed graph instead of a regenerated one; XLQY_REQUIRE_PRIVATE_INPUTS=1
# (the release gate) makes a missing input a failure.
ORIGINAL_SERVER = ROOT.parent / "Usr" / "GameServer"


class MainStoryAcquisitionGraphTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if ORIGINAL_SERVER.is_dir() or os.environ.get("XLQY_REQUIRE_PRIVATE_INPUTS") == "1":
            subprocess.run(
                [sys.executable, str(ROOT / "tools/build_main_story_acquisition_graph.py")],
                cwd=ROOT,
                check=True,
            )
        cls.payload = json.loads(
            (ROOT / "data/tasks/main_story_acquisition_graph.json").read_text(encoding="utf-8")
        )

    def test_every_main_story_requirement_is_in_the_audit(self):
        self.assertEqual(self.payload["summary"]["main_story_requirement_count"], 165)
        self.assertEqual(self.payload["summary"]["prerequisite_task_count"], 11)
        self.assertGreater(self.payload["summary"]["prerequisite_requirement_count"], 0)

    def test_zhu_ni_items_have_one_aggregated_drop_strategy_each(self):
        graph = self.payload["graph"]["朱妮被劫"]
        for item in ("绸缎", "朱妮的包裹"):
            self.assertEqual(len(graph[item]), 1)
            self.assertEqual(graph[item][0]["kind"], "task-drop")
            self.assertEqual(graph[item][0]["targets"][0]["monster"], "强盗")

    def test_multi_monster_drop_is_one_strategy(self):
        strategies = self.payload["graph"]["杭州画舫"]["年画"]
        self.assertEqual(len(strategies), 1)
        self.assertEqual(len(strategies[0]["targets"]), 4)

    def test_scripted_and_combat_evidence_remain_distinct(self):
        self.assertEqual(
            self.payload["graph"]["仙侣起程"]["青龙玉佩"][0]["kind"], "script-grant"
        )
        kinds = {entry["kind"] for entry in self.payload["graph"]["月光宝盒"]["守月火蟾精"]}
        self.assertIn("scripted-combat", kinds)

    def test_liu_ghost_uses_the_original_candle_spawn_chain(self):
        strategy = self.payload["graph"]["柳家大院"]["鬼魂"][0]
        self.assertEqual(strategy["kind"], "scripted-combat")
        candle = strategy["spawn_items"][0]
        self.assertEqual(candle["item_name"], "凤烛")
        self.assertEqual(candle["item_script"], "\\Task\\物品\\凤烛.txt")
        self.assertEqual(
            {key: candle["spawns"][0][key] for key in ("monster", "map", "x", "y")},
            {"monster": "鬼魂", "map": "杭州城", "x": 10840, "y": 8383},
        )

    def test_taihu_monsters_use_the_original_tourist_dialogue_spawn_chain(self):
        for monster in ("虾将", "蛙魔", "蟾蜍妖", "蟹魔将"):
            strategy = self.payload["graph"]["太湖妖怪"][monster][0]
            self.assertEqual(strategy["kind"], "scripted-combat")
            self.assertEqual(len(strategy["spawn_dialogues"]), 1)
            dialogue = strategy["spawn_dialogues"][0]
            self.assertEqual(
                {key: dialogue[key] for key in ("npc_name", "map", "dialogue_script", "server_script")},
                {
                    "npc_name": "游客",
                    "map": "太湖",
                    "dialogue_script": "\\Talk\\太湖\\游客.txt",
                    "server_script": "\\Task\\主线任务\\太湖妖怪.txt",
                },
            )
            self.assertEqual(dialogue["task_guards"][0]["source_line"], 2)
            self.assertEqual(dialogue["handoff"]["source_line"], 6)
            self.assertEqual(dialogue["spawns"][0]["host_call"], "AddNpc")
            self.assertEqual(dialogue["provider_relocations"][0]["source_line"], 12)
            self.assertEqual(
                dialogue["provider_populations"][0]["population_count"],
                20,
            )

    def test_demon_seed_pearl_keeps_its_original_typed_use_teleport(self):
        strategy = self.payload["graph"]["魔种初踪"]["原界珠"][0]
        self.assertEqual(strategy["kind"], "script-grant")
        self.assertEqual(
            {key: strategy["use_effect"][key] for key in (
                "item_script", "map", "x", "y", "direction"
            )},
            {
                "item_script": "\\Task\\物品\\原界珠.txt",
                "map": "七星洞",
                "x": 1243,
                "y": 7393,
                "direction": 3,
            },
        )
        self.assertEqual(
            [row["host_call"] for row in strategy["use_effect"]["evidence"]],
            ["LoadMap", "Stand"],
        )

    def test_demon_seed_soap_is_crafted_from_its_two_original_task_drops(self):
        strategies = self.payload["graph"]["魔种初踪"]["香皂"]
        self.assertEqual(len(strategies), 1)
        strategy = strategies[0]
        self.assertEqual(strategy["kind"], "craft-item")
        self.assertEqual(strategy["operation"], "合成")
        self.assertEqual(strategy["output"], {"item_name": "香皂", "quantity": 1})
        self.assertEqual(
            {
                ingredient["item_name"]: (
                    ingredient["required"],
                    ingredient["acquisition"]["targets"][0]["monster"],
                    ingredient["acquisition"]["targets"][0]["denominator"],
                )
                for ingredient in strategy["ingredients"]
            },
            {
                "香樟树叶": (10, "食人花", 2),
                "香料": (8, "蜜蜂", 2),
            },
        )
        self.assertNotIn(
            ("魔种初踪", 4, "香皂"),
            {(row["task_id"], row["step_index"], row["target"])
             for row in self.payload["unresolved"]},
        )

    def test_lingyin_implicit_combat_comes_from_the_source_reward_script(self):
        gates = self.payload["implicit_combat"]["灵隐妖僧"]
        self.assertEqual(len(gates), 1)
        gate = gates[0]
        self.assertEqual(gate["kind"], "scripted-combat")
        self.assertEqual(gate["target"], "慧清的魔宠")
        self.assertEqual(gate["source_variable"], 3)
        self.assertEqual(
            {key: gate["spawn"][key] for key in ("monster", "x", "y")},
            {"monster": "慧清的魔宠", "x": 14903, "y": 4831},
        )
        self.assertEqual(gate["spawn"]["evidence"]["source_line"], 17)
        self.assertEqual(gate["task_variable_evidence"]["source_line"], 18)

    def test_golden_shield_uses_the_spawned_huiqing_ordinary_drop(self):
        strategies = self.payload["graph"]["黄金玲珑"]["玲珑盾"]
        self.assertEqual([strategy["kind"] for strategy in strategies], ["task-drop"])
        target = strategies[0]["targets"][0]
        self.assertEqual(target["monster"], "魔种慧清")
        self.assertEqual(target["denominator"], 1)
        self.assertEqual(target["populations"], [])
        self.assertEqual(
            target["scripted_spawn_evidence"][0]["script"],
            "\\Task\\主线任务\\玲珑宝盒之怪.txt",
        )
        self.assertEqual(target["scripted_spawn_evidence"][0]["source_line"], 22)
        self.assertNotIn("script-grant", {
            strategy["kind"] for strategy in strategies
        })

    def test_live_pheasant_is_acquired_through_original_capture_skill(self):
        strategies = self.payload["graph"]["捕捉山鸡"]["山鸡"]
        self.assertEqual(len(strategies), 1)
        self.assertEqual(strategies[0]["kind"], "capture-pet")
        self.assertEqual(strategies[0]["skill_id"], "生活/捕捉")
        self.assertEqual(strategies[0]["health_gate"], "at-or-below-half")
        self.assertEqual(strategies[0]["targets"][0]["map"], "杭州城")
        self.assertEqual(strategies[0]["targets"][0]["population_count"], 300)

    def test_wash_heart_red_ant_dependency_uses_source_task_drop(self):
        strategies = self.payload["graph"]["【启缘篇】红蚂蚁粉"]["红蚂蚁粉"]
        self.assertEqual(len(strategies), 1)
        self.assertEqual(strategies[0]["kind"], "task-drop")
        self.assertEqual(strategies[0]["targets"][0]["monster"], "红蚂蚁")

    def test_wash_heart_lost_package_drop_has_real_population_route(self):
        strategy = self.payload["graph"]["【启缘篇】失而复得"]["装古董的包袱"][0]
        self.assertEqual(strategy["kind"], "task-drop")
        poison_orchid = next(
            target for target in strategy["targets"] if target["monster"] == "毒刺兰"
        )
        self.assertEqual(poison_orchid["map"], "仙霞岭")
        self.assertEqual(poison_orchid["populations"][0]["population_count"], 500)

    def test_xixin_prerequisites_use_real_cross_task_rewards(self):
        graph = self.payload["graph"]
        expected = {
            ("【启缘篇】救死扶伤", "清酒"): "【启缘篇】消灭害虫",
            ("【启缘篇】救死扶伤", "止血散"): "【启缘篇】东施借镜",
        }
        for (task_id, item_name), provider_id in expected.items():
            strategies = graph[task_id][item_name]
            self.assertEqual([strategy["kind"] for strategy in strategies], ["prerequisite-task-reward"])
            self.assertIn(provider_id, {
                provider["task_id"] for provider in strategies[0]["providers"]
            })
        prerequisite_unresolved = [
            row for row in self.payload["unresolved"]
            if row["task_id"].startswith("【启缘篇】")
        ]
        self.assertEqual(prerequisite_unresolved, [])

    def test_qinghuo_preserves_both_original_gender_branches(self):
        branch = self.payload["role_branches"]["青炔火玉"]
        self.assertEqual(branch["team_contract"]["member_count"], 2)
        self.assertTrue(branch["team_contract"]["opposite_sex"])
        male = branch["actors"]["male"]
        female = branch["actors"]["female"]
        self.assertEqual(male["start_provider"]["npc_name"], "太公佑")
        self.assertEqual(female["start_provider"]["npc_name"], "文清")
        requirements = {
            row["item_name"]: row
            for row in male["source_variables"]["1"]["requirements"]
        }
        self.assertEqual(requirements["葛根"]["required"], 5)
        self.assertEqual(requirements["葛根"]["acquisition"]["kind"], "source-gather")
        self.assertEqual(requirements["葛根"]["acquisition"]["resource"], "初级药草")
        self.assertEqual(requirements["葛根"]["acquisition"]["ready_seconds"], 5)
        self.assertEqual(requirements["黄柏"]["required"], 5)
        self.assertEqual(requirements["黄柏"]["acquisition"]["kind"], "task-drop")
        self.assertEqual(
            {target["monster"] for target in requirements["黄柏"]["acquisition"]["targets"]},
            {"吸血蝙蝠", "飞天蝙蝠", "幻影蝙蝠", "蝙蝠"},
        )
        female_stage = female["source_variables"]["1"]
        self.assertEqual(female_stage["item_name"], "青炔玉")
        self.assertEqual(female_stage["target"], "火精")
        self.assertEqual(
            {key: female_stage["spawn"][key] for key in ("map", "x", "y")},
            {"map": "杭州城", "x": 27277, "y": 2144},
        )
        self.assertEqual(
            female["source_variables"]["2"]["provider"]["npc_name"],
            "太公佑",
        )

    def test_moon_fragrance_preserves_both_original_ingredient_branches(self):
        branch = self.payload["role_branches"]["月色五香"]
        male = branch["actors"]["male"]["source_variables"]
        female = branch["actors"]["female"]["source_variables"]
        male_requirements = {
            row["item_name"]: row for row in male["1"]["requirements"]
        }
        self.assertEqual(set(male_requirements), {"闭香草", "月色丁香"})
        self.assertTrue(all(
            row["acquisition"]["kind"] == "task-drop"
            for row in male_requirements.values()
        ))
        self.assertEqual(
            {
                target["monster"]
                for row in male_requirements.values()
                for target in row["acquisition"]["targets"]
            },
            {"黑寡妇", "多目狼蛛", "金甲魔蛛"},
        )
        self.assertEqual(
            [row["item_name"] for row in female["1"]["requirements"]],
            ["紫罗兰蕊", "幻梦晨露"],
        )
        self.assertEqual(female["1"]["acquisition_provider"]["npc_name"], "阴阳书生")
        self.assertEqual(female["1"]["acquisition_provider"]["map"], "太湖")
        self.assertEqual(
            female["1"]["acquisition_offer"]["accept_choice_text"],
            "当然要了!给你钱!",
        )
        self.assertEqual(female["1"]["cost"], {"gold": 100})
        for stages in (male, female):
            self.assertEqual(stages["2"]["provider"]["npc_name"], "杜十娘")
            self.assertEqual(stages["2"]["requires_both_source_variable"], 2)
            self.assertEqual(stages["3"]["provider"]["npc_name"], "渔翁")

    def test_ten_tombs_task_drop_retains_its_original_script_trigger(self):
        strategy = self.payload["graph"]["十方之墓"]["封印的元神"][0]
        self.assertEqual(strategy["kind"], "task-drop")
        target = strategy["targets"][0]
        self.assertEqual(target["monster"], "变异的慧清")
        providers = {
            provider["npc_name"]: provider
            for provider in target["scripted_spawn_providers"]
        }
        self.assertEqual(set(providers), {"乩童", "妙善"})
        self.assertTrue(providers["乩童"]["declared_for_step"])
        self.assertFalse(providers["妙善"]["declared_for_step"])
        self.assertEqual(
            providers["乩童"]["trigger"]["target_script"],
            "\\Task\\主线任务\\十方之墓.txt",
        )

    def test_ten_tombs_children_use_original_life_skill_sources(self):
        perfume = self.payload["graph"]["天香毛囊"]["天香囊"]
        self.assertEqual([strategy["kind"] for strategy in perfume], ["source-peel"])
        self.assertEqual(perfume[0]["skill_id"], "生活/剥取")
        self.assertEqual(perfume[0]["ready_seconds"], 5)
        self.assertEqual(perfume[0]["targets"][0]["monster"], "雪貂")
        self.assertEqual(perfume[0]["targets"][0]["required_level"], 3)
        self.assertEqual(perfume[0]["targets"][0]["reward_value"], 3000)
        self.assertEqual(perfume[0]["targets"][0]["populations"][0]["map"], "仙霞岭秘道")

        expected_gathering = {
            ("断龙之石", "断龙石"): ("dig", {"三级矿藏", "四级矿藏", "五级矿藏"}),
            ("采集仙芝", "洛羽仙芝"): ("gather", {"三级药草", "四级药草", "五级药草"}),
        }
        for (task_id, item_name), (interaction, resources) in expected_gathering.items():
            strategies = self.payload["graph"][task_id][item_name]
            self.assertEqual([strategy["kind"] for strategy in strategies], ["source-gather"])
            self.assertEqual(
                {source["resource"] for source in strategies[0]["sources"]},
                resources,
            )
            self.assertTrue(all(
                source["interaction"] == interaction and source["ready_seconds"] == 5
                for source in strategies[0]["sources"]
            ))

        unresolved = {
            (row["task_id"], row["target"])
            for row in self.payload["unresolved"]
        }
        self.assertNotIn(("天香毛囊", "天香囊"), unresolved)
        self.assertNotIn(("断龙之石", "断龙石"), unresolved)
        self.assertNotIn(("采集仙芝", "洛羽仙芝"), unresolved)


if __name__ == "__main__":
    unittest.main()
