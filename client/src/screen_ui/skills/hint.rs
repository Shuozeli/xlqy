//! Skill hint panel (KmSkill::DrawHint / DrawHintPos).
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

/// KmSkill::DrawHint (KmSkill.cpp:369-377): `X += m_X + 30`, flipping to
/// `X - 30 - W` (the icon's left edge minus the panel) past the 800px canvas.
pub(super) fn hint_x(icon_x: f32, width: f32) -> f32 {
    let right = icon_x + 30.0;
    if right + width > 800.0 {
        icon_x - width
    } else {
        right
    }
}

/// `W = 10 * FONT_WIDTH` (KmSkill.cpp:371, 382).
pub(crate) const WIDTH: f32 = 120.0;

/// The skill window hint: DrawHint beside the icon plus Skill.cpp's ShowNext.
pub(super) fn skill_tooltip(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    anchor: (f32, f32, f32, f32),
    skill: &xlqy_core::SkillView,
) {
    let lines = lines(skill, true);
    let height = lines.len() as f32 * 12.0;
    let origin = (hint_x(anchor.0, WIDTH), anchor.1.min(600.0 - height));
    paint_at(ui, frame, origin, &lines, "skills.tooltip", "window.Skill");
}

/// The shared hint lines, fitted to this panel.
pub(crate) fn lines(skill: &xlqy_core::SkillView, with_next: bool) -> Vec<(String, egui::Color32)> {
    let lines = xlqy_core::skill_hint::lines(skill, with_next);
    fit(lines
        .into_iter()
        .map(|(text, (r, g, b))| (text, egui::Color32::from_rgb(r, g, b)))
        .collect())
}

/// 6 px song12 cells of the 120 px panel (`W = 10 * FONT_WIDTH`).
const CELLS: usize = 20;

/// A translated line wider than the panel wraps at word boundaries onto
/// lines of the same colour; Chinese lines were laid out for the panel and
/// are kept as they are.
fn fit(lines: Vec<(String, egui::Color32)>) -> Vec<(String, egui::Color32)> {
    let mut fitted = Vec::with_capacity(lines.len());
    for (text, color) in lines {
        if xlqy_core::i18n::text::contains_cjk(&text) || source_text::width(&text) <= WIDTH {
            fitted.push((text, color));
            continue;
        }
        for part in crate::screen_ui::image_locale::wrap(&text, CELLS) {
            fitted.push((part, color));
        }
    }
    fitted
}

/// Paint hint `lines` with the panel's pen at source `(x, y)`, recorded as
/// `id` (a Panel) under `parent`, one Text node per line.
pub(crate) fn paint_at(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y): (f32, f32),
    lines: &[(String, egui::Color32)],
    id: &str,
    parent: &str,
) {
    let width = WIDTH;
    let height = lines.len() as f32 * 12.0;
    let source = (x, y, width, height);
    let tooltip_rect = frame.rect(x, y, width, height);
    egui::Area::new(format!("xlqy.screen.{id}").into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(tooltip_rect.min)
        .show(ui.ctx(), |tooltip_ui| {
            tooltip_ui.set_min_size(tooltip_rect.size());
            tooltip_ui.set_max_size(tooltip_rect.size());
            tooltip_ui.painter().rect_filled(
                tooltip_rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 210),
            );
            frame.record(id, parent, UiNodeKind::Panel, source, Vec::new(), None);
            frame.resolve_geometry(id, Some(source), None);
            for (index, (value, color)) in lines.iter().enumerate() {
                let line = (x, y + index as f32 * 12.0, width, 12.0);
                let line_id = format!("{id}.line.{index}");
                let size = source_text::paint(
                    tooltip_ui,
                    frame.plane,
                    frame.rect(line.0, line.1, line.2, line.3).min,
                    &[(value.as_str(), *color)],
                );
                frame.record(
                    &line_id,
                    id,
                    UiNodeKind::Text,
                    line,
                    vec![UiPaintTrace::Text {
                        value: value.clone(),
                        role: id.into(),
                        font_size_centi: 1200,
                        color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
                    }],
                    None,
                );
                frame.observe_text(&line_id, value, 12.0, size);
            }
        });
}
