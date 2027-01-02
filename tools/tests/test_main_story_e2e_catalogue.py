import json
import subprocess
import sys
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


class MainStoryE2eCatalogueTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        subprocess.run(
            [sys.executable, str(ROOT / "tools/build_main_story_e2e_catalogue.py")],
            cwd=ROOT,
            check=True,
        )
        cls.catalogue = json.loads(
            (ROOT / "data/tasks/main_story_e2e_catalogue.json").read_text(encoding="utf-8")
        )

    def test_all_source_main_story_tasks_are_partitioned(self):
        tasks = self.catalogue["tasks"]
        self.assertEqual(len(tasks), 70)
        self.assertEqual(len({task["id"] for task in tasks}), 70)
        self.assertEqual(
            {lane: sum(task["lane"] == lane for task in tasks) for lane in ("shared", "immortal", "demon")},
            {"shared": 40, "immortal": 15, "demon": 15},
        )

    def test_duplicate_source_layer_key_does_not_drop_wind_flower_snow_moon(self):
        diagnostics = self.catalogue["summary"]["duplicate_layer_key_diagnostics"]
        self.assertEqual([entry["task_id"] for entry in diagnostics], ["风花雪月"])
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "风花雪月")
        self.assertEqual((task["chapter"], task["lane"], task["arc"]), (1, "shared", "【月落西陲】"))

    def test_wind_flower_parent_preserves_the_source_fisherman_child_guard(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "风花雪月")
        taigong = next(
            dependency for dependency in task["prerequisite_tasks"]
            if dependency["id"] == "太公垂钓"
        )
        self.assertEqual(taigong["required_parent_step"], 0)
        self.assertEqual(
            {(entry["dialogue_source"], entry["raw"]) for entry in taigong["evidence"]},
            {
                ("data/dialogues/maps/杭州城/渔翁.json", "If($风花雪月 != 1)"),
                (
                    "data/dialogues/maps/天目山/风月婆婆.json",
                    'RunTask("\\Task\\主线任务\\风花雪月奖励.txt")',
                ),
            },
        )

    def test_taigong_completion_preserves_the_source_moon_fragrance_child_gate(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "太公垂钓")
        self.assertEqual(
            [(dependency["id"], dependency["required_parent_step"])
             for dependency in task["prerequisite_tasks"]],
            [("青炔火玉", 2), ("月色五香", 2)],
        )
        moon_fragrance = next(
            dependency for dependency in task["prerequisite_tasks"]
            if dependency["id"] == "月色五香"
        )
        self.assertEqual(moon_fragrance["required_parent_step"], 2)
        self.assertEqual(
            {(entry["script"], entry["raw"]) for entry in moon_fragrance["evidence"]},
            {
                (
                    "\\Task\\主线任务\\杜十娘奖励2.txt",
                    "SetTaskLog($太公垂钓,3)",
                )
            },
        )

    def test_ten_tombs_preserves_all_three_source_sibling_gates(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "十方之墓")
        dependencies = {
            dependency["id"]: dependency
            for dependency in task["prerequisite_tasks"]
        }
        self.assertEqual(set(dependencies), {"天香毛囊", "断龙之石", "采集仙芝"})
        self.assertEqual(
            {task_id: dependency["required_parent_step"]
             for task_id, dependency in dependencies.items()},
            {"天香毛囊": 1, "断龙之石": 1, "采集仙芝": 1},
        )
        self.assertEqual(
            {dependency["evidence"][0]["raw"].strip() for dependency in dependencies.values()},
            {
                "If($天香毛囊 != 1)",
                "If($断龙之石 != 2)",
                "If($采集仙芝 != 2)",
            },
        )
        providers = {
            provider["npc_name"]: provider
            for provider in task["dialogue_candidates"]
        }
        self.assertIn("乩童", providers)
        child_spawner = next(
            link for link in providers["乩童"]["task_script_links"]
            if link["target_script"] == "\\Task\\主线任务\\十方之墓.txt"
        )
        self.assertEqual(child_spawner["task_guards"], [])
        self.assertEqual(
            [(write["value"], write["raw"].strip())
             for write in child_spawner["task_variable_writes"]],
            [(2, "SetTaskVar($十方之墓,2)")],
        )
        final_spawner = next(
            link for link in providers["妙善"]["task_script_links"]
            if link["target_script"] == "\\Task\\主线任务\\十方之墓.txt"
        )
        self.assertEqual(
            [(guard["value"], guard["raw"]) for guard in final_spawner["task_guards"]],
            [(2, "If($十方之墓 == 2)")],
        )

    def test_padded_qinghuo_filename_uses_the_executable_script_identity(self):
        ids = {task["id"] for task in self.catalogue["tasks"]}
        self.assertIn("青炔火玉", ids)
        self.assertNotIn("青炔火玉 ", ids)

    def test_qinghuo_automatic_starts_keep_the_source_actor_gender(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "青炔火玉")
        expected = {"太公佑": "male", "文清": "female"}
        for npc_name, actor_gender in expected.items():
            provider = next(
                candidate for candidate in task["dialogue_candidates"]
                if candidate["npc_name"] == npc_name
            )
            starts = [
                link for link in provider["task_script_links"]
                if link["starts_task"] is True
            ]
            self.assertTrue(starts)
            self.assertEqual({link["actor_gender"] for link in starts}, {actor_gender})
            non_starts = [
                link for link in provider["task_script_links"]
                if link["starts_task"] is False
            ]
            self.assertTrue(non_starts)
            self.assertEqual({link["actor_gender"] for link in non_starts}, {None})

    def test_golden_box_recovery_is_an_executable_source_provider(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "黄金玲珑")
        provider = next(
            candidate for candidate in task["dialogue_candidates"]
            if candidate["npc_name"] == "玲珑宝盒"
        )
        self.assertEqual(
            {key: provider[key] for key in ("map", "x", "y", "spawn_id")},
            {
                "map": "奇石洞",
                "x": 1184,
                "y": 17872,
                "spawn_id": "npc-spawn/source-task-actor/奇石洞/玲珑宝盒/001",
            },
        )
        commands = {link["command"] for link in provider["task_links"]}
        self.assertIn("If($黄金玲珑 == 2)", commands)
        script_commands = {
            link["command"] for link in provider["task_script_links"]
        }
        self.assertIn(
            'RunTask("\\task\\主线任务\\玲珑宝盒之怪.txt")',
            script_commands,
        )

    def test_two_real_character_runs_cover_both_exclusive_lanes(self):
        tasks = self.catalogue["tasks"]
        shared = {task["id"] for task in tasks if task["lane"] == "shared"}
        immortal = shared | {task["id"] for task in tasks if task["lane"] == "immortal"}
        demon = shared | {task["id"] for task in tasks if task["lane"] == "demon"}
        self.assertEqual(len(immortal), 55)
        self.assertEqual(len(demon), 55)
        self.assertEqual(len(immortal | demon), 70)
        self.assertEqual(immortal & demon, shared)

    def test_wash_heart_records_all_source_newbie_task_gates(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "洗心先贤")
        prerequisites = {
            entry["id"]: entry["completion_steps"] for entry in task["prerequisite_tasks"]
        }
        self.assertEqual(
            prerequisites,
            {
                "【启缘篇】东施借镜": 2,
                "【启缘篇】失而复得": 1,
                "【启缘篇】情定终生": 3,
                "【启缘篇】手足情深": 2,
                "【启缘篇】搜集羊毛": 1,
                "【启缘篇】救死扶伤": 1,
                "【启缘篇】消灭害虫": 2,
                "【启缘篇】清除隐患": 1,
                "【启缘篇】红蚂蚁粉": 1,
                "【启缘篇】行侠仗义": 3,
                "【启缘篇】送桂花糕": 2,
            },
        )
        self.assertTrue(all(entry["evidence"] for entry in task["prerequisite_tasks"]))
        red_ant = next(
            entry for entry in task["prerequisite_tasks"]
            if entry["id"] == "【启缘篇】红蚂蚁粉"
        )
        provider = red_ant["provider_candidates"][0]
        self.assertEqual({key: provider[key] for key in (
            "ordinal", "npc_name", "map", "x", "y", "spawn_id",
            "population_source", "dialogue_source",
        )}, {
            "ordinal": 0,
            "npc_name": "冯老伯",
            "map": "杭州城",
            "x": 11040,
            "y": 12592,
            "spawn_id": "npc-spawn/华东/杭州城/043",
            "population_source": "data/monsters/by_map.json",
            "dialogue_source": "data/dialogues/maps/杭州城/冯老伯.json",
        })
        self.assertEqual(provider["task_offers"], [{
            "task_id": "【启缘篇】红蚂蚁粉",
            "accept_choice_index": 0,
            "accept_choice_text": "好,我这就去帮你找.",
            "reject_choice_index": 1,
            "choice_node_id": "Main_10",
            "grant_node_id": "Main_15",
            "evidence": {
                "dialogue_source": "data/dialogues/maps/杭州城/冯老伯.json",
                "grant_command": "AddTaskLog(\"【启缘篇】红蚂蚁粉\")",
                "grant_response_text": "好,我去去就来!",
            },
        }])

    def test_wash_heart_discovery_only_marks_real_source_offer_npcs(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "洗心先贤")
        east_shi = next(
            entry for entry in task["prerequisite_tasks"]
            if entry["id"] == "【启缘篇】东施借镜"
        )
        offers = {
            provider["npc_name"]: [offer["task_id"] for offer in provider["task_offers"]]
            for provider in east_shi["provider_candidates"]
        }
        self.assertEqual(offers["东施"], ["【启缘篇】东施借镜"])
        self.assertEqual(offers["颜碧玉"], [])

    def test_wash_heart_turn_in_is_recovered_from_original_dialogue(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "洗心先贤")
        shiwuzun = [
            candidate for candidate in task["dialogue_candidates"]
            if candidate["npc_name"] == "释武尊" and candidate["map"] == "杭州城"
        ]
        self.assertEqual(len(shiwuzun), 1)
        commands = {link["command"] for link in shiwuzun[0]["task_links"]}
        self.assertIn('AddTaskLog("洗心先贤")', commands)
        self.assertTrue(any('SetTaskVar($洗心先贤,3)' == command for command in commands))

    def test_liu_uncle_progression_choice_is_recovered_from_original_dialogue(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "柳家大院")
        provider = next(
            candidate for candidate in task["dialogue_candidates"]
            if candidate["npc_name"] == "柳叔"
        )
        choices = provider["task_progression_choices"]
        clear_wine = next(choice for choice in choices if choice["choice_node_id"] == "Main_15")
        self.assertEqual(clear_wine["choice_index"], 0)
        self.assertEqual(clear_wine["choice_text"], "好，没问题!")
        self.assertEqual(
            clear_wine["evidence"]["transition_command"],
            "SetTaskVar($柳家大院,2)",
        )

    def test_demon_seed_offer_follows_the_original_run_task_edge(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "魔种初踪")
        provider = next(
            candidate for candidate in task["dialogue_candidates"]
            if candidate["npc_name"] == "马致远"
        )
        self.assertIn(
            'RunTask("\\Task\\主线任务\\给原界珠.txt")',
            {link["command"] for link in provider["task_links"]},
        )
        self.assertEqual(provider["task_offers"], [{
            "task_id": "魔种初踪",
            "accept_choice_index": 0,
            "accept_choice_text": "好的，我马上去",
            "reject_choice_index": 1,
            "choice_node_id": "Main_88",
            "grant_node_id": "Main_100",
            "evidence": {
                "dialogue_source": "data/dialogues/maps/杭州城/马致远.json",
                "grant_command": 'RunTask("\\Task\\主线任务\\给原界珠.txt")',
                "grant_response_text": "那我就去了!",
            },
        }])

    def test_liu_ghost_is_derived_from_the_compiled_reward_gate(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "柳家大院")
        self.assertEqual(task["steps"][1]["requirements"], [{
            "name": "鬼魂",
            "required": 1,
            "progress_resolution": "compiled-scripted-kill-counter",
        }])

    def test_painted_boat_recovers_omitted_stage_npcs_from_source_evidence(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "杭州画舫")
        self.assertEqual(
            [(provider["npc_name"], provider["map"]) for provider in task["steps"][0]["npc_candidates"]],
            [("小青", "杭州城")],
        )
        self.assertEqual(
            [(provider["npc_name"], provider["map"]) for provider in task["steps"][1]["npc_candidates"]],
            [("柳管家", "桃花岛")],
        )
        self.assertEqual(
            {(provider["npc_name"], provider["map"]) for provider in task["steps"][2]["npc_candidates"]},
            {("柳慕年", "桃花岛"), ("柳管家", "桃花岛")},
        )
        manager = next(
            provider for provider in task["dialogue_candidates"]
            if provider["npc_name"] == "柳管家" and provider["map"] == "桃花岛"
        )
        self.assertIn(
            'RunTask("\\Task\\主线任务\\杭州画舫奖励.txt")',
            {link["command"] for link in manager["task_links"]},
        )

    def test_lingyin_final_step_prefers_executable_huiqing_reward_link(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "灵隐妖僧")
        self.assertEqual(task["prerequisite_tasks"], [])
        providers = task["steps"][2]["npc_candidates"]
        self.assertEqual(
            [(provider["npc_name"], provider["map"]) for provider in providers],
            [("慧清", "杭州城")],
        )
        self.assertIn(
            'RunTask("\\Task\\主线任务\\灵隐妖僧奖励.txt")',
            {link["command"] for link in providers[0]["task_links"]},
        )

    def test_huiming_choices_never_leak_across_original_procedures(self):
        wind = next(task for task in self.catalogue["tasks"] if task["id"] == "风波无定")
        south = next(task for task in self.catalogue["tasks"] if task["id"] == "南湘之戒")
        wind_huiming = next(
            provider for provider in wind["dialogue_candidates"]
            if provider["npc_name"] == "慧明方丈"
        )
        south_huiming = next(
            provider for provider in south["dialogue_candidates"]
            if provider["npc_name"] == "慧明方丈"
        )
        self.assertEqual(
            [(offer["task_id"], offer["choice_node_id"])
             for offer in wind_huiming["task_offers"]],
            [("风波无定", "A_4")],
        )
        self.assertEqual(south_huiming["task_offers"], [])
        self.assertEqual(south_huiming["task_progression_choices"], [])
        self.assertIn(
            'AddTaskLog("南湘之戒")',
            {link["command"] for link in south_huiming["task_links"]},
        )

    def test_benevolent_calamity_recovers_color_tagged_source_npcs_and_maps(self):
        task = next(task for task in self.catalogue["tasks"] if task["id"] == "仁心之祸")
        self.assertEqual([
            [(provider["npc_name"], provider["map"]) for provider in step["npc_candidates"]]
            for step in task["steps"]
        ], [
            [("元元师太", "太湖")],
            [("红叶居士", "武夷山")],
            [("文丑丑", "武夷山秘道")],
        ])
        self.assertTrue(all(
            provider["narrative_npc_evidence"]["match_policy"]
                == "full-source-npc-name-and-mentioned-map"
            for step in task["steps"]
            for provider in step["npc_candidates"]
        ))
        self.assertEqual([
            (dependency["id"], dependency["required_parent_step"])
            for dependency in task["prerequisite_tasks"]
        ], [
            ("元元师太", 0),
            ("红叶剑客", 1),
            ("奇人丑丑", 2),
        ])


if __name__ == "__main__":
    unittest.main()
