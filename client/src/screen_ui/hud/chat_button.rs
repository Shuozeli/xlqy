//! The 聊天 button of the bottom bar. The original has none, so its picture is
//! painted here in the look of its neighbours.
use bevy_egui::egui::{self, Color32, Pos2};
use xlqy_testkit::UiPaintTrace;

use crate::screen_ui::activity_hub::theme;

/// In place of a picture's name.
pub(super) const DRAWN: &str = "drawn";

const EDGE: Color32 = Color32::from_rgb(168, 134, 70);
const LIGHT: Color32 = Color32::from_rgb(38, 62, 66);
const DARK: Color32 = Color32::from_rgb(10, 22, 25);
const INK: Color32 = Color32::from_rgb(240, 214, 148);

pub(super) fn paint(painter: &egui::Painter, rect: egui::Rect, scale: f32, pressed: bool, unread: usize) {
    let tile = rect.shrink(scale);
    painter.rect_filled(tile, 2.0 * scale, if pressed { DARK } else { LIGHT });
    let lower = egui::Rect::from_min_max(egui::pos2(tile.left(), tile.center().y), tile.max);
    painter.rect_filled(lower.shrink2(egui::vec2(scale, 0.0)), scale, DARK);
    painter.rect_stroke(tile, 2.0 * scale, (scale.max(1.0), EDGE), egui::StrokeKind::Inside);

    let shift = if pressed { 0.7 * scale } else { 0.0 };
    let centre = rect.center() + egui::vec2(shift, shift - 1.2 * scale);
    let at = |x: f32, y: f32| Pos2::new(centre.x + x * scale, centre.y + y * scale);
    let bubble = egui::Rect::from_min_max(at(-7.5, -5.5), at(7.5, 4.5));
    painter.rect_filled(bubble, 3.0 * scale, INK);
    painter.add(egui::Shape::convex_polygon(
        vec![at(-4.0, 4.0), at(0.5, 4.0), at(-4.5, 8.0)],
        INK,
        egui::Stroke::NONE,
    ));
    for x in [-3.7, 0.0, 3.7] {
        painter.circle_filled(at(x, -0.5), 1.1 * scale, DARK);
    }
    theme::paint_badge(
        painter,
        egui::pos2(rect.right() - 4.0 * scale, rect.top() + 4.5 * scale),
        unread.min(99) as u8,
        scale,
    );
}

/// The number on it, for the scripted checks.
pub(super) fn trace(unread: usize) -> Vec<UiPaintTrace> {
    let number = UiPaintTrace::Text {
        value: unread.to_string(),
        role: "hud.action.chat.unread".into(),
        font_size_centi: 780,
        color: "ui.text".into(),
    };
    if unread == 0 {
        Vec::new()
    } else {
        vec![number]
    }
}
