//! Players' 问题反馈 (`docs/feedback.md`): read from `feedback.sqlite3` on the
//! game host, held in memory, listed for the page.
//!
//! The reports stay on the game host: this service never writes their text,
//! account or character into its own SQLite file. It keeps the newest
//! `MAX_HELD` in memory and reads them again when it starts. Its file holds
//! only the operator's triage (`store.rs`, `feedback_triage`).

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};

use crate::collect::{as_owner, records, sh_quote, sqlite_command, unhex, Remote};

/// The one source there is: the game's own window.
pub const GAME: &str = "game";
const FILE_NAME: &str = "feedback.sqlite3";
pub const MAX_HELD: usize = 500;
pub const MAX_NOTE_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    New,
    Investigating,
    Fixed,
    NotABug,
    Duplicate,
}

impl State {
    /// The name stored in the history database.
    pub fn as_str(self) -> &'static str {
        match self {
            State::New => "new",
            State::Investigating => "investigating",
            State::Fixed => "fixed",
            State::NotABug => "not_a_bug",
            State::Duplicate => "duplicate",
        }
    }

    pub fn parse(name: &str) -> Option<State> {
        [State::New, State::Investigating, State::Fixed, State::NotABug, State::Duplicate]
            .into_iter()
            .find(|state| state.as_str() == name)
    }
}

/// One report as the player sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub source: &'static str,
    pub id: i64,
    pub at_ms: i64,
    pub account: String,
    pub character: String,
    pub level: i64,
    pub map: String,
    pub x: i64,
    pub y: i64,
    pub text: String,
    pub details: String,
}

/// What the operator decided about one report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Triage {
    /// The report's own time. A feedback file made anew counts from 1 again,
    /// and an old decision must not land on another player's report.
    pub report_ms: i64,
    pub state: State,
    pub note: String,
    pub changed_ms: i64,
}

/// The triage of `report`, if there is any.
pub fn triage_of<'a>(report: &Report, triage: &'a HashMap<i64, Triage>) -> Option<&'a Triage> {
    triage.get(&report.id).filter(|t| t.report_ms == report.at_ms)
}

// ---- reading ----------------------------------------------------------------

/// `feedback.sqlite3` in the folder of the save, where the server puts it.
pub fn beside_the_save(save: &str) -> String {
    Path::new(save).with_file_name(FILE_NAME).to_string_lossy().into_owned()
}

/// Prints the reports after `after`, newest first, and how many there are.
/// Prints nothing when the file is missing or still empty: the server makes
/// it with the first report. The words of players travel as hex, so no
/// character in them can be taken for a separator.
fn read_command(owner: Option<&str>, path: &str, after: i64) -> String {
    let sql = format!(
        "SELECT 'F', id, at_ms, hex(account), hex(character), level, hex(map), x, y, hex(text), hex(details) \
         FROM feedback WHERE id > {after} ORDER BY id DESC LIMIT {MAX_HELD}; \
         SELECT 'N', count(*) FROM feedback;"
    );
    format!("{}test ! -s {} || {}", as_owner(owner), sh_quote(path), sqlite_command(owner, path, &sql))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Newest first.
    pub reports: Vec<Report>,
    /// Every report in the file.
    pub total: i64,
}

/// The reports after `after`, or `None` while the file is not there.
pub async fn read(remote: &impl Remote, owner: Option<&str>, path: &str, after: i64) -> Result<Option<Read>> {
    parse(&remote.run(&read_command(owner, path, after)).await?)
}

fn parse(text: &str) -> Result<Option<Read>> {
    let (mut reports, mut total) = (Vec::new(), None);
    for fields in records(text) {
        let number = |i: usize| fields[i].trim().parse::<i64>().with_context(|| format!("feedback field {i} is not a number"));
        let text = |i: usize| unhex(fields[i]).with_context(|| format!("feedback field {i}"));
        match fields[0].trim() {
            "F" => {
                ensure!(fields.len() == 11, "feedback row has {} fields, expected 11", fields.len());
                reports.push(Report {
                    source: GAME,
                    id: number(1)?,
                    at_ms: number(2)?,
                    account: text(3)?,
                    character: text(4)?,
                    level: number(5)?,
                    map: text(6)?,
                    x: number(7)?,
                    y: number(8)?,
                    text: text(9)?,
                    details: text(10)?,
                });
            }
            "N" => {
                ensure!(fields.len() == 2, "feedback count row has {} fields, expected 2", fields.len());
                total = Some(number(1)?);
            }
            _ => bail!("unknown feedback row"),
        }
    }
    ensure!(total.is_some() || reports.is_empty(), "the feedback read ended early");
    Ok(total.map(|total| Read { reports, total }))
}

// ---- holding ----------------------------------------------------------------

/// The reports in memory, and how the last read went.
#[derive(Debug, Default)]
pub struct Inbox {
    /// Newest first, at most `MAX_HELD`.
    pub reports: Vec<Report>,
    pub total: i64,
    pub no_file: bool,
    pub read_ok_ms: Option<i64>,
    /// Why the last read failed (empty when it worked).
    pub error: String,
    /// Grows with every change, also over a restart: it starts at the clock.
    pub version: u64,
}

impl Inbox {
    pub fn newest_id(&self) -> i64 {
        self.reports.first().map_or(0, |r| r.id)
    }

    pub fn find(&self, source: &str, id: i64) -> Option<&Report> {
        self.reports.iter().find(|r| r.source == source && r.id == id)
    }

    pub fn changed(&mut self, now_ms: i64) {
        self.version = (self.version + 1).max(now_ms.max(0) as u64);
    }

    /// Takes in one read; returns whether the page has something new to
    /// show. A `full` read replaces what is held, so reports removed on the
    /// host go away here too. A failed read keeps it.
    pub fn apply(&mut self, read: Result<Option<Read>>, full: bool, now_ms: i64) -> bool {
        let changed = match read {
            Err(error) => {
                let error = format!("{error:#}");
                let changed = self.error != error;
                self.error = error;
                changed
            }
            Ok(read) => {
                let first = self.read_ok_ms.is_none();
                let recovered = !std::mem::take(&mut self.error).is_empty();
                self.read_ok_ms = Some(now_ms);
                let no_file = read.is_none();
                let Read { mut reports, total } = read.unwrap_or(Read { reports: Vec::new(), total: 0 });
                if !full && !no_file {
                    reports.extend(self.reports.iter().cloned());
                    reports.truncate(MAX_HELD);
                }
                let same = (no_file, total) == (self.no_file, self.total) && reports == self.reports;
                (self.reports, self.total, self.no_file) = (reports, total, no_file);
                first || recovered || !same
            }
        };
        if changed {
            self.changed(now_ms);
        }
        changed
    }
}

#[cfg(test)]
mod tests;
