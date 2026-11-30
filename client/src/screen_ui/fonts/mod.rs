//! Screen-space font stack.
//!
//! The source client drew all text with one font: `KmDotFont` (`song12.fon`,
//! 宋体 12 px dots; 12 px CJK cells, 6 px ASCII), always with a black outline
//! (`DrawText(..., TRUE)`). [`crate::source_font::DOT_FONT`] is that dot
//! table as a pixel-outline TTF and heads every egui family, with hinting
//! and sub-pixel binning off so its dots land on whole pixels.
//!
//! Fallbacks, per glyph, at the same size: `cjk-symbols.otf` (Noto Sans CJK
//! SC subset, SIL OFL 1.1) for the GBK symbol rows the dot table lacks, then
//! `cjk.ttf` (Droid Sans Fallback) for GBK hanzi outside GB2312 that a
//! player name may still contain.

pub mod outline;

use bevy_egui::egui;

pub const PRIMARY: &[u8] = crate::source_font::DOT_FONT;
pub const SYMBOLS: &[u8] = include_bytes!("../../../assets/fonts/cjk-symbols.otf");
pub const HANZI_FALLBACK: &[u8] = include_bytes!("../../../assets/fonts/cjk.ttf");

/// egui font-data name of the dot font.
pub const DOT: &str = "xlqy-dot";

/// The dot font at the source plane's scale: the only size the source uses.
pub fn source(scale: f32) -> egui::FontId {
    egui::FontId::proportional(crate::source_font::SIZE * scale)
}

/// A non-source size for the modern overlays (活动 shortcuts, daily tracker,
/// 活动中心). egui rounds a font's row metrics to its UI grid but lays out
/// advances at the exact size, so a size off that grid (`10.2 px`) leaves the
/// dot face's cells drifting against their own row. Snapping the size to
/// the grid keeps every dot glyph's advance equal to its scaled cell.
pub fn modern(size: f32) -> egui::FontId {
    use egui::emath::GuiRounding;
    egui::FontId::proportional(size.round_ui())
}

pub fn definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let crisp = egui::FontTweak {
        hinting: Some(false),
        subpixel_binning: Some(false),
        ..Default::default()
    };
    fonts.font_data.insert(
        DOT.into(),
        std::sync::Arc::new(egui::FontData::from_static(PRIMARY).tweak(crisp)),
    );
    for (name, bytes) in [("xlqy-cjk-symbols", SYMBOLS), ("xlqy-cjk", HANZI_FALLBACK)] {
        fonts.font_data.insert(
            name.into(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
    }
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let stack = fonts.families.entry(family).or_default();
        stack.insert(0, "xlqy-cjk".into());
        stack.insert(0, "xlqy-cjk-symbols".into());
        stack.insert(0, DOT.into());
    }
    fonts
}

/// Every egui text style (labels, buttons, text edits, tooltips) at the dot
/// font's 12 source pixels. Only touches the style when the scale changed.
pub fn apply_text_styles(context: &egui::Context, scale: f32) {
    let size = crate::source_font::SIZE * scale;
    let style = context.global_style();
    let current = style.text_styles.get(&egui::TextStyle::Body);
    if current.is_some_and(|font| font.size == size) {
        return;
    }
    context.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = size;
        }
    });
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod style_tests;
