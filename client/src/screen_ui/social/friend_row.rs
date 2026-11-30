//! One 好友列表 row and the note beside the selected row.
//!
//! The selected offline friend shows its inline 好感 (Friend.cpp); the
//! selected online friend shows its client (客户端在线 / 网页端在线) in the
//! same slot. Every online row also carries the client as hover text.
use super::view::{text, TEXT};
use crate::screen_ui::frame::ScreenFrame;
use crate::ui::{FriendEntry, FriendView, UiEvent};
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

/// Rows visible in the source list box.
const VISIBLE_ROWS: usize = 19;

pub(super) fn friend_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    entry: &FriendEntry,
    selected: bool,
    event: UiEvent,
) {
    let hit = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, hit);
    let response = match entry.presence {
        Some(presence) => response.on_hover_text(presence),
        None => response,
    };
    if selected {
        // KmUiListBox highlights only the text column, not the scrollbar.
        ui.painter().rect_filled(
            hit,
            0.0,
            egui::Color32::from_rgba_unmultiplied(51, 140, 191, 89),
        );
    }
    if response.clicked() {
        frame.events.push(event);
    }
    let color = match (entry.online, entry.unread) {
        (true, true) => egui::Color32::from_rgb(0, 250, 250),
        (true, false) => egui::Color32::from_rgb(250, 250, 250),
        (false, true) => egui::Color32::from_rgb(0, 150, 150),
        (false, false) => egui::Color32::from_rgb(150, 150, 150),
    };
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (rect.0 + 2.0, rect.1, rect.2 - 2.0, 12.0),
        &entry.name,
        color,
    );
    frame.record(
        id,
        "window.Friend",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}

/// 好感 for the selected offline friend, or its client while online.
pub(super) fn selected_side_note(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &FriendView,
    list_y: f32,
) {
    let Some((display_index, entry)) = data
        .entries
        .iter()
        .enumerate()
        .find(|(_, entry)| entry.source_index == data.selected)
    else {
        return;
    };
    let Some(row) = display_index
        .checked_sub(data.scroll_start)
        .filter(|row| *row < VISIBLE_ROWS)
    else {
        return;
    };
    let (id, note) = match (entry.online, entry.presence) {
        (false, _) => ("friend.offline-favor", xlqy_core::tr!("好感：{}", entry.favor)),
        (true, Some(presence)) => ("friend.presence", presence.to_owned()),
        (true, None) => return,
    };
    text(
        ui,
        frame,
        id,
        "window.Friend",
        (610.0, list_y + row as f32 * 12.0, 80.0, 12.0),
        &note,
        TEXT,
    );
}
