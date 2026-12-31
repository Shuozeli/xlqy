//! 墨玉描金 (Obsidian-Jade & Burnished Gold) shared paint primitives for
//! `WindowId::Task` (任务日志) and `WindowId::TaskQuery` (任务查询).
use bevy_egui::egui::{self, Align2, Color32, Pos2, Stroke};
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};
use crate::ui::UiEvent;

/// Paint an obsidian-jade & burnished gold window shell and register its
/// input-capture surface.
pub(super) fn sheet_window(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: SourceRect,
) {
    let screen_rect = frame.rect(rect.0, rect.1, rect.2, rect.3);
    frame.claim_surface(ui, id, screen_rect);
    frame.record(
        id,
        "ui.screen-tree",
        UiNodeKind::Window,
        rect,
        Vec::new(),
        Some("screen_input_capture"),
    );
    glass::paint_sheet(ui, frame, rect);
}

/// Vector scroll/quest emblem for the squircle header badge.
pub(super) fn quest_scroll_glyph(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    ink: Color32,
) {
    let st = Stroke::new((r * 0.16).max(1.2), ink);
    let body = egui::Rect::from_center_size(center, egui::vec2(r * 1.22, r * 1.44));
    painter.rect_stroke(body, 2.5, st, egui::StrokeKind::Inside);
    for row in [-0.32f32, 0.02, 0.36] {
        let y = center.y + r * row;
        painter.line_segment(
            [Pos2::new(center.x - r * 0.36, y), Pos2::new(center.x + r * 0.36, y)],
            Stroke::new((r * 0.14).max(1.0), ink),
        );
    }
}

/// Vector compass/search emblem for the 任务查询 header badge.
pub(super) fn quest_compass_glyph(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    ink: Color32,
) {
    let st = Stroke::new((r * 0.16).max(1.2), ink);
    painter.circle_stroke(center, r * 0.68, st);
    // Diamond compass needle pointing NE / SW
    let ne = Pos2::new(center.x + r * 0.36, center.y - r * 0.36);
    let sw = Pos2::new(center.x - r * 0.36, center.y + r * 0.36);
    let nw = Pos2::new(center.x - r * 0.12, center.y - r * 0.12);
    let se = Pos2::new(center.x + r * 0.12, center.y + r * 0.12);
    painter.add(egui::Shape::convex_polygon(
        vec![ne, se, sw, nw],
        theme::rgba(ink.r(), ink.g(), ink.b(), 150),
        Stroke::new(0.8, ink),
    ));
}

/// Modern crisp text painted inside `rect`, ellipsized and recorded in the UI trace.
pub(super) fn modern_text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: SourceRect,
    value: &str,
    size: f32,
    color: Color32,
    align: Align2,
) {
    glass::text(ui, frame, rect, (value, size, color), align);
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        rect,
        vec![glass::text_trace(value, id, size, color)],
        None,
    );
}

/// Cohesive 墨玉描金 capsule action button for 任务 / 任务查询 bottom toolbars.
pub(super) fn action_capsule(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: SourceRect,
    label: &str,
    style: Capsule,
    event: Option<UiEvent>,
) {
    let enabled = event.is_some();
    let place = Place {
        parent,
        id,
        src: rect,
    };
    let dispatch = event.unwrap_or(UiEvent::TaskAction(crate::ui::TaskAct::Hint));
    glass::capsule_button(
        ui,
        frame,
        place,
        (label, "tasks.action", style),
        enabled,
        dispatch,
    );
}

/// Subtle horizontal gilded hairline divider.
pub(super) fn gold_divider(ui: &egui::Ui, frame: &ScreenFrame<'_>, x: f32, y: f32, w: f32) {
    let r = frame.rect(x, y, w, 1.0);
    ui.painter().line_segment(
        [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
        Stroke::new(0.9, theme::SEPARATOR),
    );
}

/// Compact gilded up/down chevron button for vertical scrolling inside cards.
pub(super) fn scroll_chevron(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: SourceRect,
    up: bool,
) -> bool {
    let s = frame.plane.scale;
    let screen_rect = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let resp = frame.interact(ui, id, screen_rect);
    let bg = if resp.hovered() {
        theme::rgba(214, 176, 98, 60)
    } else {
        theme::WELL_BG
    };
    fx::paint_glass_surface(
        ui.painter(),
        screen_rect,
        4.0 * s,
        bg,
        theme::CARD_EDGE,
        theme::CARD_SPECULAR,
        0.8,
    );
    let c = screen_rect.center();
    let dx = 3.2 * s;
    let dy = 1.8 * s;
    let stroke = Stroke::new((1.35 * s).max(1.0), theme::GOLD_TITLE);
    if up {
        ui.painter().line_segment([Pos2::new(c.x - dx, c.y + dy), Pos2::new(c.x, c.y - dy)], stroke);
        ui.painter().line_segment([Pos2::new(c.x, c.y - dy), Pos2::new(c.x + dx, c.y + dy)], stroke);
    } else {
        ui.painter().line_segment([Pos2::new(c.x - dx, c.y - dy), Pos2::new(c.x, c.y + dy)], stroke);
        ui.painter().line_segment([Pos2::new(c.x, c.y + dy), Pos2::new(c.x + dx, c.y - dy)], stroke);
    }
    frame.record(id, "window.Task", UiNodeKind::Button, rect, Vec::new(), None);
    resp.clicked()
}
