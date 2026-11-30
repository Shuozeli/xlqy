//! Phase 1: the `tr!` macro, templates and English client wording.

use super::*;

/// The first compiled `ui.client` English template (a source with
/// capturing placeholders), so tests do not depend on machine wording.
fn some_template() -> &'static CompiledEntry {
    ENTRIES
        .iter()
        .find(|e| {
            e.locale == "en"
                && e.domain == "ui.client"
                && text::tokens(e.source)
                    .iter()
                    .filter(|t| t.captures)
                    .count()
                    == 1
                && text::tokens(e.source).iter().all(|t| t.text(e.source) == "{}")
        })
        .expect("a ui.client template with one {} placeholder")
}

#[test]
fn tr_macro_is_the_literal_in_chinese() {
    // Arrange
    let level = 30;

    // Act
    let (plain, formatted, captured) = with_ui_locale(Locale::ZhCn, || {
        (
            crate::tr!("背包").to_owned(),
            crate::tr!("全区第{}名", level),
            crate::tr!(fmt "需要{level}级"),
        )
    });

    // Assert
    assert_eq!(plain, "背包");
    assert_eq!(formatted, "全区第30名");
    assert_eq!(captured, "需要30级");
}

#[test]
fn tr_macro_translates_plain_text_in_english() {
    // Arrange
    let locale = Locale::En;

    // Act
    let text = with_ui_locale(locale, || crate::tr!("背包").to_owned());

    // Assert
    assert_eq!(text, "Inventory");
}

#[test]
fn tr_macro_places_values_into_the_english_template() {
    // Arrange
    let entry = some_template();
    let chinese = entry.source.replacen("{}", "42", 1);

    // Act
    let english = with_ui_locale(Locale::En, || tr_format(ui_locale(), entry.source, chinese.clone()));

    // Assert
    assert_eq!(english, entry.target.replacen("{}", "42", 1));
    assert!(!text::contains_cjk(&english), "{english}");
}

#[test]
fn thread_locale_override_is_scoped() {
    // Arrange
    let before = ui_locale();

    // Act
    let inside = with_ui_locale(Locale::En, ui_locale);
    let after = ui_locale();

    // Assert
    assert_eq!(inside, Locale::En);
    assert_eq!(after, before);
}

#[test]
fn tr_template_fills_the_source_for_chinese() {
    // Arrange
    let source = "本周活跃 ${points}";

    // Act
    let text = tr_template(Locale::ZhCn, source, &["12"]);

    // Assert
    assert_eq!(text, "本周活跃 12");
}

#[test]
fn tr_template_falls_back_to_the_filled_source_without_entry() {
    // Arrange
    let source = "没有翻译的模板 ${x} 个";

    // Act
    let text = tr_template(Locale::En, source, &["3"]);

    // Assert
    assert_eq!(text, "没有翻译的模板 3 个");
}

#[test]
fn every_ui_entry_is_ascii_and_renders() {
    // Arrange
    let entries: Vec<&CompiledEntry> = ENTRIES.iter().filter(|e| e.locale == "en").collect();

    // Act
    let broken: Vec<&str> = entries
        .iter()
        .filter(|entry| {
            let values: Vec<String> = text::tokens(entry.source)
                .iter()
                .filter(|t| t.captures)
                .enumerate()
                .map(|(i, _)| format!("v{i}"))
                .collect();
            let refs: Vec<&str> = values.iter().map(String::as_str).collect();
            text::contains_cjk(entry.target)
                || text::render_template(entry.source, entry.target, &refs).is_none()
        })
        .map(|entry| entry.key)
        .collect();

    // Assert
    assert!(!entries.is_empty());
    assert!(broken.is_empty(), "{broken:?}");
}

#[test]
fn feedback_wording_is_english_for_english_sessions() {
    // Arrange
    let reason = "insufficient-gold";

    // Act
    let chinese = with_ui_locale(Locale::ZhCn, || crate::action_feedback::wording::message(reason));
    let english = with_ui_locale(Locale::En, || crate::action_feedback::wording::message(reason));

    // Assert
    assert_eq!(chinese, "金钱不足");
    assert_eq!(english, tr(Locale::En, "金钱不足"));
    assert!(!text::contains_cjk(&english), "{english}");
}

#[test]
fn english_server_sentences_pass_through_feedback_wording() {
    // Arrange: the server localized this reason at the send boundary.
    let reason = "Not enough stamina.";

    // Act
    let english = with_ui_locale(Locale::En, || crate::action_feedback::wording::message(reason));
    let chinese = with_ui_locale(Locale::ZhCn, || crate::action_feedback::wording::message(reason));

    // Assert
    assert_eq!(english, reason);
    assert_eq!(chinese, crate::action_feedback::wording::UNKNOWN_REASON_MESSAGE);
}
