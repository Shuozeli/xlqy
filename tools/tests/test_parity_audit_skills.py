import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "parity_audit"))

from skills import atoi, compare_skill, known_reason, parse_original_ini

SAMPLE = (
    "[Init]\r\n"
    "名称=样例\r\n"
    "作用=3\r\n"
    "需要职业=2\r\n"
    "需要点数=10\r\n"
    "等级上限=1\r\n"
    "[0]\r\n"
    "需要等级=6\r\n"
    "  缩进=1\r\n"
    "空值=\r\n"
    "[1]\r\n"
    "需要等级=8\r\n"
    "法力消耗=12\r\n"
    "法力消耗=99\r\n"
    "间隔时间= 3\r\n"
    "[0]\r\n"
    "需要元神=5\r\n"
)


def declaration(**overrides):
    level = {
        "req_level": 8,
        "costs": {"mana": 12},
        "timing": {"cooldown": 3},
    }
    level.update(overrides)
    return {
        "name": "样例",
        "func": "3",
        "move_code": 0,
        "kind": 0,
        "target_code": "",
        "req_profession": "儒家",
        "max_level": 1,
        "damage_cap": 0,
        "attack_range": 64,
        "damage_hits": 1,
        "unlock": {"req_level": 6, "fight_point_cost": 0, "req_numen": 5},
        "levels": [level],
    }


def test_parser_keeps_first_key_and_drops_indented_and_empty_lines():
    # Arrange
    text = SAMPLE

    # Act
    sections = parse_original_ini(text)

    # Assert
    assert sections["1"]["法力消耗"] == "12"
    assert "  缩进" not in sections["0"] and "缩进" not in sections["0"]
    assert "空值" not in sections["0"]


def test_parser_merges_repeated_sections_into_the_first():
    # Arrange
    text = SAMPLE

    # Act
    sections = parse_original_ini(text)

    # Assert
    assert sections["0"] == {"需要等级": "6", "需要元神": "5"}


def test_atoi_matches_c_semantics():
    # Arrange
    values = [" 3", "-2x", "abc", "06", None]

    # Act
    parsed = [atoi(value) for value in values]

    # Assert
    assert parsed == [3, -2, 0, 6, 0]


def test_matching_declaration_has_no_mismatch():
    # Arrange
    sections = parse_original_ini(SAMPLE)

    # Act
    mismatches = compare_skill("样例/001", sections, declaration())

    # Assert
    assert mismatches == []


def test_init_fallback_for_unlock_points_is_reported():
    # Arrange: KsSkill::LoadFile reads 需要点数 from [0], never from [Init].
    sections = parse_original_ini(SAMPLE)
    ours = declaration()
    ours["unlock"]["fight_point_cost"] = 10

    # Act
    mismatches = compare_skill("样例/001", sections, ours)

    # Assert
    assert [(row.field, row.original, row.ours) for row in mismatches] == [
        ("[0].需要点数", 0, 10)
    ]


def test_per_level_cost_drift_is_reported():
    # Arrange
    sections = parse_original_ini(SAMPLE)

    # Act
    mismatches = compare_skill("样例/001", sections, declaration(costs={"mana": 99}))

    # Assert
    assert [(row.field, row.original, row.ours) for row in mismatches] == [
        ("[1].法力消耗", 12, 99)
    ]


def test_known_deviation_glob_matches_every_level():
    # Arrange
    sections = parse_original_ini(SAMPLE)
    rows = compare_skill("怪物/火欲轮华", sections, declaration(timing={"cooldown": 5}))

    # Act
    reasons = [known_reason(row) for row in rows]

    # Assert
    assert len(rows) == 1 and reasons[0] is not None
