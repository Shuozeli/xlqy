//! What was said in the last days, kept on the player's own computer only.
//! Talk and GM lines are kept; loot and system lines are not.
//!
//! The stored form is one line of text per chat line, fields separated by
//! tabs: owner, unix seconds, month, day, minute of the day, channel, from,
//! to, text. A line that cannot be read is left out.
use std::collections::VecDeque;
use std::sync::Arc;

use super::{tab_of, ChatTab};
use crate::chat_route::chat_channel;
use crate::ChatLine;

pub const HISTORY_DAYS: u64 = 7;
/// Of all characters together.
pub const HISTORY_LINES: usize = 5000;
const SECONDS_PER_DAY: u64 = 86_400;

/// The player's own clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// Seconds since 1970, to tell how old a line is.
    pub unix: u64,
    pub month: u8,
    pub day: u8,
    pub minute_of_day: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PastLine {
    /// The character that saw the line.
    pub owner: String,
    pub at: Moment,
    pub line: ChatLine,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatHistory {
    // Shared, so that copying the window's state stays cheap.
    lines: Arc<VecDeque<PastLine>>,
    /// The lines before this one are not in the running log.
    past: usize,
    changed: bool,
}

/// Whether a line is talk that is worth keeping.
fn is_kept(line: &ChatLine) -> bool {
    match tab_of(line) {
        None | Some(ChatTab::Loot) => false,
        Some(ChatTab::System) => line.channel == chat_channel::GM,
        Some(_) => true,
    }
}

impl ChatHistory {
    pub(super) fn record(&mut self, owner: &str, line: &ChatLine, at: Moment) {
        if owner.is_empty() || !is_kept(line) {
            return;
        }
        let line = ChatLine { serial: 0, ..line.clone() };
        Arc::make_mut(&mut self.lines).push_back(PastLine { owner: owner.to_owned(), at, line });
        self.changed = true;
        self.drop_old(at.unix);
    }

    fn drop_old(&mut self, now: u64) {
        let limit = now.saturating_sub(HISTORY_DAYS * SECONDS_PER_DAY);
        while self
            .lines
            .front()
            .is_some_and(|line| line.at.unix < limit || self.lines.len() > HISTORY_LINES)
        {
            Arc::make_mut(&mut self.lines).pop_front();
            self.past = self.past.saturating_sub(1);
            self.changed = true;
        }
    }

    /// The running log starts anew: everything so far is past.
    pub(super) fn close_log(&mut self) {
        self.past = self.lines.len();
    }

    pub(super) fn clear(&mut self) {
        *self = Self { changed: true, ..Self::default() };
    }

    /// What `owner` saw before the running log, oldest first.
    pub fn past<'a>(&'a self, owner: &'a str) -> impl DoubleEndedIterator<Item = &'a PastLine> {
        self.lines.iter().take(self.past).filter(move |line| line.owner == owner)
    }

    /// The text to store when something changed since the last call; an empty
    /// text means that nothing is left to keep.
    pub fn take_changed(&mut self) -> Option<String> {
        std::mem::take(&mut self.changed).then(|| encode(&self.lines))
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn has_changed(&self) -> bool {
        self.changed
    }

    /// Take over what was stored by an earlier run.
    pub fn restore(&mut self, stored: &str, now: u64) {
        self.lines = Arc::new(stored.lines().filter_map(decode).collect());
        self.changed = false;
        self.drop_old(now);
        self.close_log();
    }
}

fn encode(lines: &VecDeque<PastLine>) -> String {
    let mut out = String::new();
    for PastLine { owner, at, line } in lines {
        let fields = [
            escape(owner),
            at.unix.to_string(),
            at.month.to_string(),
            at.day.to_string(),
            at.minute_of_day.to_string(),
            line.channel.to_string(),
            escape(&line.from),
            escape(&line.to),
            escape(&line.text),
        ];
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    out
}

fn decode(raw: &str) -> Option<PastLine> {
    let fields: Vec<&str> = raw.split('\t').collect();
    let [owner, unix, month, day, minute, channel, from, to, text] = fields.as_slice() else {
        return None;
    };
    Some(PastLine {
        owner: unescape(owner),
        at: Moment {
            unix: unix.parse().ok()?,
            month: month.parse().ok()?,
            day: day.parse().ok()?,
            minute_of_day: minute.parse().ok().filter(|minute| *minute < 24 * 60)?,
        },
        line: ChatLine {
            channel: channel.parse().ok()?,
            from: unescape(from),
            to: unescape(to),
            text: unescape(text),
            ..ChatLine::default()
        },
    })
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            out.push(char);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
