mod interaction;
mod local_system;
mod stat_lines;
mod update;
pub(crate) mod wording;

pub use interaction::record_interaction_rejection;
pub use stat_lines::{set_exp_line_minimum, StatBaseline};
pub use update::{log_chat_notice, push_line_of, push_system_line, record_local_rejection, record_rejection};
pub use wording::{EMPTY_REASON_MESSAGE, UNKNOWN_REASON_MESSAGE};

/// Chinese presentation of a server rejection or system reason code. Every
/// client surface that shows a server reason routes it through here.
pub fn rejection_message(reason: &str) -> String {
    wording::message(reason)
}

#[cfg(test)]
mod tests;
