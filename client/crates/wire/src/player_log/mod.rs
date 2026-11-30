//! `player_log.fbs` ⇄ `xlqy_core::player_log`: 日志 page requests out,
//! pages and live appends in.

mod codec;

pub use codec::{decode_player_log_frame, encode_player_log_request, is_player_log_kind, LogFrame};

#[cfg(test)]
mod tests;
