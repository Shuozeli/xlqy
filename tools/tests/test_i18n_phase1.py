"""Tests for the Phase 1 i18n tools: the domain translation pipeline (without
network), the literal wrappers, the layout budgets and the shell tables.

    uv run --with pytest pytest tools/tests/test_i18n_phase1.py
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "i18n"))
sys.path.insert(0, str(ROOT / "tools" / "i18n" / "llm"))

import export_shell_tables  # noqa: E402
import layout_budgets  # noqa: E402
import translate_domain  # noqa: E402
import wrap_literals  # noqa: E402
import wrap_web_literals  # noqa: E402


def unit(source):
    u = {"source": source, "context": {"where": ["client/src/x.rs:1"]}, "terms": [], "max_px": None}
    u["protected"], u["toks"], u["lead"], u["trail"] = translate_domain.protect(source)
    return u


def test_protect_replaces_tokens_and_keeps_outer_whitespace():
    # Arrange
    source = "\n你被『{}』杀死了<BR>%s "

    # Act
    protected, toks, lead, trail = translate_domain.protect(source)

    # Assert
    assert protected == "你被『⟦0⟧』杀死了⟦1⟧⟦2⟧"
    assert toks == ["{}", "<BR>", "%s"]
    assert (lead, trail) == ("\n", " ")


def test_validate_restores_tokens_in_any_order():
    # Arrange
    u = unit("『{name}』获得{count}个")

    # Act
    target, error, _ = translate_domain.validate(u, '⟦1⟧ received by "⟦0⟧"', u["toks"])

    # Assert
    assert error is None
    assert target == '{count} received by "{name}"'


def test_validate_rejects_missing_tokens_and_non_ascii():
    # Arrange
    u = unit("等级{}")

    # Act
    _, missing, _ = translate_domain.validate(u, "Level", u["toks"])
    _, accented, _ = translate_domain.validate(u, "Niveau ⟦0⟧ é", u["toks"])

    # Assert
    assert "exactly once" in missing
    assert "non-ASCII" in accented


def test_validate_enforces_the_width_budget():
    # Arrange
    u = unit("背包")
    u["max_px"] = 24

    # Act
    _, error, _ = translate_domain.validate(u, "Inventory", u["toks"])

    # Assert
    assert error.startswith("too wide")


def test_glossary_terms_prefer_the_longest_match():
    # Arrange
    ordered = [("金创药", "Wound Salve"), ("金创", "Gold Wound")]

    # Act
    found = translate_domain.terms_in("使用金创药", ordered)

    # Assert
    assert found == [("金创药", "Wound Salve")]


def test_adjacent_placeholders_are_detected():
    # Arrange
    texts = ["交易给{}：{subject}{n}", "第{}名"]

    # Act
    flags = [translate_domain.adjacent_captures(t) for t in texts]

    # Assert
    assert flags == [True, False]


def test_rust_wrapper_skips_compared_and_const_literals():
    # Arrange
    src = 'const A: &str = "确定";\nfn f(x: &str) -> bool { x == "取消" }\nfn g() -> &str { "背包" }\n'

    # Act
    kinds = []
    for start, body, _raw, _wrapped in wrap_literals.rust_literals(src):
        end = wrap_literals.literal_end(src, start, False)
        kinds.append((body, wrap_literals.classify(src, start, end)))

    # Assert
    assert kinds[0] == ("确定", "const/static")
    assert kinds[1][1].startswith("identity")
    assert kinds[2] == ("背包", "wrap")


def test_rust_wrapper_turns_format_into_tr():
    # Arrange
    src = 'fn f(n: u32) -> String { format!("第{}名", n) }\n'
    start = src.index('"')

    # Act
    kind = wrap_literals.classify(src, start, wrap_literals.literal_end(src, start, False))

    # Assert
    assert kind == "format"


def test_web_jsx_text_with_expressions_becomes_tf():
    # Arrange
    text = "本周活跃 {welfare.weekPoints}"

    # Act
    replacement = wrap_web_literals.jsx_text_edit(text)

    # Assert
    assert replacement == "{tf('本周活跃 ${welfare.weekPoints}', [welfare.weekPoints])}"


def test_web_template_with_quoted_expression_is_left_alone():
    # Arrange
    body = "${map}${kind === 1 ? '采集' : '击败'}"

    # Act
    parts = wrap_web_literals.template_parts(body)

    # Assert
    assert parts is None


def test_layout_width_uses_song12_cells():
    # Arrange
    texts = ["背包", "Inventory", "Lv {}"]

    # Act
    widths = [layout_budgets.text_px(t) for t in texts]

    # Assert
    assert widths == [24, 54, 18 + 24]


def test_shell_tables_are_current():
    # Arrange
    pairs = export_shell_tables.load_pairs()

    # Act
    stale = [rel for rel, kind in export_shell_tables.OUTPUTS.items()
             if (ROOT / rel).read_text(encoding="utf-8") != export_shell_tables.render_file(kind, pairs)]

    # Assert
    assert stale == []
