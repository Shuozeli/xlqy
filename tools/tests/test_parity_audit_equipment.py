import importlib.util
import struct
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "parity_audit" / "equipment.py"
SPEC = importlib.util.spec_from_file_location("parity_audit_equipment", MODULE_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)

SAMPLE = """[暗龙冠]
类型=0
装备=1
等级=2
职业=2
性别=1
价格=48
攻击=10
法防=71
耐久=120
伤害=2400
单位伤害=480
时间=0
出售=1

[暗龙冠]
类型=0
价格=999

[回春丹]
类型=11
生命=300
"""


def test_source_int_matches_c_atoi_semantics():
    # Arrange
    cases = [(None, 7), ("12", 0), (" -3x", 0), ("abc", 0), ("+5", 0)]

    # Act
    values = [MODULE.source_int(text, default) for text, default in cases]

    # Assert
    assert values == [7, 12, -3, 0, 5]


def test_first_duplicate_section_wins_like_read_item_list():
    # Arrange
    text = SAMPLE

    # Act
    items = MODULE.source_items(text)

    # Assert
    assert items["暗龙冠"].values["price"] == 48
    assert items["暗龙冠"].line == 1


def test_missing_keys_take_read_item_list_defaults():
    # Arrange
    text = SAMPLE

    # Act
    pill = MODULE.source_items(text)["回春丹"].values

    # Assert
    assert (pill["kind"], pill["life"], pill["duration"], pill["price"]) == (
        11,
        300,
        10,
        0,
    )


def test_zero_duration_is_clamped_to_one():
    # Arrange
    text = SAMPLE

    # Act
    hat = MODULE.source_items(text)["暗龙冠"].values

    # Assert
    assert hat["duration"] == 1


def test_diff_reports_only_equipment_field_mismatches():
    # Arrange
    source = MODULE.source_items(SAMPLE)
    ours = {name: dict(item.values) for name, item in source.items()}
    ours["暗龙冠"]["durability_max"] = 100
    ours["回春丹"]["life"] = 1

    # Act
    mismatches = MODULE.diff_items(source, ours)

    # Assert
    assert [(m.name, m.field, m.original, m.ours) for m in mismatches] == [
        ("暗龙冠", "durability_max", 120, 100)
    ]


def test_diff_reports_missing_equipment_item():
    # Arrange
    source = MODULE.source_items(SAMPLE)

    # Act
    mismatches = MODULE.diff_items(source, {})

    # Assert
    assert [(m.name, m.field) for m in mismatches] == [("暗龙冠", "<missing>")]


def test_known_deviation_is_recognised(monkeypatch):
    # Arrange
    monkeypatch.setitem(MODULE.KNOWN_DEVIATIONS, ("暗龙冠", "price"), "test reason")
    mismatch = MODULE.Mismatch("暗龙冠", 1, "price", 48, 50)

    # Act
    reason = mismatch.known_reason()

    # Assert
    assert reason == "test reason"


def test_flatbuffer_table_reads_scalar_field():
    # Arrange: [vtable: size 6, table size 8, field0 at +4][pad][table: soffset, int]
    vtable = struct.pack("<HHH", 6, 8, 4) + b"\0\0"
    table_at = len(vtable)
    data = vtable + struct.pack("<ii", table_at - 0, 4242)

    # Act
    value = MODULE.Table(data, table_at).scalar(0, "i")

    # Assert
    assert value == 4242


def test_flatbuffer_absent_field_uses_default():
    # Arrange: vtable declares no field slots.
    vtable = struct.pack("<HH", 4, 4)
    data = vtable + struct.pack("<i", len(vtable))

    # Act
    value = MODULE.Table(data, len(vtable)).scalar(3, "i", default=-1)

    # Assert
    assert value == -1
