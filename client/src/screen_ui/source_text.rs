//! Source-client bitmap-font painter shared by egui screen domains.
use bevy_egui::egui;
use bevy_egui::egui::emath::GuiRounding as _;

use crate::screen_ui::root::SourcePlane;

const GLYPH: f32 = 12.0;
const ATLAS_WIDTH: f32 = 1128.0;
const ATLAS_HEIGHT: f32 = 1044.0;
const COLUMNS: u16 = 94;

pub fn width(value: &str) -> f32 {
    crate::source_font::text_width(value)
}

pub fn ellipsize(value: &str, max_width: f32) -> String {
    if width(value) <= max_width {
        return value.to_owned();
    }
    let suffix = "…";
    let suffix_width = width(suffix);
    let mut result = String::new();
    for character in value.chars() {
        let next = crate::source_font::glyph(character).map_or(
            if character.is_ascii() { 6.0 } else { 12.0 },
            |(_, advance)| f32::from(advance),
        );
        if width(&result) + next + suffix_width > max_width {
            break;
        }
        result.push(character);
    }
    result.push_str(suffix);
    result
}

pub fn glyph_rects(value: &str, x: f32, y: f32) -> Vec<(f32, f32, f32, f32)> {
    let mut cursor = x;
    value
        .chars()
        .map(|character| {
            let rect = (cursor, y, GLYPH, GLYPH);
            cursor += crate::source_font::glyph(character).map_or(
                if character.is_ascii() { 6.0 } else { 12.0 },
                |(_, advance)| f32::from(advance),
            );
            rect
        })
        .collect()
}

/// The font atlas texture for one `paint` call. Every glyph quad paints the
/// same atlas, so it is resolved once instead of through the image loaders
/// for each of the nine quads of every glyph (egui keys a PNG texture by URI
/// and options only, not by the painted size).
#[derive(Default)]
struct GlyphAtlas {
    ready: Option<Option<egui::load::SizedTexture>>,
}

impl GlyphAtlas {
    /// What `egui::Image::paint_at` paints for one quad.
    fn paint(&mut self, ui: &egui::Ui, uri: &str, rect: egui::Rect, uv: egui::Rect, tint: egui::Color32) {
        let image = || {
            egui::Image::from_uri(uri.to_owned())
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .uv(uv)
                .tint(tint)
                .fit_to_exact_size(rect.size())
        };
        let ready = *self.ready.get_or_insert_with(|| {
            let pixels = (ui.pixels_per_point() * rect.round_to_pixels(ui.pixels_per_point()).size()).round();
            match egui::ImageSource::Uri(uri.to_owned().into()).load(
                ui.ctx(),
                crate::screen_ui::root::sampling::ui_texture_options(),
                egui::SizeHint::Size {
                    width: pixels.x as _,
                    height: pixels.y as _,
                    maintain_aspect_ratio: false,
                },
            ) {
                Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture),
                _ => None,
            }
        });
        match ready {
            Some(texture) => egui::paint_texture_at(
                ui.painter(),
                rect.round_to_pixels(ui.pixels_per_point()),
                &egui::ImageOptions { uv, tint, ..Default::default() },
                &texture,
            ),
            // Still loading (or failed): the loader's own spinner/error path.
            None => image().paint_at(ui, rect),
        }
    }
}

/// Paint the original 12px dot font without introducing TrueType
/// ascent/descent. Returned size is in physical egui points.
pub fn paint(
    ui: &egui::Ui,
    plane: SourcePlane,
    origin: egui::Pos2,
    segments: &[(&str, egui::Color32)],
) -> egui::Vec2 {
    let uri = crate::static_asset_url(crate::source_font::ATLAS);
    let mut atlas = GlyphAtlas::default();
    let mut source_x = 0.0;
    for (value, color) in segments {
        for character in value.chars() {
            let Some((font_index, advance)) = crate::source_font::glyph(character) else {
                source_x += if character.is_ascii() { 6.0 } else { 12.0 };
                continue;
            };
            let column = font_index % COLUMNS;
            let row = font_index / COLUMNS;
            let uv = egui::Rect::from_min_max(
                egui::pos2(
                    f32::from(column) * GLYPH / ATLAS_WIDTH,
                    f32::from(row) * GLYPH / ATLAS_HEIGHT,
                ),
                egui::pos2(
                    (f32::from(column) + 1.0) * GLYPH / ATLAS_WIDTH,
                    (f32::from(row) + 1.0) * GLYPH / ATLAS_HEIGHT,
                ),
            );
            let glyph_rect = |dx: f32, dy: f32| {
                egui::Rect::from_min_size(
                    origin + egui::vec2((source_x + dx) * plane.scale, dy * plane.scale),
                    egui::vec2(GLYPH * plane.scale, GLYPH * plane.scale),
                )
            };
            for (dx, dy, tint) in [
                (-1.0, 0.0, egui::Color32::BLACK),
                (0.0, -1.0, egui::Color32::BLACK),
                (1.0, 0.0, egui::Color32::BLACK),
                (0.0, 1.0, egui::Color32::BLACK),
                (-1.0, -1.0, egui::Color32::from_black_alpha(128)),
                (-1.0, 1.0, egui::Color32::from_black_alpha(128)),
                (1.0, -1.0, egui::Color32::from_black_alpha(128)),
                (1.0, 1.0, egui::Color32::from_black_alpha(128)),
                (0.0, 0.0, *color),
            ] {
                atlas.paint(ui, &uri, glyph_rect(dx, dy), uv, tint);
            }
            source_x += f32::from(advance);
        }
    }
    egui::vec2(source_x * plane.scale, GLYPH * plane.scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_geometry_matches_the_original_registry() {
        assert_eq!(ATLAS_WIDTH / GLYPH, f32::from(COLUMNS));
        assert_eq!(ATLAS_HEIGHT / GLYPH, 87.0);
    }
}
