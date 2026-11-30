//! Source task-log NPC hyperlink: `<HL=0>Name</HL>[X/128,Y/64]`.
//!
//! `KmRichText` (blade2/src/KmRichText.cpp:257-275) underlines the `<HL>`
//! run in RGB(150,255,150), or RGB(255,255,10) while it is the hovered link;
//! the trailing cell text keeps the default colour. Clicking it runs
//! `SearchNpc(name)` + `AutoMove` (TaskLog.cpp:68-76), which is the shared
//! `UiEvent::AutoFindNpc` path.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};
use crate::ui::TaskNpcLink;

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

/// The source cell suffix printed after the link name.
pub(super) fn cell_text(link: &TaskNpcLink) -> String {
    format!("[{},{}]", link.source_x, link.source_y)
}

pub(super) fn semantic_id(index: usize) -> String {
    format!("tasks.detail.npc-link.{index}")
}

/// Paint one link line at source position `(x, y)`; a click emits the
/// shared auto-find event.
pub(super) fn paint(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    link: &TaskNpcLink,
    index: usize,
    (x, y): (f32, f32),
    text: egui::Color32,
) {
    let id = semantic_id(index);
    // The link keeps the Chinese identity for SearchNpc; only the shown
    // name goes through the login name table.
    let shown = xlqy_core::i18n::display_name(&link.name);
    let name_width = source_text::width(&shown);
    let rect = (x, y, name_width, LINE_HEIGHT);
    let response = frame.interact(ui, &id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    let hovered = response.hovered();
    let colour = link_colour(hovered);
    let cell = cell_text(link);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, y, name_width, LINE_HEIGHT).min,
        &[(&shown, colour), (&cell, text)],
    );
    let underline = frame.rect(x, y + LINE_HEIGHT, name_width, 0.0);
    ui.painter().line_segment(
        [underline.left_top(), underline.right_top()],
        egui::Stroke::new(frame.plane.scale.max(1.0), colour),
    );
    if response.clicked() {
        frame.events.push(link.event());
    }
    frame.record(
        &id,
        "window.Task",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Text {
            value: format!("{shown}{cell}"),
            role: "tasks.npc-link".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b()),
        }],
        Some("typed_ui_event"),
    );
    // The node is the name hyperlink (its rect is the click area); the
    // trailing [X,Y] cell is plain text after it, so the observed layout is
    // the name run alone, not the whole painted line.
    let name_rect = frame.rect(x, y, name_width, LINE_HEIGHT);
    let name_size = egui::vec2(name_rect.width(), size.y.min(name_rect.height()));
    frame.observe_text(&id, &shown, LINE_HEIGHT, name_size);
    frame.observe_interaction(&id, hovered, response.is_pointer_button_down_on());
}

/// The `、`-joined NPC identity names of a task step, each shown through the
/// login name table (unchanged for Chinese sessions).
pub(super) fn display_names(joined: &str) -> String {
    let names: Vec<String> = joined.split('、').map(xlqy_core::i18n::display_name).collect();
    if names.iter().zip(joined.split('、')).all(|(shown, name)| shown == name) {
        joined.to_owned()
    } else {
        names.join(", ")
    }
}
