import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "parity_audit"))

from crafting import (
    c_atoi,
    diff_decomposition,
    diff_gather_tables,
    diff_recipes,
    expected_decomposition,
    expected_gather_table,
    expected_recipe,
    parse_ini,
    str_to_int_def,
)


def test_repeated_section_merges_and_first_key_wins():
    # Arrange
    text = (
        "[止血散]\r\n材料1=止血草\r\n[金创药]\r\n等级=1\r\n[止血散]\r\n材料1=金创草\r\n"
    )

    # Act
    ini = parse_ini(text)

    # Assert
    assert list(ini.sections) == ["止血散", "金创药"]
    assert ini.get("止血散").get_str("材料1") == "止血草"


def test_indented_lines_and_empty_values_are_ignored():
    # Arrange
    text = "[A]\n 等级=5\n数量1=\n种类=2\n"

    # Act
    section = parse_ini(text).get("A")

    # Assert
    assert section.has("等级") is False
    assert section.has("数量1") is False
    assert section.get_int("种类", 1) == 2


def test_c_atoi_and_delphi_str_to_int_def():
    # Arrange
    values = (" 12abc", "x", "-3")

    # Act
    atoi = [c_atoi(value) for value in values]
    strtoint = [str_to_int_def(value, 100) for value in values]

    # Assert
    assert atoi == [12, 0, -3]
    assert strtoint == [100, 100, -3]


def test_recipe_reads_rows_one_through_kind_with_defaults():
    # Arrange
    section = parse_ini(
        "[益元丹]\n种类=3\n材料1=硝石\n数量1=4\n材料3=雄黄\n材料3=金牙石\n"
    ).get("益元丹")

    # Act
    recipe = expected_recipe(section)

    # Assert
    assert recipe == {"level": 0, "ingredients": [("硝石", 4), ("", 1), ("雄黄", 1)]}


def test_decomposition_without_kind_is_not_decomposable():
    # Arrange
    ini = parse_ini("[甲]\n材料1=铁矿石\n[乙]\n种类=1\n材料1=铁矿石\n机率1=500\n")

    # Act
    missing = expected_decomposition(ini.get("甲"))
    present = expected_decomposition(ini.get("乙"))

    # Assert
    assert missing is None
    assert present == [("铁矿石", 1, 500)]


def test_gather_table_keeps_level_row_in_walk_order():
    # Arrange
    section = parse_ini(
        "[初级矿藏]\n谪仙露=250\n等级=2\n铁矿石=9000\n孔雀石=bad\n"
    ).get("初级矿藏")

    # Act
    table = expected_gather_table(section)

    # Assert
    assert table["required_level"] == 2
    assert table["entries"] == [
        ("谪仙露", 250, False),
        ("等级", 2, True),
        ("铁矿石", 9000, False),
        ("孔雀石", 100, False),
    ]


def test_recipe_diff_reports_level_and_ingredient_mismatch():
    # Arrange
    ini = parse_ini("[止血散]\n等级=1\n种类=1\n材料1=止血草\n数量1=2\n")
    ours = [
        {
            "action": 7,
            "source_section": "止血散",
            "output": {"item_name": "止血散", "quantity": 1},
            "required_skill": "制药",
            "required_skill_level": 0,
            "ingredients": [{"item_name": "止血草", "quantity": 1}],
        }
    ]

    # Act
    categories = sorted(m.category for m in diff_recipes(7, ini, ours, {}))

    # Assert
    assert categories == ["recipe_ingredients", "recipe_level"]


def _decompose_rule(second_row_name: str) -> list[dict]:
    return [
        {
            "source_section": "青龙刀",
            "available": False,
            "outputs_in_roll_order": [
                {
                    "item_name": "铅矿石",
                    "quantity": 1,
                    "odds_out_of_10000": 1500,
                    "available": True,
                },
                {
                    "item_name": second_row_name,
                    "quantity": 1,
                    "odds_out_of_10000": 1,
                    "available": False,
                },
            ],
        }
    ]


def test_decomposition_diff_accepts_rule_disabled_only_by_empty_row():
    # Arrange: crafting.rs still rolls the named rows when only an empty row
    # is unavailable, like Decompose.
    ini = parse_ini("[青龙刀]\n种类=2\n材料1=铅矿石\n机率1=1500\n")
    ours = _decompose_rule("")

    # Act
    mismatches = diff_decomposition(ini, ours, {})

    # Assert
    assert [m.category for m in mismatches] == []


def test_decomposition_diff_flags_rule_disabled_by_named_row():
    # Arrange
    ini = parse_ini("[青龙刀]\n种类=2\n材料1=铅矿石\n机率1=1500\n")
    ours = _decompose_rule("不存在的材料")

    # Act
    mismatches = diff_decomposition(ini, ours, {})

    # Assert
    assert "decompose_rule_disabled" in [m.category for m in mismatches]


def test_gather_diff_detects_reordered_rows():
    # Arrange
    ini = parse_ini("[野兔]\n谪仙露=250\n等级=0\n兔毛=9000\n")
    ours = [
        {
            "name": "野兔",
            "required_level": 0,
            "entries": [
                {"name": "兔毛", "value": 9000, "is_level": False},
                {"name": "谪仙露", "value": 250, "is_level": False},
                {"name": "等级", "value": 0, "is_level": True},
            ],
        }
    ]

    # Act
    mismatches = diff_gather_tables("peel", ini, ours)

    # Assert
    assert [m.category for m in mismatches] == ["gather_entries"]
