//! Operator activity log: `[act]` lines in the server log for the player
//! dashboard (`ops/player-dashboard`), which follows the journal.
//!
//! * `presence`: where an online character is and what it does: map,
//!   position, level, life and mana, and the client commands it sent since
//!   the last line. Written every [`PRESENCE_EVERY`] while anything changed,
//!   every [`PRESENCE_IDLE_EVERY`] otherwise, and once more with `end=1`
//!   when the session ends.
//! * `chat`: each chat line a player sent that the server admitted. Slash
//!   commands are never logged.
//!
//! A line is `[act] "<character>" <kind> key=value ...`, where a value is a
//! bare token or a Rust-quoted string. The log only watches: nothing here
//! changes the game.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use xlqy3_shared::models::PlayerState;

/// Presence while the character moves, fights or sends commands.
pub(crate) const PRESENCE_EVERY: Duration = Duration::from_secs(5);
/// Presence while nothing changes.
pub(crate) const PRESENCE_IDLE_EVERY: Duration = Duration::from_secs(60);

/// What a presence line reports, to notice a change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    map: String,
    x: u16,
    y: u16,
    level: u8,
    life: i32,
    life_max: i32,
    mana: i32,
    mana_max: i32,
    dead: bool,
}

impl Snapshot {
    fn of(player: &PlayerState) -> Snapshot {
        Snapshot {
            map: player.map.clone(),
            x: player.x,
            y: player.y,
            level: player.level,
            life: player.life,
            life_max: player.life_max,
            mana: player.mana,
            mana_max: player.mana_max,
            dead: player.dead,
        }
    }

    fn same_as(&self, player: &PlayerState) -> bool {
        self.map == player.map
            && (self.x, self.y, self.level, self.dead)
                == (player.x, player.y, player.level, player.dead)
            && (self.life, self.life_max, self.mana, self.mana_max)
                == (player.life, player.life_max, player.mana, player.mana_max)
    }
}

/// One session's presence lines.
#[derive(Debug, Default)]
pub(crate) struct Presence {
    /// Client commands since the last line, by kind (`C2sMsg::name`).
    commands: BTreeMap<&'static str, u32>,
    last: Option<(Instant, Snapshot)>,
}

impl Presence {
    pub(crate) fn new() -> Presence {
        Presence::default()
    }

    /// Counts one client command for the next line.
    pub(crate) fn command(&mut self, name: &'static str) {
        *self.commands.entry(name).or_default() += 1;
    }

    /// The presence line due at `now`, if any.
    pub(crate) fn due(&mut self, player: &PlayerState, now: Instant) -> Option<String> {
        let wait = match &self.last {
            None => Duration::ZERO,
            Some((_, last)) if !self.commands.is_empty() || !last.same_as(player) => PRESENCE_EVERY,
            Some(_) => PRESENCE_IDLE_EVERY,
        };
        if self
            .last
            .as_ref()
            .is_some_and(|(at, _)| now.duration_since(*at) < wait)
        {
            return None;
        }
        Some(self.line(player, now, false))
    }

    /// The last line of a session.
    pub(crate) fn finish(&mut self, player: &PlayerState, now: Instant) -> String {
        self.line(player, now, true)
    }

    fn line(&mut self, player: &PlayerState, now: Instant, end: bool) -> String {
        let commands = std::mem::take(&mut self.commands);
        let snapshot = Snapshot::of(player);
        let mut line = format!(
            "[act] {:?} presence map={:?} x={} y={} level={} life={}/{} mana={}/{} dead={}",
            player.name,
            snapshot.map,
            snapshot.x,
            snapshot.y,
            snapshot.level,
            snapshot.life,
            snapshot.life_max,
            snapshot.mana,
            snapshot.mana_max,
            u8::from(snapshot.dead),
        );
        let commands: Vec<String> = commands
            .iter()
            .map(|(name, n)| format!("{name}:{n}"))
            .collect();
        let _ = write!(line, " cmds={:?}", commands.join(","));
        if end {
            line.push_str(" end=1");
        }
        self.last = Some((now, snapshot));
        line
    }
}

/// Writes one presence line to the server log.
pub(crate) fn log(line: &str) {
    tracing::info!("{line}");
}

/// The line of one admitted chat message. `muted`: the sender may not chat
/// (the server drops the line silently).
pub(crate) fn chat_line(character: &str, channel: u8, to: &str, text: &str, muted: bool) -> String {
    format!(
        "[act] {character:?} chat channel={channel} to={to:?} muted={} text={text:?}",
        u8::from(muted)
    )
}

/// Logs one admitted chat message, unless it is a slash command.
/// Out of line: the chat handler is part of one of the largest async state
/// machines of the server.
#[inline(never)]
pub(crate) fn chat(character: &str, channel: u8, to: &str, text: &str, muted: bool) {
    if !text.trim_start().starts_with('/') {
        log(&chat_line(character, channel, to, text, muted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> PlayerState {
        let mut player = PlayerState {
            name: "甲\"侠".into(),
            map: "杭州城".into(),
            ..PlayerState::default()
        };
        (player.x, player.y, player.level) = (100, 200, 12);
        (player.life, player.life_max, player.mana, player.mana_max) = (80, 100, 5, 50);
        player
    }

    #[test]
    fn first_presence_is_due_at_once_with_the_commands_so_far() {
        // Arrange
        let mut presence = Presence::new();
        presence.command("Move");
        presence.command("Attack");
        presence.command("Move");
        // Act
        let line = presence.due(&player(), Instant::now());
        // Assert
        assert_eq!(
            line.as_deref(),
            Some(
                r#"[act] "甲\"侠" presence map="杭州城" x=100 y=200 level=12 life=80/100 mana=5/50 dead=0 cmds="Attack:1,Move:2""#
            )
        );
    }

    #[test]
    fn a_change_is_reported_after_the_short_wait_and_stillness_after_the_long_one() {
        // Arrange
        let mut presence = Presence::new();
        let mut p = player();
        let start = Instant::now();
        presence.due(&p, start).unwrap();
        // Act
        let still_soon = presence.due(&p, start + PRESENCE_EVERY);
        let still_later = presence.due(&p, start + PRESENCE_IDLE_EVERY);
        p.x += 1;
        let moved_soon = presence.due(&p, start + PRESENCE_IDLE_EVERY + Duration::from_secs(1));
        let moved_later = presence.due(&p, start + PRESENCE_IDLE_EVERY + PRESENCE_EVERY);
        // Assert
        assert!(still_soon.is_none());
        assert!(still_later.is_some());
        assert!(moved_soon.is_none());
        assert!(moved_later.unwrap().contains(" x=101 "));
    }

    #[test]
    fn the_last_line_marks_the_end_and_empties_the_commands() {
        // Arrange
        let mut presence = Presence::new();
        presence.command("Chat");
        // Act
        let line = presence.finish(&player(), Instant::now());
        // Assert
        assert!(line.ends_with(r#" cmds="Chat:1" end=1"#), "{line}");
        assert!(presence.commands.is_empty());
    }

    #[test]
    fn chat_lines_quote_every_free_text() {
        // Act
        let line = chat_line("甲", 5, "乙 \"丙\"", "你好 world=1\n", false);
        // Assert
        assert_eq!(
            line,
            r#"[act] "甲" chat channel=5 to="乙 \"丙\"" muted=0 text="你好 world=1\n""#
        );
    }
}
