//! The parts of a chat line that can be clicked: a name, a place, a shown item.
use bevy_egui::egui;
use xlqy_core::chat_window::LinePart;
use xlqy_testkit::UiNodeKind;

use super::super::HudFrame;
use crate::screen_ui::inventory;
use crate::ui;

/// Some characters of a line and what they are.
pub(super) struct Link {
    pub(super) chars: std::ops::Range<usize>,
    pub(super) part: LinePart,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_link(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    line: Option<&ui::ChatLine>,
    link: &Link,
    id: String,
    parent: &str,
    area: egui::Rect,
) {
    let (origin, scale) = (frame.plane.origin, frame.plane.scale);
    // The name menu belongs to the small window, wherever the line stands.
    let menu_plane = frame.plane.place_chat_log();
    let response = frame.interact(ui, &id, area);
    let at = ((area.min.x - origin.x) / scale, (area.min.y - origin.y) / scale);
    let source = (at.0, at.1, area.width() / scale, area.height() / scale);
    frame.record(id, parent, UiNodeKind::Button, source, Vec::new(), Some("typed_ui_event"));
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    let menu_at = menu_plane.source_point(pointer);
    let pointer = ((pointer.x - origin.x) / scale, (pointer.y - origin.y) / scale);
    match &link.part {
        LinePart::Name(name) if response.secondary_clicked() => {
            frame.events.push(ui::UiEvent::ChatMention(name.clone()));
        }
        LinePart::Name(name) if response.clicked() => frame.events.push(ui::UiEvent::ChatPlayerMenuOpened {
            name: name.clone(),
            x: menu_at.0.round() as i16,
            y: menu_at.1.round() as i16,
        }),
        LinePart::Place(place) if response.clicked() => frame.events.push(ui::UiEvent::ChatPlace(place.clone())),
        LinePart::Shown(_) => {
            let shown = line.and_then(|line| line.shown.as_deref());
            if let Some(tooltip) = shown.and_then(|item| xlqy_core::item_instance_tooltip(world, item)) {
                let height = inventory::item_tooltip_size(&tooltip).1;
                let above = (pointer.0, pointer.1 - height - 6.0);
                inventory::paint_item_tooltip_at(ui, frame, above, &tooltip, "hud.chat.shown", parent);
            }
        }
        _ => {}
    }
}

/// Where the characters of a link stand, one area per row of text.
pub(super) fn link_areas(galley: &egui::Galley, link: &Link) -> Vec<egui::Rect> {
    let place = |index| galley.pos_from_cursor(egui::text::CCursor::new(index));
    let mut areas: Vec<egui::Rect> = Vec::new();
    for index in link.chars.clone() {
        let (from, to) = (place(index), place(index + 1));
        // The last character of a row has its end at the start of the next one.
        let right = if to.min.y > from.min.y { galley.size().x } else { to.min.x };
        let area = egui::Rect::from_min_max(from.min, egui::pos2(right.max(from.min.x), from.max.y));
        match areas.last_mut().filter(|last| last.min.y == area.min.y) {
            Some(last) => *last = last.union(area),
            None => areas.push(area),
        }
    }
    areas
}
