use super::*;

fn gb2312_characters() -> Vec<char> {
    // Rows 0xA1-0xF7, cells 0xA1-0xFE: every assigned GB2312 code point.
    let mut characters = Vec::new();
    for lead in 0xA1_u8..=0xF7 {
        for trail in 0xA1_u8..=0xFE {
            let bytes = [lead, trail];
            let (decoded, _, malformed) = encoding_rs::GBK.decode(&bytes);
            let mut chars = decoded.chars();
            if let (false, Some(character), None) = (malformed, chars.next(), chars.next()) {
                let private_use = ('\u{E000}'..='\u{F8FF}').contains(&character);
                if character != '\u{FFFD}' && !private_use && !(0xAA..=0xAF).contains(&lead) {
                    characters.push(character);
                }
            }
        }
    }
    characters
}

/// epaint's `has_glyph` reports a false negative for every character of the
/// face that also holds the replacement glyph (`?` lives in `cjk.ttf`), so
/// compare the laid-out glyph with the replacement glyph instead.
fn missing(context: &egui::Context, characters: &[char]) -> String {
    let font = egui::FontId::proportional(12.0);
    context.fonts_mut(|fonts| {
        let glyph = |fonts: &mut egui::epaint::text::FontsView<'_>, character: char| {
            let galley =
                fonts.layout_no_wrap(character.to_string(), font.clone(), egui::Color32::WHITE);
            galley.rows[0].glyphs[0].uv_rect
        };
        let replacement = glyph(fonts, '\u{10FFFF}');
        characters
            .iter()
            .copied()
            .filter(|character| glyph(fonts, *character) == replacement)
            .collect()
    })
}

fn screen_context() -> egui::Context {
    let context = egui::Context::default();
    context.set_fonts(definitions());
    let _ = context.run_ui(egui::RawInput::default(), |_| {});
    context
}

#[test]
fn screen_fonts_cover_every_gb2312_character() {
    // Arrange
    let context = screen_context();
    let characters = gb2312_characters();

    // Act
    let missing = missing(&context, &characters);

    // Assert
    assert!(characters.len() > 7000, "{}", characters.len());
    assert!(missing.is_empty(), "missing GB2312 glyphs: {missing}");
}

#[test]
fn chinese_names_and_gbk_symbols_render_without_replacement_glyphs() {
    // Arrange
    let context = screen_context();
    let text: Vec<char> = "云游侠★①“仙侣”～".chars().collect();

    // Act
    let missing = missing(&context, &text);

    // Assert
    assert_eq!(missing, "");
}

#[test]
fn the_replacement_probe_detects_a_missing_glyph() {
    // Arrange
    let context = screen_context();

    // Act
    let missing = missing(&context, &['\u{1F600}']);

    // Assert
    assert_eq!(missing, "\u{1F600}");
}

#[test]
fn ui_symbols_and_password_mask_render_without_replacement_glyphs() {
    // Arrange: every symbol drawn by login password(true) (`•`), checkboxes (`✓`),
    // minus/plus steppers (`-`, `−`), dropdown/task tree arrows (`▸`, `▾`, `▶`),
    // EN i18n brackets (`⟦`, `⟧`), and general UI controls.
    let context = screen_context();
    let symbols: Vec<char> = "•−–✓✔✕✖▸▾▴◂▶⟦⟧⧉⛔⌘×→←↑↓★☆●…·-+*".chars().collect();

    // Act
    let missing = missing(&context, &symbols);

    // Assert
    assert_eq!(missing, "", "UI symbols rendered as replacement '?': {missing}");
}
