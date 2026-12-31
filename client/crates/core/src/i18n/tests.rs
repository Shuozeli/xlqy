use super::*;

#[test]
fn chinese_returns_the_literal() {
    // Arrange
    let source = "背包";

    // Act
    let text = tr(Locale::ZhCn, source);

    // Assert
    assert_eq!(text, "背包");
}

#[test]
fn english_uses_the_compiled_ui_catalog() {
    // Arrange
    let sources = ["背包", "记住账号"];

    // Act
    let texts: Vec<_> = sources.iter().map(|s| tr(Locale::En, s)).collect();

    // Assert
    assert_eq!(texts, vec!["Inventory", "Remember me"]);
}

#[test]
fn missing_translation_falls_back_to_chinese_and_counts() {
    // Arrange
    let before = missing_total();

    // Act
    let text = tr(Locale::En, "没有翻译的按钮");

    // Assert
    assert_eq!(text, "没有翻译的按钮");
    assert!(missing_total() > before);
}

#[test]
fn untranslated_template_keeps_the_formatted_chinese() {
    // Arrange
    let formatted = format!("剩余{}次", 3);

    // Act
    let text = tr_format(Locale::En, "剩余{}次", formatted.clone());

    // Assert
    assert_eq!(text, formatted);
}

#[test]
fn locale_codes_accept_preferences_and_language_tags() {
    // Arrange
    let codes = ["zh", "zh-CN", "en", "en_US", "fr", ""];

    // Act
    let parsed: Vec<_> = codes.iter().map(|c| Locale::from_code(c)).collect();

    // Assert
    assert_eq!(
        parsed,
        vec![
            Some(Locale::ZhCn),
            Some(Locale::ZhCn),
            Some(Locale::En),
            Some(Locale::En),
            None,
            None
        ]
    );
}

#[test]
fn wire_values_match_the_schema() {
    // Arrange
    let locales = [Locale::ZhCn, Locale::En];

    // Act
    let values: Vec<_> = locales.iter().map(|l| l.wire_value()).collect();

    // Assert
    assert_eq!(values, vec![1, 2]);
}

#[test]
fn display_names_map_known_names_and_keep_the_rest() {
    // Arrange
    let names = DisplayNames::from_pairs([("金创药".to_owned(), "Wound Salve".to_owned())]);

    // Act
    let known = names.display("金创药");
    let unknown = names.display("小还丹");

    // Assert
    assert_eq!((known, unknown), ("Wound Salve", "小还丹"));
}

fn english(name: &str) -> String {
    match name {
        "五行专精" => "Five Elements",
        "暴击率" => "Crit Rate",
        other => other,
    }
    .to_owned()
}

#[test]
fn an_attribute_line_shows_the_translated_attribute() {
    // Arrange
    let lines = [
        "暴击率 +5%",
        "★ 天生：暴击率 +5%",
        "• 天生：暴击率",
        "24h 五行专精 +8%",
    ];

    // Act
    let shown = with_ui_locale(Locale::En, || {
        lines.map(|line| stat_line_with(line, english))
    });

    // Assert
    assert_eq!(
        shown,
        [
            "Crit Rate +5%",
            "* Innate: Crit Rate +5%",
            "- Innate: Crit Rate",
            "24h Five Elements +8%"
        ]
    );
}

#[test]
fn a_search_finds_the_stored_and_the_shown_name() {
    // Arrange
    let typed = ["crit", "暴击", "24h five", "leech"];

    // Act
    let found = typed.map(|typed| {
        matches_with("暴击率 +5%", typed, english)
            || matches_with("24h 五行专精 +8%", typed, english)
    });

    // Assert
    assert_eq!(found, [true, true, true, false]);
}
