//! Controls of the 活动中心 glass style: text, labelled toggle rows,
//! segmented controls, capsule buttons and the circular close button. Each
//! control paints its current value, emits one typed event when clicked and
//! records one semantic node under its window's `parent` id.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;

/// Source-plane rectangle `(x, y, width, height)`.
pub(crate) type SourceRect = (f32, f32, f32, f32);

/// The modern UI font at a source-plane `size`, scaled with the plane.
pub(crate) fn font(frame: &ScreenFrame<'_>, size: f32) -> egui::FontId {
    crate::screen_ui::fonts::modern((size * frame.plane.scale).max(size * 0.8))
}

fn hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

pub(crate) fn text_trace(value: &str, role: &str, size: f32, color: Color32) -> UiPaintTrace {
    UiPaintTrace::Text {
        value: value.to_owned(),
        role: role.to_owned(),
        font_size_centi: (size * 100.0).round() as i32,
        color: hex(color),
    }
}

/// `value`, shortened with an ellipsis to fit `max_width` screen pixels (long
/// English labels must not run into the value text or the toggle).
fn fitted(ui: &egui::Ui, value: &str, font: &egui::FontId, max_width: f32) -> String {
    let width = |text: String| ui.painter().layout_no_wrap(text, font.clone(), Color32::WHITE).size().x;
    if width(value.to_owned()) <= max_width {
        return value.to_owned();
    }
    let mut chars: Vec<char> = value.chars().collect();
    while !chars.is_empty() && width(chars.iter().collect::<String>() + "…") > max_width {
        chars.pop();
    }
    chars.into_iter().collect::<String>() + "…"
}

/// Paint `value` in `src` with `align` (left or right, vertically centred),
/// shortened to fit it.
pub(crate) fn text(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    src: SourceRect,
    (value, size, color): (&str, f32, Color32),
    align: Align2,
) {
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let font = font(frame, size);
    let shown = fitted(ui, value, &font, rect.width());
    let anchor = match align.x() {
        egui::Align::Min => rect.left_center(),
        egui::Align::Center => rect.center(),
        egui::Align::Max => rect.right_center(),
    };
    ui.painter().text(anchor, Align2([align.x(), egui::Align::Center]), shown, font, color);
}

/// Paint `value` left-aligned and vertically centred in `src`, clipped to it.
pub(crate) fn label(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    src: SourceRect,
    value: &str,
    size: f32,
    color: Color32,
) {
    text(ui, frame, src, (value, size, color), Align2::LEFT_CENTER);
}

/// Paint `value` wrapped to the width of `src`, top-left aligned and clipped
/// to it (notes and hints longer than one line).
pub(crate) fn paragraph(ui: &egui::Ui, frame: &ScreenFrame<'_>, src: SourceRect, (value, size, color): (&str, f32, Color32)) {
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let galley = ui.painter().layout(value.to_owned(), font(frame, size), color, rect.width());
    ui.painter().with_clip_rect(rect).galley(rect.min, galley, color);
}

/// Where a control sits: its window's semantic id, its own id and its
/// source-plane rectangle.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub parent: &'a str,
    pub id: &'a str,
    pub src: SourceRect,
}

/// One labelled 开/关 row: the whole card toggles the option. `role` names
/// the trace role of its label (`<role>` and `<role>.value`).
pub(crate) fn toggle_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    place: Place<'_>,
    (text, on, role): (&str, bool, &str),
    event: UiEvent,
) {
    let Place { parent, id, src } = place;
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let response = frame.interact(ui, id, rect);
    fx::paint_ios_card(ui.painter(), rect, 7.0 * s, response.hovered());
    label(ui, frame, (src.0 + 10.0, src.1, src.2 - 90.0, src.3), text, 10.5, theme::LABEL);
    let value = if on { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") };
    let value_color = if on { theme::IOS_GREEN } else { theme::LABEL_2 };
    let toggle = frame.rect(src.0 + src.2 - 40.0, src.1 + (src.3 - 16.0) * 0.5, 30.0, 16.0);
    ui.painter().text(
        Pos2::new(toggle.left() - 6.0 * s, rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        font(frame, 9.5),
        value_color,
    );
    fx::paint_ios_toggle(ui.painter(), toggle, on, if on { 1.0 } else { 0.0 });
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![
            text_trace(text, role, 10.5, theme::LABEL),
            text_trace(value, &format!("{role}.value"), 9.5, value_color),
        ],
        Some("typed_ui_event"),
    );
}

/// One segment of a segmented control.
pub(crate) struct Segment<'a> {
    pub id: String,
    pub label: &'a str,
    pub selected: bool,
    pub event: UiEvent,
}

