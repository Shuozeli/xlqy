use super::{LogCategory, LogEntry, LogPage};

/// 日志 window intents and the server frames that feed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerLogEvent {
    /// A category button: start over with that category's newest page.
    SelectFilter(LogCategory),
    /// The entry list scrolled so this row is the first visible one; near
    /// the end it asks for the next older page.
    Scroll(usize),
    /// An `S2cPlayerLogPage` answer.
    Page(LogPage),
    /// `S2cPlayerLogAppend` entries, oldest first.
    Append(Vec<LogEntry>),
    /// The session changed: forget the previous character's entries.
    Reset,
}
