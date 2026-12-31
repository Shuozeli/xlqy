//! Quest-text hyperlinks: names inside the text, and the source line
//! `<HL=0>Name</HL>[X/128,Y/64]` below it.
//!
//! `KmRichText` (blade2/src/KmRichText.cpp:257-275) underlines the `<HL>`
//! run in RGB(150,255,150), or RGB(255,255,10) while it is the hovered link;
//! the trailing cell text keeps the default colour. Clicking it runs
//! `SearchNpc(name)` + `AutoMove` (TaskLog.cpp:68-76). The original linked
//! only the few names its scripts listed as the step's people and only on the
//! current map; here every known name of the text leads there
//! (`UiEvent::GoTo`), each in the colour the script gave it.

use bevy_egui::egui;
use xlqy_core::wayfinding::LinkTarget;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};
use crate::ui::UiEvent;

pub(super) const LINK: egui::Color32 = egui::Color32::from_rgb(150, 255, 150);
pub(super) const LINK_HOVER: egui::Color32 = egui::Color32::from_rgb(255, 255, 10);
const LINE_HEIGHT: f32 = 12.0;

pub(super) fn link_colour(hovered: bool) -> egui::Color32 {
    if hovered {
        LINK_HOVER
    } else {
        LINK
    }
}

/// The line of one of the step's people.
#[derive(Clone)]
pub(super) struct NpcLine {
    /// The name as shown.
    pub shown: String,
    /// The cell, and the map when it is another one.
    pub place: String,
    pub event: UiEvent,
}

pub(super) fn semantic_id(index: usize) -> String {
    format!("tasks.detail.npc-link.{index}")
}

/// The link pieces of the text itself, in reading order.
pub(super) fn text_link_id(index: usize) -> String {
    format!("tasks.detail.text-link.{index}")
}

/// Paint one link line at source position `(x, y)`; a click emits its event.
pub(super) fn paint(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    line: &NpcLine,
    index: usize,
    (x, y): (f32, f32),
    text: egui::Color32,
) {
    let id = semantic_id(index);
    let name_width = source_text::width(&line.shown);
    let (response, colour) =
        interact(ui, frame, &id, &line.event, (x, y, name_width), None);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, y, name_width, LINE_HEIGHT).min,
        &[(&line.shown, colour), (&line.place, text)],
    );
    let value = format!("{}{}", line.shown, line.place);
    observe(frame, &id, (x, y, name_width), (&line.shown, value), (&response, colour), size.y);
}

/// Click area and underline of a link piece `width` wide; returns its colour.
/// The text itself is painted by the caller, with its line.
pub(super) fn interact(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    event: &UiEvent,
    (x, y, width): (f32, f32, f32),
    own: Option<egui::Color32>,
) -> (egui::Response, egui::Color32) {
    let response = frame.interact(ui, id, frame.rect(x, y, width, LINE_HEIGHT));
    let colour = match own {
        Some(own) if !response.hovered() => own,
        _ => link_colour(response.hovered()),
    };
    let underline = frame.rect(x, y + LINE_HEIGHT, width, 0.0);
    ui.painter().line_segment(
        [underline.left_top(), underline.right_top()],
        egui::Stroke::new(frame.plane.scale.max(1.0), colour),
    );
    if response.clicked() {
        frame.events.push(event.clone());
    }
    (response, colour)
}

/// The semantic node of a link: its rect is the click area, so the observed
/// layout is the name run alone, not the whole painted line.
pub(super) fn observe(
    frame: &mut ScreenFrame<'_>,
    id: &str,
    (x, y, width): (f32, f32, f32),
    (shown, value): (&str, String),
    (response, colour): (&egui::Response, egui::Color32),
    height: f32,
) {
    frame.record(
        id,
        "window.Task",
        UiNodeKind::Button,
        (x, y, width, LINE_HEIGHT),
        vec![UiPaintTrace::Text {
            value,
            role: "tasks.npc-link".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b()),
        }],
        Some("typed_ui_event"),
    );
    let rect = frame.rect(x, y, width, LINE_HEIGHT);
    frame.observe_text(id, shown, LINE_HEIGHT, egui::vec2(rect.width(), height.min(rect.height())));
    frame.observe_interaction(id, response.hovered(), response.is_pointer_button_down_on());
}

pub(super) fn go_to(link: &LinkTarget) -> UiEvent {
    UiEvent::GoTo(link.clone())
}