/// A rounded well of equal segments; the selected one is a platinum thumb.
/// A click on the selected segment sends nothing.
pub(crate) fn segmented(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (parent, role): (&str, &str),
    src: SourceRect,
    segments: Vec<Segment<'_>>,
) {
    let s = frame.plane.scale;
    let well = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter().rect_filled(well, CornerRadius::same((7.0 * s) as u8), theme::WELL_BG);
    let count = segments.len().max(1) as f32;
    let width = (src.2 - 4.0) / count;
    for (index, segment) in segments.into_iter().enumerate() {
        let seg_src = (src.0 + 2.0 + index as f32 * width, src.1 + 2.0, width, src.3 - 4.0);
        let rect = frame.rect(seg_src.0, seg_src.1, seg_src.2, seg_src.3);
        let response = frame.interact(ui, &segment.id, rect);
        let (fill, ink) = match (segment.selected, response.hovered()) {
            (true, _) => (theme::CTA_BG, theme::CTA_TEXT),
            (false, true) => (theme::HUD_GLASS_HOVER, theme::LABEL),
            (false, false) => (Color32::TRANSPARENT, theme::LABEL_2),
        };
        ui.painter().rect_filled(rect, CornerRadius::same((6.0 * s) as u8), fill);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, segment.label, font(frame, 10.0), ink);
        if response.clicked() && !segment.selected {
            frame.events.push(segment.event);
        }
        frame.record(
            segment.id,
            parent,
            UiNodeKind::Button,
            seg_src,
            vec![text_trace(segment.label, role, 10.0, ink)],
            Some("typed_ui_event"),
        );
    }
}

/// The look of a capsule button.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Capsule {
    /// Graphite glass (恢复默认, 关闭, 停止).
    Neutral,
    /// The platinum call to action (镶嵌, 一键回收, 开始自动强化).
    Primary,
}

/// A capsule push button. A disabled one is dimmed, ignores the pointer and
/// is traced `disabled`.
pub(crate) fn capsule_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    place: Place<'_>,
    (text, role, style): (&str, &str, Capsule),
    enabled: bool,
    event: UiEvent,
) {
    let Place { parent, id, src } = place;
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let response = frame.interact(ui, id, rect);
    let hovered = enabled && response.hovered();
    let (fill, ink) = match (style, enabled, hovered) {
        (_, false, _) => (theme::WELL_BG, theme::LABEL_3),
        (Capsule::Primary, true, false) => (theme::CTA_BG, theme::CTA_TEXT),
        (Capsule::Primary, true, true) => (Color32::WHITE, theme::CTA_TEXT),
        (Capsule::Neutral, true, false) => (theme::PILL_NEUTRAL, theme::LABEL),
        (Capsule::Neutral, true, true) => (theme::HUD_GLASS_ACTIVE, theme::LABEL),
    };
    if style == Capsule::Primary && enabled {
        fx::paint_gold_cta(ui.painter(), rect, src.3 * 0.5 * s, hovered);
    } else {
        paint_capsule(ui.painter(), rect, src.3 * 0.5 * s, fill);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font(frame, 10.0), ink);
    if enabled && response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![text_trace(text, role, 10.0, ink)],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
}

/// The glass capsule every pill and capsule button is painted on.
pub(crate) fn paint_capsule(painter: &egui::Painter, rect: egui::Rect, radius: f32, fill: Color32) {
    if fill == theme::CTA_BG {
        fx::paint_gold_cta(painter, rect, radius, false);
    } else {
        fx::paint_glass_surface(painter, rect, radius, fill, theme::CARD_EDGE, theme::CARD_SPECULAR, 0.85);
    }
}

/// The circular × that dismisses a sheet (the 活动中心 header control).
pub(crate) fn close_button(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, place: Place<'_>, event: UiEvent) {
    let Place { parent, id, src } = place;
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let response = frame.interact(ui, id, rect);
    let fill = if response.hovered() {
        theme::rgba(214, 176, 98, 66)
    } else {
        theme::rgba(22, 42, 48, 224)
    };
    ui.painter().circle_filled(rect.center(), rect.height() * 0.5, fill);
    ui.painter().circle_stroke(
        rect.center(),
        rect.height() * 0.5,
        egui::Stroke::new(0.85, theme::rgba(214, 176, 98, 108)),
    );
    theme::paint_close_x(ui.painter(), rect.center(), 3.6 * s, theme::GOLD_TITLE);
    if response.clicked() {
        frame.events.push(event);
    }
    let paint = vec![UiPaintTrace::Text {
        value: "×".into(),
        role: id.to_owned(),
        font_size_centi: 1200,
        color: "text".into(),
    }];
    frame.record(id, parent, UiNodeKind::Button, src, paint, Some("typed_ui_event"));
}
