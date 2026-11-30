use bevy_egui::egui;

const COLUMNS: f32 = 94.0;
const ROWS: f32 = 87.0;

pub fn paint(
    ui: &egui::Ui,
    plane: crate::screen_ui::root::SourcePlane,
    origin: (f32, f32),
    glyphs: &[xlqy_core::DialogueGlyph],
) {
    let uri = super::assets::uri(super::assets::FONT);
    for glyph in glyphs {
        let column = f32::from(glyph.font_index % 94);
        let row = f32::from(glyph.font_index / 94);
        if row >= ROWS {
            continue;
        }
        let uv = egui::Rect::from_min_max(
            egui::pos2(column / COLUMNS, row / ROWS),
            egui::pos2((column + 1.0) / COLUMNS, (row + 1.0) / ROWS),
        );
        let rect = plane.rect(
            origin.0 + f32::from(glyph.x),
            origin.1 + f32::from(glyph.line) * 20.0,
            12.0,
            12.0,
        );
        let color = egui::Color32::from_rgb(
            ((glyph.color_rgb >> 16) & 255) as u8,
            ((glyph.color_rgb >> 8) & 255) as u8,
            (glyph.color_rgb & 255) as u8,
        );
        for delta in [
            egui::vec2(-plane.scale, 0.0),
            egui::vec2(plane.scale, 0.0),
            egui::vec2(0.0, -plane.scale),
            egui::vec2(0.0, plane.scale),
        ] {
            egui::Image::from_uri(uri.clone())
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .uv(uv)
                .tint(egui::Color32::BLACK)
                .fit_to_exact_size(rect.size())
                .paint_at(ui, rect.translate(delta));
        }
        egui::Image::from_uri(uri.clone())
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .uv(uv)
            .tint(color)
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
}
