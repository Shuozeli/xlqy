"""The boss list takes its quest evidence from the quest the text belongs to."""

import csv
import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "server/tools/generate_boss_candidates.py"

spec = importlib.util.spec_from_file_location("generate_boss_candidates", SCRIPT)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def test_the_boss_list_is_the_output_of_its_script(tmp_path):
    # Arrange
    again = tmp_path / "boss_candidates.tsv"

    # Act
    module.write_tsv(again, module.build_candidates())

    # Assert
    assert again.read_bytes() == module.DEFAULT_TSV.read_bytes()


def test_a_named_quest_asks_for_the_monster_it_is_listed_with():
    # Arrange
    quests = json.loads((ROOT / "data/tasks/task_presentation.json").read_text(encoding="utf-8"))
    texts = {
        quest["id"].strip(): " ".join(
            step["requirement_text"] + step["description"] for step in quest["steps"]
        )
        for quest in quests["tasks"]
    }
    enemies = {row["name"] for row in csv.DictReader(module.DEFAULT_TSV.open(), delimiter="\t")}

    # Act
    evidence = module.collect_quest_fight_evidence(quests, enemies)

    # Assert
    assert evidence
    for enemy, names in evidence.items():
        assert all(enemy in texts[name] for name in names)
