//! 邮箱 view: the HUD button's attention flag and counts, and the mail list
//! (newest first) with each mail's attachments as label text.
//!
//! One flat, read-only class (parallel arrays instead of row classes) keeps
//! the wasm-bindgen glue small. Mail ids and times cross as JS numbers
//! (f64): ids are per-character counters and times Unix milliseconds, both
//! far below 2^53.

use crate::game::MailboxState;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Joins a mail's attachment labels in `mail_rewards`.
pub const REWARD_SEPARATOR: &str = "、";

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct MailboxView {
    /// A status has arrived (false until the first answer or push).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub loaded: bool,
    /// A request is in flight.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub pending: bool,
    /// Rewards wait or mail is unread: the HUD button blinks.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub attention: bool,
    /// Mails whose attachments wait to be claimed.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub unclaimed: u32,
    /// Mails not opened yet.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub unread: u32,
    /// Wire `MailboxResult` of the last answer (0 for a plain status).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub result: u8,
    /// The last request's answer (empty for a plain status or a push).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub message: String,
    /// Mails, newest first: id, title, body, sender, arrival (Unix ms),
    /// read / claimed / claimable (1/0), attachments (labels joined with
    /// `REWARD_SEPARATOR`, empty when none).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_ids: Vec<f64>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_titles: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_bodies: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_senders: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_sent_ms: Vec<f64>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_read: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_claimed: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_claimable: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub mail_rewards: Vec<String>,
}

pub fn project_mailbox(state: &MailboxState) -> MailboxView {
    let Some(status) = state.status() else {
        return MailboxView {
            pending: state.pending(),
            ..MailboxView::default()
        };
    };
    let mails = &status.mails;
    MailboxView {
        loaded: true,
        pending: state.pending(),
        attention: status.attention(),
        unclaimed: u32::from(status.unclaimed),
        unread: u32::from(status.unread),
        result: status.result,
        message: status.message.clone(),
        mail_ids: mails.iter().map(|m| m.id as f64).collect(),
        mail_titles: mails.iter().map(|m| m.title.clone()).collect(),
        mail_bodies: mails.iter().map(|m| m.body.clone()).collect(),
        mail_senders: mails.iter().map(|m| m.sender.clone()).collect(),
        mail_sent_ms: mails.iter().map(|m| m.sent_ms as f64).collect(),
        mail_read: mails.iter().map(|m| u8::from(m.read)).collect(),
        mail_claimed: mails.iter().map(|m| u8::from(m.claimed)).collect(),
        mail_claimable: mails.iter().map(|m| u8::from(m.claimable())).collect(),
        mail_rewards: mails
            .iter()
            .map(|m| {
                m.rewards
                    .iter()
                    .map(|r| r.label())
                    .collect::<Vec<_>>()
                    .join(REWARD_SEPARATOR)
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
