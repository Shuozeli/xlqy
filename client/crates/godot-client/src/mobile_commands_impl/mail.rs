//! Mail and messages to the staff.

use super::{Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "level_tip_close" => {
            crate::runtime::inbox::LEVEL_UP_TIP
                .lock()
                .unwrap()
                .dismiss();
        }
        "mail_open" => {
            ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Mailbox));
        }
        "mail_select" => {
            if let Ok(id) = cmd.arg.parse::<u64>() {
                ui_events.push(ui::UiEvent::Mailbox(
                    xlqy_core::mailbox_window::MailboxEvent::Select(id),
                ));
            }
        }
        "mail_claim" => {
            if let Ok(id) = cmd.arg.parse::<u64>() {
                ui_events.push(ui::UiEvent::Mailbox(
                    xlqy_core::mailbox_window::MailboxEvent::Claim(id),
                ));
            }
        }
        "mail_page" => {
            if let Ok(page) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::Mailbox(
                    xlqy_core::mailbox_window::MailboxEvent::Page(page),
                ));
            }
        }
        "mail_claim_all" => {
            ui_events.push(ui::UiEvent::Mailbox(
                xlqy_core::mailbox_window::MailboxEvent::ClaimAll,
            ));
        }
        "mail_del_read" => {
            ui_events.push(ui::UiEvent::Mailbox(
                xlqy_core::mailbox_window::MailboxEvent::DeleteRead,
            ));
        }
        "feedback_open" => {
            ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Feedback));
        }
        "feedback_edit" => {
            let edit = xlqy_core::feedback::FeedbackEvent::Edit(cmd.arg.clone());
            ui_events.push(ui::UiEvent::Feedback(edit));
        }
        "feedback_send" => {
            let send = xlqy_core::feedback::FeedbackEvent::Send {
                details: cmd.arg.clone(),
            };
            ui_events.push(ui::UiEvent::Feedback(send));
        }
        "mail_gift_code" => {
            ui_events.push(ui::UiEvent::Mailbox(
                xlqy_core::mailbox_window::MailboxEvent::GiftCode,
            ));
        }
        _ => return Some(cmd),
    }
    None
}
