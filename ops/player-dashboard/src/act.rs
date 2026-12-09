//! The game server's operator lines (`server/crates/server/src/activity_log.rs`):
//!
//! * `[act] "<character>" presence map=".." x=.. y=.. level=.. life=a/b
//!   mana=a/b dead=0|1 cmds="Attack:4,Move:10" [end=1]`: where an online
//!   character is and the client commands it sent since its last line.
//! * `[act] "<character>" chat channel=N to=".." muted=0|1 text=".."`: one
//!   chat line the server admitted.
//!
//! Values are bare tokens or Rust-quoted strings. Chat lines are kept only
//! in memory ([`ChatBuffer`]), never on disk.

use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::activity::split_line;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presence {
    pub ts_ms: i64,
    pub character: String,
    pub map: String,
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub level: Option<i64>,
    pub life: Option<i64>,
    pub life_max: Option<i64>,
    pub mana: Option<i64>,
    pub mana_max: Option<i64>,
    pub dead: bool,
    /// `Attack:4,Move:10`: client commands since the previous line.
    pub commands: String,
    /// The last line of a session.
    pub end: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chat {
    pub ts_ms: i64,
    pub character: String,
    /// `Channel` of schema/protocol/common.fbs: 0 world, 1 map, 2 near,
    /// 3 team, 4 guild, 5 private.
    pub channel: i64,
    pub to: String,
    pub text: String,
    /// The sender may not chat: the server dropped the line silently.
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Presence(Presence),
    Chat(Chat),
}

/// Reads a Rust-quoted string at the start of `text`; returns it and the rest.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut chars = text.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &text[i + 2..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'u' => {
                    let mut hex = String::new();
                    if chars.next()?.1 != '{' {
                        return None;
                    }
                    loop {
                        match chars.next()?.1 {
                            '}' => break,
                            h => hex.push(h),
                        }
                    }
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// `key=value key="quoted value"` → a map.
fn fields(mut text: &str) -> Option<HashMap<String, String>> {
    let mut map = HashMap::new();
    loop {
        text = text.trim_start();
        if text.is_empty() {
            return Some(map);
        }
        let (key, rest) = text.split_once('=')?;
        let (value, rest) = if rest.starts_with('"') {
            quoted(rest)?
        } else {
            let end = rest.find(' ').unwrap_or(rest.len());
            (rest[..end].to_string(), &rest[end..])
        };
        map.insert(key.to_string(), value);
        text = rest;
    }
}

fn pair(value: Option<&String>) -> (Option<i64>, Option<i64>) {
    let Some((a, b)) = value.and_then(|v| v.split_once('/')) else { return (None, None) };
    (a.parse().ok(), b.parse().ok())
}

/// One server log line → an operator line, or None for any other line.
pub fn parse_act(line: &str) -> Option<Act> {
    let (ts_ms, message) = split_line(line)?;
    let rest = message.strip_prefix("[act] ")?;
    let (character, rest) = quoted(rest)?;
    let (kind, rest) = rest.trim_start().split_once(' ').unwrap_or((rest.trim(), ""));
    let f = fields(rest)?;
    let number = |key: &str| f.get(key).and_then(|v| v.parse::<i64>().ok());
    let text = |key: &str| f.get(key).cloned().unwrap_or_default();
    match kind {
        "presence" => {
            let (life, life_max) = pair(f.get("life"));
            let (mana, mana_max) = pair(f.get("mana"));
            Some(Act::Presence(Presence {
                ts_ms,
                character,
                map: text("map"),
                x: number("x"),
                y: number("y"),
                level: number("level"),
                life,
                life_max,
                mana,
                mana_max,
                dead: number("dead") == Some(1),
                commands: text("cmds"),
                end: number("end") == Some(1),
            }))
        }
        "chat" => Some(Act::Chat(Chat {
            ts_ms,
            character,
            channel: number("channel")?,
            to: text("to"),
            text: text("text"),
            muted: number("muted") == Some(1),
        })),
        _ => None,
    }
}

/// The newest chat lines, in memory only. Chat is never written to disk:
/// these lines are gone when the process ends.
#[derive(Debug, Default)]
pub struct ChatBuffer {
    lines: VecDeque<Chat>,
}

impl ChatBuffer {
    /// Lines kept: what the page shows, nothing more.
    pub const KEEP: usize = 500;

    /// Adds a line unless the buffer already holds it (the follow may read a
    /// line again after reconnecting); returns whether it was new.
    pub fn push(&mut self, chat: Chat) -> bool {
        if self.lines.iter().rev().take(Self::KEEP).any(|c| *c == chat) {
            return false;
        }
        let at = self.lines.partition_point(|c| c.ts_ms <= chat.ts_ms);
        self.lines.insert(at, chat);
        while self.lines.len() > Self::KEEP {
            self.lines.pop_front();
        }
        true
    }

    /// The newest `limit` lines, newest first: all of them, or those `name`
    /// said or received privately.
    pub fn newest(&self, name: Option<&str>, limit: usize) -> Vec<Chat> {
        let concerns = |c: &&Chat| match name {
            None => true,
            Some(n) => c.character == n || (c.channel == 5 && c.to == n),
        };
        self.lines.iter().rev().filter(concerns).take(limit).cloned().collect()
    }
}

/// `Attack:4,Move:10` → counts by command.
pub fn commands(text: &str) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for part in text.split(',').filter(|p| !p.is_empty()) {
        if let Some((name, n)) = part.split_once(':') {
            *out.entry(name.to_string()).or_default() += n.parse::<i64>().unwrap_or(0);
        }
    }
    out
}

#[cfg(test)]
mod tests;
