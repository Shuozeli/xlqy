//! The 邮箱 mail list: one card per mail of the current page (title,
//! arrival time, a blue dot while unread, an amber gift while attachments
//! wait) and the ‹ n/m › pager under it.

use bevy_egui::egui::{self, Align2};
use xlqy_core::mailbox_window::{MailListRow, MailboxEvent, MailboxView, PAGE_ROWS};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

/// Width of the list column.
pub(super) const WIDTH: f32 = 176.0;
const ROW_HEIGHT: f32 = 36.0;
const ROW_GAP: f32 = 3.0;

/// Source rect of list row `index` of the page inside `src`.
pub(super) fn row_rect(src: SourceRect, index: usize) -> SourceRect {
    (src.0, src.1 + index as f32 * (ROW_HEIGHT + ROW_GAP), src.2, ROW_HEIGHT)
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &MailboxView, src: SourceRect) {
    frame.record("mailbox.list", PARENT, UiNodeKind::Container, src, Vec::new(), None);
    for (index, row) in view.rows.iter().enumerate().take(PAGE_ROWS) {
        draw_row(ui, frame, row, row_rect(src, index));
    }
    if view.pages > 1 {
        pager(ui, frame, view, (src.0, src.1 + src.3 - 20.0, src.2, 20.0));
    }
}

fn draw_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, row: &MailListRow, src: SourceRect) {
    let s = frame.plane.scale;
    let id = format!("mailbox.row.{}", row.id);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let response = frame.interact(ui, &id, rect);
    if row.selected {
        fx::paint_glass_surface(ui.painter(), rect, 8.0 * s, theme::THUMB_BG, theme::GLASS_EDGE, theme::GLASS_SPECULAR, 0.9);
    } else {
        fx::paint_ios_card(ui.painter(), rect, 8.0 * s, response.hovered());
    }
    if row.unread {
        let dot = frame.rect(src.0 + 7.0, src.1 + 11.0, 0.0, 0.0).min;
        ui.painter().circle_filled(dot, 2.6 * s, theme::IOS_BLUE);
    }
    let title_ink = if row.unread || row.selected { theme::LABEL } else { theme::LABEL_2 };
    let text_w = src.2 - 40.0;
    glass::text(ui, frame, (src.0 + 14.0, src.1 + 3.0, text_w, 16.0), (&row.title, 10.5, title_ink), Align2::LEFT_CENTER);
    glass::text(ui, frame, (src.0 + 14.0, src.1 + 19.0, text_w, 13.0), (&row.time, 9.0, theme::LABEL_3), Align2::LEFT_CENTER);
    if row.claimable {
        let gift = frame.rect(src.0 + src.2 - 14.0, src.1 + src.3 * 0.5, 0.0, 0.0).min;
        fx::paint_reward_glyph(ui.painter(), gift, 7.0 * s, false, true);
    }
    if response.clicked() {
        frame.events.push(UiEvent::Mailbox(MailboxEvent::Select(row.id)));
    }
    let mut paint = vec![
        glass::text_trace(&row.title, "mailbox.row.title", 10.5, title_ink),
        glass::text_trace(&row.time, "mailbox.row.time", 9.0, theme::LABEL_3),
    ];
    if row.unread {
        paint.push(glass::text_trace("unread", "mailbox.row.mark", 0.0, theme::IOS_BLUE));
    }
    if row.claimable {
        paint.push(glass::text_trace("claimable", "mailbox.row.mark", 0.0, theme::IOS_ORANGE));
    }
    frame.record(id, "mailbox.list", UiNodeKind::Button, src, paint, Some("typed_ui_event"));
}

/// ‹ page/pages ›.
fn pager(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &MailboxView, src: SourceRect) {
    let page = |page: usize| UiEvent::Mailbox(MailboxEvent::Page(page));
    let prev = Place { parent: "mailbox.list", id: "mailbox.page.prev", src: (src.0, src.1, 32.0, src.3) };
    glass::capsule_button(ui, frame, prev, ("‹", "mailbox.page", Capsule::Neutral), view.page > 0, page(view.page.saturating_sub(1)));
    let label = format!("{}/{}", view.page + 1, view.pages);
    super::centered(ui, frame, "mailbox.page", (src.0 + 32.0, src.1, src.2 - 64.0, src.3), (&label, 10.0, theme::LABEL_2));
    let next = Place { parent: "mailbox.list", id: "mailbox.page.next", src: (src.0 + src.2 - 32.0, src.1, 32.0, src.3) };
    let last = view.pages.saturating_sub(1);
    glass::capsule_button(ui, frame, next, ("›", "mailbox.page", Capsule::Neutral), view.page < last, page(view.page + 1));
}
