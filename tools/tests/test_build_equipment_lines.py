"""uv run --with pytest python -m pytest -q tools/tests/test_build_equipment_lines.py"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import build_equipment_lines as tool  # noqa: E402


def item(name: str, level: int, order: int, slot: str = "weapon", slot_id: int = 6,
         profession: int = 1, gender: int = 1) -> dict:
    return {
        "id": f"item/{order}",
        "name": name,
        "source_order": order,
        "kind": {"name": slot, "equip_slot": slot_id, "equipment": True},
        "requirements": {"level": level, "profession": profession, "gender": gender},
        "stats": {"attack": [level] * 6, "defend": [level] * 6, "accuracy": 1, "dodge": 1,
                  "life": 1, "thew": 1, "mana": 1, "durability_max": 1},
    }


def excluded_placeholders() -> list[dict]:
    # Every exclusion must name real equipment; park them in an unused group.
    return [item(name, 200, 10_000 + index, "ring", 2, 9, 9) for index, name in enumerate(tool.EXCLUDED)]


def full_line(prefix: str, order: int) -> list[dict]:
    return [item(f"{prefix}{tier}", tier, order + tier) for tier in range(0, 101, 10)]


def named(entries: list[dict]) -> dict[str, dict]:
    return {entry["name"]: entry for entry in entries}


@pytest.fixture(scope="module")
def production() -> dict:
    return tool.load_json(tool.OUTPUT)


def test_production_declaration_is_current():
    # Arrange
    argv = ["--check"]

    # Act
    status = tool.main(argv)

    # Assert
    assert status == 0


def test_production_costs_have_the_decided_gem_counts_and_no_ninety_row(production):
    # Arrange
    expected = [(0, 1), (10, 1), (20, 2), (30, 3), (40, 4), (50, 4), (60, 5), (70, 10), (80, 15)]

    # Act
    counts = sorted({(row["tier"], row["count"]) for row in production["costs"]})
    gems = {row["class"]: row["gem"] for row in production["costs"]}

    # Assert
    assert counts == expected
    assert gems == {"凡": "破碎升级宝石", "法": "普通升级宝石", "宝": "精致升级宝石",
                    "仙": "无瑕升级宝石", "神": "完美升级宝石"}


def test_production_main_lines_cover_every_tier_and_are_the_only_upgradable_lines(production):
    # Arrange
    lines = production["lines"]

    # Act
    upgradable = [line for line in lines if line["upgradable"]]

    # Assert
    assert len(upgradable) == 34
    assert all(line["id"].endswith("/main") for line in upgradable)
    assert all([member["tier"] for member in line["members"]] == list(range(0, 101, 10))
               for line in upgradable)


def test_production_exclusions_are_their_own_non_upgradable_lines(production):
    # Arrange
    by_id = {line["id"]: line for line in production["lines"]}

    # Act
    tian = by_id["weapon/释/男/天霜冥刃"]
    junzi = by_id["ring/通用/男/君子钻戒"]

    # Assert
    assert [member["name"] for member in tian["members"]] == ["天霜冥刃"]
    assert [member["name"] for member in junzi["members"]] == tool.SERIES["君子钻戒"]
    assert [member["tier"] for member in junzi["members"]] == [20, 30, 40, 50, 60, 70]
    assert not tian["upgradable"] and not junzi["upgradable"]
    assert {"佳偶天成", "荣誉之戒", "赐福香囊", "启缘之戒"} <= {
        member["name"] for line in production["lines"] if not line["upgradable"]
        for member in line["members"]}


def test_production_ring_main_line_chains_from_level_eight(production):
    # Arrange
    male = ["乌金戒指", "玛瑙戒指", "耀光戒指", "护身戒指", "狼牙戒指", "佛光戒指", "寒珠戒指", "蓝钻戒指"]

    # Act
    line = next(line for line in production["lines"] if line["id"] == "ring/通用/男/main")

    # Assert
    assert [member["name"] for member in line["members"]][:len(male)] == male


def test_production_lint_exceptions_are_the_four_source_shoe_dips(production):
    # Arrange
    expected = {("豹纹靴", "羞月靴", "thew"), ("急速靴", "无影靴", "thew"),
                ("无尘靴", "七宝靴", "life"), ("紫玉连珠靴", "金绣革履", "life")}

    # Act
    exceptions = {(row["from"], row["to"], row["stat"]) for row in production["lint_exceptions"]}

    # Assert
    assert exceptions == expected


def test_derive_maps_one_main_item_per_tier_ten_levels_up():
    # Arrange
    items = named(full_line("甲", 1) + excluded_placeholders())

    # Act
    tiers = tool.derive(items)

    # Assert
    assert tiers[70] == [("甲70", "甲80")]
    assert tiers[80] == [("甲80", "甲90")]
    assert 90 not in tiers


def test_main_lines_refuse_two_main_items_in_one_tier():
    # Arrange
    items = named(full_line("甲", 1) + [item("丁", 10, 500)] + excluded_placeholders())

    # Act / Assert
    with pytest.raises(tool.DeclarationError, match="ambiguous"):
        tool.main_lines(items)


def test_main_lines_refuse_a_line_that_stops_before_ninety():
    # Arrange
    items = named([item(f"甲{tier}", tier, tier) for tier in range(0, 50, 10)] + excluded_placeholders())

    # Act / Assert
    with pytest.raises(tool.DeclarationError, match="0 … 90"):
        tool.main_lines(items)


def test_main_lines_refuse_a_successor_that_is_not_exactly_ten_levels_up():
    # Arrange
    entries = full_line("甲", 1)
    entries[1]["requirements"]["level"] = 12
    items = named(entries + excluded_placeholders())

    # Act / Assert
    with pytest.raises(tool.DeclarationError, match="ten levels"):
        tool.main_lines(items)


def test_line_refuses_mixed_genders():
    # Arrange
    members = [item("甲", 0, 1), item("乙", 10, 2, gender=2)]

    # Act / Assert
    with pytest.raises(tool.DeclarationError, match="mixes"):
        tool.line("weapon/释/男/main", members, True)


def test_lint_reports_a_decreasing_stat():
    # Arrange
    members = [item("甲", 0, 1), item("乙", 10, 2)]
    members[1]["stats"]["life"] = 0

    # Act
    dips = tool.lint_dips([members])

    # Assert
    assert dips == [{"from": "甲", "to": "乙", "stat": "life"}]


def test_build_refuses_a_rule_that_does_not_reproduce_the_source_scripts():
    # Arrange
    catalogue = tool.load_json(tool.CATALOGUE)
    task_ir = tool.load_task_ir(tool.TASK_IR)
    script = next(s for s in task_ir["server_scripts"] if s["id"] == "task\\活动\\60级凡.txt")
    set_name = next(i for i in script["instructions"] if i.get("host_name") == "SetItemName")
    set_name["arguments"][0]["value"] = "金鳞刀"

    # Act / Assert
    with pytest.raises(tool.DeclarationError, match="differs|reproduce"):
        tool.build(catalogue, task_ir)


def test_production_rule_reproduces_all_102_original_mappings():
    # Arrange
    items = tool.equipment(tool.load_json(tool.CATALOGUE))
    task_ir = tool.load_task_ir(tool.TASK_IR)

    # Act
    reproduced = tool.assert_reproduces_source(items, task_ir)

    # Assert
    assert reproduced == 102


def test_render_is_stable_json():
    # Arrange
    declaration = {"format": tool.FORMAT, "schema_version": 1, "lines": []}

    # Act
    text = tool.render(declaration)

    # Assert
    assert json.loads(text) == declaration
    assert text.endswith("\n")
