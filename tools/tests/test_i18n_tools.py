"""Tests for tools/i18n (inventory, code scan, coverage).

    uv run --with pytest pytest tools/tests/test_i18n_tools.py
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "i18n"))

import code_scan  # noqa: E402
import i18n_common  # noqa: E402
import inventory  # noqa: E402
import status  # noqa: E402


def test_placeholders_match_the_rust_token_rules():
    # Arrange
    text = "<color=255,0,0>{name}</color>获得{}金币{{x}}，%s ${n}<BR>"

    # Act
    tokens = i18n_common.placeholders(text)

    # Assert
    assert tokens == ["<color=255,0,0>", "{name}", "</color>", "{}", "%s", "${n}", "<BR>"]


def test_sha256_matches_the_reference_digest():
    # Arrange
    text = "abc"

    # Act
    digest = i18n_common.sha256(text)

    # Assert
    assert digest == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"


def test_domain_units_deduplicate_and_keep_bounded_context():
    # Arrange
    domain = inventory.Domain("dialogue")

    # Act
    for index in range(5):
        domain.add("你好", f"file{index}", speaker="陈老汉")
    domain.add("hello", "ascii is not a unit")

    # Assert
    unit = domain.units["你好"]
    assert list(domain.units) == ["你好"]
    assert unit["context"]["occurrences"] == 5
    assert len(unit["context"]["where"]) == inventory.MAX_CONTEXT
    assert unit["context"]["speakers"] == ["陈老汉"]
    assert unit["source_sha256"] == i18n_common.sha256("你好")


def test_stable_id_keys_keep_the_source_separately():
    # Arrange
    domain = inventory.Domain("items.description")

    # Act
    domain.add("止血疗伤", "catalogue", key="item:金创药")

    # Assert
    assert domain.units["item:金创药"]["source"] == "止血疗伤"


def test_a_script_text_with_line_breaks_is_the_text_the_page_looks_up(tmp_path):
    # Arrange
    (tmp_path / "ui").mkdir()
    (tmp_path / "ui/main.js").write_text(r'say(TF("移动到\n${to}\n\"取消\"", [to]));', encoding="utf-8")

    # Act
    found = [literal.text for literal in code_scan.scan_script(tmp_path, ["ui"], (".js",))]

    # Assert
    assert found == ['移动到\n${to}\n"取消"']


def test_rust_scan_skips_comments_tests_and_reports_wrapping():
    # Arrange
    source = '''
fn a() -> &'static str { xlqy3_shared::tr!("体力不足") }
// "注释"
fn b() -> &'static str { "金创药" }
fn c() -> &'static str { r#"原始"# }
#[cfg(test)]
mod tests { fn t() { let _ = "测试"; } }
'''

    # Act
    found = [(body, wrapped) for _, body, _, wrapped in code_scan.rust_literals(source)]

    # Assert
    assert found == [("体力不足", True), ("金创药", False), ("原始", False)]


def test_rust_unescape_resolves_escapes():
    # Arrange
    body = r"第一行\n“引号”\u{4e2d}"

    # Act
    text = code_scan.rust_unescape(body)

    # Assert
    assert text == "第一行\n“引号”中"


def test_coverage_counts_translated_stale_orphan_and_missing():
    # Arrange
    units = {"a": "h1", "b": "h2", "c": "h3"}
    entries = {"a": "h1", "b": "old", "gone": "h9"}

    # Act
    row = status.coverage(units, entries)

    # Assert
    assert row == {"units": 3, "translated": 1, "stale": 1, "orphan": 1, "missing": 1}


def test_units_json_is_valid_and_one_unit_per_line(tmp_path):
    # Arrange
    path = tmp_path / "units.misc.json"
    units = [{"key": "甲", "source": "甲"}, {"key": "乙", "source": "乙"}]

    # Act
    i18n_common.write_units_json(path, {"schema_version": 1, "domain": "misc"}, units)

    # Assert
    text = path.read_text(encoding="utf-8")
    assert json.loads(text)["units"] == units
    assert len(text.splitlines()) == 4
