//! 日志: the character's server-kept event log (newest 1,000 entries).
//!
//! The server owns the log and builds each line; clients page it newest
//! first (cursor + optional category) and receive new entries live. This
//! module holds the typed entries and the paging state shared by every
//! client, and the desktop window's scroll state, events and projection;
//! `xlqy_wire::player_log` converts the FlatBuffers frames.

mod event;
mod model;
mod projection;
mod reducer;
mod store;
mod window;

pub use event::PlayerLogEvent;
pub use model::{LogCategory, LogEntry, LogPage};
pub use projection::{log_time_text, PlayerLogRow, PlayerLogView};
pub(crate) use reducer::{opened, reduce_event};
pub use store::{LogRequest, PlayerLog, LOG_CAPACITY, LOG_PAGE_SIZE};
pub use window::{PlayerLogWindow, LOG_VISIBLE_ROWS};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
