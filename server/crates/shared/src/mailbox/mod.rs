//! 邮箱 (mailbox): the per-character inbox of system mails whose attachments
//! (rewards) wait to be claimed, plus the `mailbox.fbs` frames.
//!
//! The state is versioned durable storage inside the player save
//! ([`MailboxState::schema_version`]; unknown versions fail closed in the
//! server's save decoder). Which systems mail their rewards and how a claim
//! grants them live in the server's `mailbox` module; this crate only owns
//! the data and the wire format. Design: `docs/mailbox.md`.
pub mod codec;
mod state;

pub use codec::{
    MailRewardKind, MailRewardView, MailView, MailboxAction, MailboxResult, MailboxStatus,
};
pub use state::{
    Mail, MailAttachment, MailboxState, NewMail, CLAIMED_KEEP_MS, MAX_KEPT_MAILS, MAX_MAILS,
    SCHEMA_VERSION,
};

#[cfg(test)]
mod tests;
