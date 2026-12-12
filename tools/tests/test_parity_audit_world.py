import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "parity_audit"))

from world import (
    KNOWN_DEVIATIONS,
    atoi,
    extension_icon_deviations,
    drop_tables,
    expected_npc_stats,
    maplist_counts,
    parse_ini,
    parse_trap_script,
    shop_list,
    str_to_int_def,
    task_drop_tables,
)


def test_repeated_sections_merge_and_first_key_wins():
    # Arrange
    text = "[红蝴蝶]\r\n谪仙露=100\r\n[蓝蝴蝶]\r\n花粉=5\r\n[红蝴蝶]\r\n谪仙露=7\r\n"

    # Act
    sections = parse_ini(text)

    # Assert
    assert list(sections) == ["红蝴蝶", "蓝蝴蝶"]
    assert [(k.name, k.value) for k in sections["红蝴蝶"].keys] == [
        ("谪仙露", "100"),
        ("谪仙露", "7"),
    ]
    assert sections["红蝴蝶"].get_int("谪仙露", 0) == 100


def test_indented_empty_and_keyless_lines_are_ignored():
    # Arrange
    text = "[山鸡]\n 等级=9\n生命=\n注释行\n等级=3\n"

    # Act
    sec = parse_ini(text)["山鸡"]

    # Assert
    assert [(k.name, k.value) for k in sec.keys] == [("等级", "3")]


def test_atoi_and_str_to_int_def_follow_c_and_borland_rules():
    # Arrange
    values = ["12abc", "$", " 7", "x"]

    # Act
    atoi_results = [atoi(v) for v in values]
    strtoint_results = [str_to_int_def(v, 100) for v in values]

    # Assert
    assert atoi_results == [12, 0, 7, 0]
    assert strtoint_results == [100, 100, 7, 100]


def test_maplist_counts_skip_rows_without_npclist_section():
    # Arrange
    maplist = parse_ini("[杭州城]\n红蝴蝶=3\n红蝴蝶=2\n幽灵=4\n山鸡=abc\n")
    npclist = parse_ini("[红蝴蝶]\n等级=1\n[山鸡]\n等级=2\n")

    # Act
    counts, skipped = maplist_counts(maplist, npclist)

    # Assert
    assert counts == {("杭州城", "红蝴蝶"): 5, ("杭州城", "山鸡"): 1}
    assert skipped == ["杭州城/幽灵"]


def test_npc_stats_apply_get_npc_data_defaults_and_respawn_floor():
    # Arrange
    sec = parse_ini("[树妖王]\n等级=40\n类别=2\n复活时间=30\n攻击时间=1\n")["树妖王"]

    # Act
    stats = expected_npc_stats(sec)

    # Assert
    assert stats["level"] == 40
    assert stats["speed"] == 2
    assert stats["attack_interval_secs"] == 2
    assert stats["magic_interval_secs"] == 2
    assert stats["min_drop_count"] == 1 and stats["max_drop_count"] == 1
    assert stats["source_respawn_secs"] == 30
    assert stats["effective_respawn_secs"] == 7200


def test_drop_denominator_defaults_to_100_for_non_integers():
    # Arrange
    drops = parse_ini("[红蝴蝶]\n谪仙露=19\n花粉=x\n")

    # Act
    tables = drop_tables(drops)

    # Assert
    assert tables == {"红蝴蝶": [("谪仙露", 19), ("花粉", 100)]}


def test_task_drop_rows_need_task_item_and_ratio():
    # Arrange
    tasks = parse_ini("[螳螂]\n1=治伤白药,螳螂卵,2\n2=缺少概率\n3=杭州画舫,年画,\n")

    # Act
    tables = task_drop_tables(tasks)

    # Assert
    assert tables == {"螳螂": [("治伤白药", "螳螂卵", 2), ("杭州画舫", "年画", 100)]}


def test_shop_list_reads_numbered_sections_and_repairs_double_decoding():
    # Arrange
    plain = "[1]\n名称=棉线\nX=7\n[2]\n名称=丝线\n[4]\n名称=跳过\n"
    double = "[1]\n名称=生肉\n".encode().decode("gbk")

    # Act
    plain_names = shop_list(plain)
    double_names = shop_list(double)

    # Assert
    assert plain_names == ["棉线", "丝线"]
    assert double_names == ["生肉"]


def test_trap_script_extracts_destination_and_guards():
    # Arrange
    text = (
        "Proc Main\nGetClassLevel($cl)\nIf($cl << 5)\nReturn\nEndIf\n"
        "GetGold($Gold)\nIf($Gold<<200)\nReturn\nEndIf\n"
        'LoadMap("\\map\\华北\\泰山.map");\nStand(25248,18960,5);\nEndProc'
    )

    # Act
    script = parse_trap_script(text)

    # Assert
    assert script.destination == ("泰山", 25248, 18960)
    assert script.min_class == 5
    assert script.gold == 200


def test_extension_icon_overrides_are_reported_and_allowlisted():
    # Arrange
    root = Path(__file__).resolve().parents[2]
    extensions = json.loads(
        (root / "data/items/extension_items.json").read_text(encoding="utf-8")
    )["items"]

    # Act
    found = extension_icon_deviations(extensions)

    # Assert
    assert [mid for mid, _ in found] == [
        "extension-icon:灵泉露",
        "extension-icon:兽魂石",
    ]
    assert all(mid in KNOWN_DEVIATIONS for mid, _ in found)
