//! 邮箱 window (`WindowId::Mailbox`, design `docs/mailbox.md` §4) in the
//! 活动中心 glass style (`screen_ui::glass`): the mail list on the left
//! (unread and claimable marks, pages of `PAGE_ROWS`), the selected mail's
//! body, sender and attachments with 领取 on the right, and 一键领取 /
//! 删除已读 in the footer. Every server answer's result line shows above the
//! footer. The server owns the mails; this only paints the projection and
//! emits typed `MailboxEvent`s.

mod detail;
mod list;

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, CornerRadius, Pos2, Stroke};
use xlqy_core::mailbox_window::{MailboxEvent, MailboxView, NoticeTone};
use xlqy_core::{UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// The window's semantic id; its controls are `mailbox.*`.
pub(crate) const PARENT: &str = "mailbox";
/// The sheet in the 800x600 source plane, left of the HUD's minimap /
/// shortcut / 邮箱 button cluster.
pub(crate) const SHEET: SourceRect = (40.0, 56.0, 500.0, 420.0);
const PAD: f32 = 16.0;
/// List and detail share this band under the header.
const CONTENT: SourceRect = (SHEET.0 + 14.0, SHEET.1 + 50.0, SHEET.2 - 28.0, 292.0);

fn event(event: MailboxEvent) -> UiEvent {
    UiEvent::Mailbox(event)
}

/// A closed envelope: the header icon.
fn envelope_glyph(painter: &egui::Painter, center: Pos2, r: f32, ink: egui::Color32) {
    let body = egui::Rect::from_center_size(center, egui::vec2(r * 2.0, r * 1.4));
    let stroke = Stroke::new((r * 0.18).max(1.0), ink);
    painter.rect_stroke(body, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
    let flap = Pos2::new(center.x, center.y + r * 0.1);
    painter.line_segment([body.left_top(), flap], stroke);
    painter.line_segment([flap, body.right_top()], stroke);
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: Option<&MailboxView>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(view) = view else {
        return;
    };
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new("xlqy.screen.mailbox".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(sheet.min)
        .default_size(sheet.size())
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, view, sheet);
        });
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &MailboxView, sheet: egui::Rect) {
    frame.claim_surface(ui, PARENT, sheet);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, SHEET, Vec::new(), Some("screen_input_capture"));
    glass::paint_sheet(ui, frame, SHEET);
    let subtitle = if view.loaded {
        xlqy_core::tr!("待领取 {} · 未读 {}", view.unclaimed, view.unread)
    } else {
        xlqy_core::tr!("正在读取邮件…").to_owned()
    };
    let header = glass::Header {
        parent: PARENT,
        window: SHEET,
        icon: Some(envelope_glyph),
        title: xlqy_core::tr!("邮箱"),
        subtitle: (&subtitle, if view.unclaimed > 0 { theme::IOS_ORANGE } else { theme::LABEL_2 }),
        close_id: "mailbox.close",
        close: UiEvent::CloseWindow(WindowId::Mailbox),
        guide: Some(xlqy_core::guide_links::GuideTopic::Mailbox),
    };
    glass::header(ui, frame, header);

    if view.loaded && view.total > 0 {
        list::draw(ui, frame, view, (CONTENT.0, CONTENT.1, list::WIDTH, CONTENT.3));
        let detail_x = CONTENT.0 + list::WIDTH + 10.0;
        let detail_src = (detail_x, CONTENT.1, CONTENT.0 + CONTENT.2 - detail_x, CONTENT.3);
        detail::draw(ui, frame, view.detail.as_ref(), detail_src);
    } else {
        let text = if view.loaded { xlqy_core::tr!("暂无邮件") } else { xlqy_core::tr!("正在读取邮件…") };
        centered(ui, frame, "mailbox.empty", CONTENT, (text, 12.0, theme::LABEL_2));
    }
    notice(ui, frame, view);
    footer(ui, frame, view);
}

/// One centred line in `src`, traced as `id`.
pub(super) fn centered(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, id: &str, src: SourceRect, (text, size, color): (&str, f32, egui::Color32)) {
    glass::text(ui, frame, src, (text, size, color), Align2::CENTER_CENTER);
    let paint = vec![glass::text_trace(text, id, size, color)];
    frame.record(id, PARENT, UiNodeKind::Text, src, paint, None);
}

/// The last result line (`S2cMailboxStatus::message`), toned by its result.
fn notice(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, view: &MailboxView) {
    if view.notice.is_empty() {
        return;
    }
    let (fill, ink) = match view.notice_tone {
        NoticeTone::Success => (theme::IOS_GREEN_SOFT, theme::IOS_GREEN),
        NoticeTone::Failure => (theme::IOS_RED_SOFT, theme::IOS_RED),
        NoticeTone::Info => (theme::WELL_BG, theme::LABEL),
    };
    let src = (SHEET.0 + PAD, SHEET.1 + SHEET.3 - 72.0, SHEET.2 - PAD * 2.0, 22.0);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter().rect_filled(rect, CornerRadius::same((7.0 * frame.plane.scale) as u8), fill);
    let text = (src.0 + 12.0, src.1, src.2 - 24.0, src.3);
    glass::text(ui, frame, text, (&view.notice, 10.0, ink), Align2::LEFT_CENTER);
    let paint = vec![glass::text_trace(&view.notice, "mailbox.notice", 10.0, ink)];
    frame.record("mailbox.notice", PARENT, UiNodeKind::Text, src, paint, None);
}

/// 共 N 封, 兑换礼包码, 一键领取 and 删除已读.
fn footer(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &MailboxView) {
    let (x, w) = (SHEET.0 + PAD, SHEET.2 - PAD * 2.0);
    let line_y = SHEET.1 + SHEET.3 - 46.0;
    ui.painter().line_segment(
        [frame.rect(x, line_y, 0.0, 0.0).min, frame.rect(x + w, line_y, 0.0, 0.0).min],
        Stroke::new(1.0, theme::SEPARATOR),
    );
    let y = SHEET.1 + SHEET.3 - 38.0;
    let total = xlqy_core::tr!("共 {} 封", view.total);
    glass::label(ui, frame, (x, y, 80.0, 26.0), &total, 10.0, theme::LABEL_2);
    let place = Place { parent: PARENT, id: "mailbox.gift-code", src: (x + w - 388.0, y, 124.0, 26.0) };
    let label = (xlqy_core::tr!("兑换礼包码"), "mailbox.action", Capsule::Neutral);
    glass::capsule_button(ui, frame, place, label, true, event(MailboxEvent::GiftCode));
    let place = Place { parent: PARENT, id: "mailbox.claim-all", src: (x + w - 256.0, y, 124.0, 26.0) };
    let label = (xlqy_core::tr!("一键领取"), "mailbox.action", Capsule::Primary);
    glass::capsule_button(ui, frame, place, label, view.can_claim_all, event(MailboxEvent::ClaimAll));
    let place = Place { parent: PARENT, id: "mailbox.delete-read", src: (x + w - 124.0, y, 124.0, 26.0) };
    let label = (xlqy_core::tr!("删除已读"), "mailbox.action", Capsule::Neutral);
    glass::capsule_button(ui, frame, place, label, view.can_delete_read, event(MailboxEvent::DeleteRead));
}
