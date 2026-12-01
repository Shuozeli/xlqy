//! 邮箱 window and HUD button state (`WindowId::Mailbox`).
//!
//! The server owns every mail and answers each request with one complete
//! `S2cMailboxStatus` (it also pushes one on login and whenever a mail
//! arrives). This module keeps the last status, the selected mail, the list
//! page and the last result line, turns the window's intents into
//! `C2sMailboxRequest`s and projects the window and the HUD button.
//! `crate::mailbox` is the wire-facing model; `xlqy_wire::mailbox` converts
//! the FlatBuffers frames.

mod event;
mod projection;
mod reducer;
mod state;

pub use event::MailboxEvent;
pub use projection::{
    hud_button, mail_time_text, project, MailDetail, MailListRow, MailboxHud, MailboxView,
    NoticeTone, PAGE_ROWS,
};
pub(crate) use reducer::{opened, reduce_event};
pub use state::MailboxState;

#[cfg(test)]
mod tests;
