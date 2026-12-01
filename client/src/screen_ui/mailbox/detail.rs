//! The selected mail: title, sender and arrival time, the body, the
//! attachments as reward pills and 领取 (or 已领取 once claimed).

use bevy_egui::egui::{self, Align2, Stroke};
use xlqy_core::mailbox_window::{MailDetail, MailboxEvent};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

const PAD: f32 = 12.0;
/// Reward pills shown: two columns of three rows.
const PILL_COLUMNS: usize = 2;
const PILL_SLOTS: usize = 6;
const PILL_HEIGHT: f32 = 20.0;
const PILL_GAP: f32 = 4.0;

/// The pill labels: every reward, or the first five and `等N项` when more
/// than fit.
pub(super) fn pill_labels(rewards: &[String]) -> Vec<String> {
    if rewards.len() <= PILL_SLOTS {
        return rewards.to_vec();
    }
    let mut labels = rewards[..PILL_SLOTS - 1].to_vec();
    labels.push(xlqy_core::tr!("等{}项", rewards.len() - (PILL_SLOTS - 1)));
    labels
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, detail: Option<&MailDetail>, src: SourceRect) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, src.3), 10.0 * s, false);
    frame.record("mailbox.detail", PARENT, UiNodeKind::Container, src, Vec::new(), None);
    let Some(detail) = detail else {
        let hint = xlqy_core::tr!("选择左侧邮件查看内容");
        super::centered(ui, frame, "mailbox.detail.hint", src, (hint, 10.5, theme::LABEL_3));
        return;
    };
    let (x, w) = (src.0 + PAD, src.2 - PAD * 2.0);
    let title_src = (x, src.1 + 8.0, w, 18.0);
    glass::text(ui, frame, title_src, (&detail.title, 13.0, theme::LABEL), Align2::LEFT_CENTER);
    let paint = vec![glass::text_trace(&detail.title, "mailbox.detail.title", 13.0, theme::LABEL)];
    frame.record("mailbox.detail.title", "mailbox.detail", UiNodeKind::Text, title_src, paint, None);
    let meta = format!("{} · {}", detail.sender, detail.time);
    glass::label(ui, frame, (x, src.1 + 28.0, w, 14.0), &meta, 9.5, theme::LABEL_2);
    let line_y = src.1 + 46.0;
    ui.painter().line_segment(
        [frame.rect(x, line_y, 0.0, 0.0).min, frame.rect(x + w, line_y, 0.0, 0.0).min],
        Stroke::new(1.0, theme::SEPARATOR),
    );
    glass::paragraph(ui, frame, (x, src.1 + 52.0, w, 108.0), (&detail.body, 10.0, theme::LABEL));
    attachments(ui, frame, detail, (x, src.1 + 166.0, w, src.3 - 166.0));
}

/// 附件: the reward pills and the 领取 button under them.
fn attachments(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, detail: &MailDetail, src: SourceRect) {
    let s = frame.plane.scale;
    let heading = if detail.rewards.is_empty() { xlqy_core::tr!("无附件") } else { xlqy_core::tr!("附件") };
    glass::label(ui, frame, (src.0, src.1, src.2, 14.0), heading, 10.0, theme::LABEL_2);
    let pill_w = (src.2 - PILL_GAP * (PILL_COLUMNS - 1) as f32) / PILL_COLUMNS as f32;
    let ink = if detail.claimable { theme::LABEL } else { theme::LABEL_3 };
    for (index, label) in pill_labels(&detail.rewards).iter().enumerate() {
        let column = (index % PILL_COLUMNS) as f32;
        let row = (index / PILL_COLUMNS) as f32;
        let pill = (src.0 + column * (pill_w + PILL_GAP), src.1 + 18.0 + row * (PILL_HEIGHT + PILL_GAP), pill_w, PILL_HEIGHT);
        let rect = frame.rect(pill.0, pill.1, pill.2, pill.3);
        glass::paint_capsule(ui.painter(), rect, PILL_HEIGHT * 0.5 * s, theme::PILL_NEUTRAL);
        glass::text(ui, frame, (pill.0 + 8.0, pill.1, pill.2 - 16.0, pill.3), (label, 9.5, ink), Align2::CENTER_CENTER);
        let paint = vec![glass::text_trace(label, "mailbox.detail.reward", 9.5, ink)];
        frame.record(format!("mailbox.detail.reward.{index}"), "mailbox.detail", UiNodeKind::Text, pill, paint, None);
    }
    if detail.rewards.is_empty() {
        return;
    }
    let button = (src.0 + src.2 - 112.0, src.1 + src.3 - 34.0, 112.0, 26.0);
    let place = Place { parent: "mailbox.detail", id: "mailbox.claim", src: button };
    let (text, style) = if detail.claimable {
        (xlqy_core::tr!("领取"), Capsule::Primary)
    } else {
        (xlqy_core::tr!("已领取"), Capsule::Neutral)
    };
    let claim = UiEvent::Mailbox(MailboxEvent::Claim(detail.id));
    glass::capsule_button(ui, frame, place, (text, "mailbox.claim", style), detail.claimable, claim);
}
