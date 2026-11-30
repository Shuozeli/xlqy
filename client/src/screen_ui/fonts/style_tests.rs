//! The dot font heads every egui text style, at the source's 12/6 px
//! advances, on whole pixels, at any plane scale.
use super::*;

fn context(scale: f32, pixels_per_point: f32) -> egui::Context {
    let context = egui::Context::default();
    context.set_fonts(definitions());
    context.set_pixels_per_point(pixels_per_point);
    apply_text_styles(&context, scale);
    let _ = context.run_ui(egui::RawInput::default(), |_| {});
    context
}

fn layout(context: &egui::Context, text: &str, font: egui::FontId) -> std::sync::Arc<egui::Galley> {
    context.fonts_mut(|fonts| fonts.layout_no_wrap(text.into(), font, egui::Color32::WHITE))
}

#[test]
fn every_egui_text_style_resolves_to_the_dot_font_at_twelve_pixels() {
    // Arrange
    let context = context(1.0, 1.0);

    // Act
    let style = context.global_style();

    // Assert
    assert!(!style.text_styles.is_empty());
    for (text_style, font) in &style.text_styles {
        assert_eq!(font.size, 12.0, "{text_style:?}");
        let fonts = definitions();
        let stack = &fonts.families[&font.family];
        assert_eq!(
            stack.first().map(String::as_str),
            Some(DOT),
            "{text_style:?}"
        );
    }
}

#[test]
fn text_styles_follow_the_source_plane_scale() {
    // Arrange
    let context = context(1.5, 1.0);

    // Act
    let style = context.global_style();

    // Assert
    for font in style.text_styles.values() {
        assert_eq!(font.size, 18.0);
    }
}

#[test]
fn dot_font_advances_twelve_pixels_for_cjk_and_six_for_ascii() {
    // Arrange
    let context = context(1.0, 1.0);

    // Act
    let galley = layout(&context, "云游A1 侠", source(1.0));

    // Assert
    let advances: Vec<f32> = galley.rows[0]
        .glyphs
        .iter()
        .map(|glyph| glyph.advance_width)
        .collect();
    assert_eq!(advances, [12.0, 12.0, 6.0, 6.0, 6.0, 12.0]);
    assert_eq!(galley.size(), egui::vec2(54.0, 12.0));
    for glyph in &galley.rows[0].glyphs {
        // The dot face's ascent is its whole 12 px cell (no descent).
        assert_eq!(
            (glyph.font_face_ascent, glyph.font_face_height),
            (12.0, 12.0)
        );
        assert_eq!(glyph.pos.x.fract(), 0.0, "{}", glyph.chr);
    }
}

#[test]
fn dot_glyphs_rasterize_to_whole_source_pixels() {
    // Arrange
    let context = context(1.0, 1.0);

    // Act
    let galley = layout(&context, "一", source(1.0));

    // Assert: 一 (song12.fon cell 4632) is one dot on row 4 over an 11-dot
    // bar on row 5: an 11×2 pixel box on the whole-pixel grid.
    let uv = galley.rows[0].glyphs[0].uv_rect;
    assert_eq!(uv.size, egui::vec2(11.0, 2.0));
    assert_eq!(uv.offset.x, 0.0);
    assert_eq!(uv.offset.y.fract(), 0.0);
    assert_eq!(uv.max[0] - uv.min[0], 11);
}

#[test]
fn dot_glyph_atlas_pixels_are_fully_on_or_off_without_smoothing() {
    // Arrange
    let context = context(1.0, 1.0);
    let galley = layout(&context, "云游侠Az", source(1.0));

    // Act
    let image = context.fonts_mut(|fonts| fonts.image());

    // Assert
    for glyph in &galley.rows[0].glyphs {
        let uv = glyph.uv_rect;
        let mut lit = 0;
        for y in uv.min[1]..uv.max[1] {
            for x in uv.min[0]..uv.max[0] {
                let alpha = image[(usize::from(x), usize::from(y))].a();
                assert!(
                    alpha == 0 || alpha == 255,
                    "{} has alpha {alpha}",
                    glyph.chr
                );
                lit += usize::from(alpha == 255);
            }
        }
        assert!(lit > 0, "{} is blank", glyph.chr);
    }
}

#[test]
fn glyph_pixels_scale_with_pixels_per_point_and_stay_readable() {
    for (scale, pixels_per_point) in [(2.0, 1.0), (1.0, 2.0), (1.5, 1.0), (0.4875, 2.0)] {
        // Arrange
        let context = context(scale, pixels_per_point);

        // Act
        let galley = layout(&context, "一A", source(scale));

        // Assert
        let glyphs = &galley.rows[0].glyphs;
        assert_eq!(glyphs[0].advance_width, 12.0 * scale);
        assert_eq!(glyphs[1].advance_width, 6.0 * scale);
        let bar = glyphs[0].uv_rect;
        assert!(
            (bar.size.x - 11.0 * scale).abs() <= 1.0 / pixels_per_point,
            "{scale}: {bar:?}"
        );
        assert!(
            bar.size.y > 0.0 && !glyphs[1].uv_rect.is_nothing(),
            "{scale}"
        );
    }
}

#[test]
fn symbols_outside_the_dot_table_fall_back_at_the_same_size() {
    // Arrange
    let context = context(1.0, 1.0);

    // Act
    let galley = layout(&context, "一丂", source(1.0));

    // Assert: 丂 (GBK 0x8140, outside GB2312) comes from `cjk.ttf` at the
    // same 12 px size, on the dot font's 12 px line.
    assert_eq!(crate::source_font::glyph('丂'), None);
    assert_eq!(galley.size().y, 12.0);
    let fallback = &galley.rows[0].glyphs[1];
    assert_ne!(
        fallback.font_face_height, fallback.font_height,
        "{fallback:?}"
    );
    assert!(!fallback.uv_rect.is_nothing());
}
