//! The players' 日志: read from `<save name>.event_log.sqlite3` beside the
//! save on the game host, stored in `log_entries`.
//!
//! The server writes the file all the time (WAL mode) and keeps about the
//! newest 1,000 entries of each character. Its one table is keyed by
//! (character name, sequence) and knows neither accounts nor a time index, so
//! a read seeks each character's own entries after the last one held. It asks
//! only for the characters that can have new ones, at most `NAMES_PER_READ` in
//! one query and `PAGE_ROWS` entries in one answer.
//!
//! The log holds no chat: only what a character did, in the kinds below.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{bail, ensure, Context, Result};

use crate::collect::{as_owner, records, sh_quote, sql_quote, sqlite_on, unhex, Remote, Save};
use crate::store::{LogEntry, LogPosition, Store};

/// Keeps one command line far below the 128 KiB Linux takes as one argument.
const NAMES_PER_READ: usize = 500;
const PAGE_ROWS: usize = 5_000;
/// Full pages of one read; the next read goes on from there.
const PAGES_PER_READ: usize = 10;
/// A quick read asks for the characters seen in this time.
const ACTIVE_MS: i64 = 15 * 60_000;

/// The table this reader knows: its columns, in order.
const COLUMNS: &str =
    "character_name,seq,at_ms,cat,kind,subject,subject_id,counterpart,place,quantity,amount,gold_delta,before_val,after_val";

/// `PlayerLogCategory` of the server's shared crate.
const CATEGORIES: [(i64, &str); 10] = [
    (1, "Combat"),
    (2, "Drop"),
    (3, "Item"),
    (4, "Upgrade"),
    (5, "Trade"),
    (6, "Quest"),
    (7, "Level"),
    (8, "Death"),
    (9, "Gold"),
    (10, "System"),
];

/// `PlayerLogKind` of the server's shared crate; `logbook::text` words them.
const KINDS: [(i64, &str); 25] = [
    (1, "Kill"),
    (2, "Pickup"),
    (3, "ItemGained"),
    (4, "ItemLost"),
    (5, "ShopBuy"),
    (6, "ShopSell"),
    (7, "TradeGold"),
    (8, "UpgradeSucceeded"),
    (9, "UpgradeFailed"),
    (10, "ItemTierUp"),
    (11, "QuestAccepted"),
    (12, "QuestCompleted"),
    (13, "PlayerLevelUp"),
    (14, "PetLevelUp"),
    (15, "Died"),
    (16, "GoldChanged"),
    (17, "AssistantStarted"),
    (18, "AssistantStopped"),
    (40, "EquipmentEffectExpired"),
    (41, "EquipmentEffectApplied"),
    (42, "EquipmentForged"),
    (43, "EquipmentRefined"),
    (60, "AfkTaskSkipped"),
    (61, "AfkQuestStopped"),
    (62, "OfflineSettled"),
];

/// The name of `number`; one a newer server added is shown as unknown.
fn name_of(names: &[(i64, &str)], number: i64, unknown: &str) -> String {
    names.iter().find(|(n, _)| *n == number).map_or_else(|| format!("{unknown} {number}"), |(_, name)| name.to_string())
}

/// `<save name>.event_log.sqlite3` in the folder of the save, where the
/// server puts it.
pub fn beside_the_save(save: &str) -> String {
    let save = Path::new(save);
    let stem = save.file_stem().map_or_else(|| "xlqy".into(), |s| s.to_string_lossy());
    save.with_file_name(format!("{stem}.event_log.sqlite3")).to_string_lossy().into_owned()
}

/// The entries after each position, one character after the other, oldest
/// first (`E` rows), then the columns of the table (`S`). A position whose
/// entry is not there (the log was pruned past it, or began again) reads from
/// the start of the log. Text travels as hex, so no character in it can be
/// taken for a separator.
fn read_sql(positions: &[LogPosition]) -> String {
    let held: Vec<String> =
        positions.iter().map(|p| format!("({}, {}, {})", sql_quote(&p.character), p.seq, p.at_ms)).collect();
    format!(
        "WITH held(name, seq, at_ms) AS (VALUES {}) \
         SELECT 'E', hex(l.character_name), l.seq, l.at_ms, l.cat, l.kind, hex(l.subject), hex(l.subject_id), \
         hex(l.counterpart), hex(l.place), l.quantity, l.amount, l.gold_delta, l.before_val, l.after_val \
         FROM held h CROSS JOIN player_event_log l ON l.character_name = h.name AND l.seq > \
         (CASE WHEN EXISTS (SELECT 1 FROM player_event_log o WHERE o.character_name = h.name AND o.seq = h.seq \
         AND o.at_ms = h.at_ms) THEN h.seq ELSE 0 END) LIMIT {PAGE_ROWS}; \
         SELECT 'S', group_concat(name) FROM pragma_table_info('player_event_log');",
        held.join(", ")
    )
}

/// The server has the file open only while somebody plays, and SQLite's
/// `-wal` and `-shm` files go when it closes it. A plain reader would make them
/// again; this one makes no file: with a `-wal` it only looks at the `-shm`
/// (`readonly_shm`), and without one the file is complete and nobody writes to
/// it (`immutable`). A server that opens it just then writes to a new `-wal`,
/// which the next read finds.
fn read_command(save: &Save, positions: &[LogPosition]) -> String {
    let owner = save.owner.as_deref();
    let path = beside_the_save(&save.path);
    let file = path.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    format!(
        "f={}; {}test -e {} && f={}; {}",
        sh_quote(&format!("file:{file}?immutable=1")),
        as_owner(owner),
        sh_quote(&format!("{path}-wal")),
        sh_quote(&format!("file:{file}?readonly_shm=1")),
        sqlite_on(owner, "\"$f\"", &read_sql(positions))
    )
}

fn parse(text: &str, positions: &[LogPosition]) -> Result<Vec<LogEntry>> {
    let accounts: HashMap<&str, &str> = positions.iter().map(|p| (p.character.as_str(), p.account.as_str())).collect();
    let mut entries: Vec<LogEntry> = Vec::new();
    let mut columns = None;
    for fields in records(text) {
        let number = |i: usize| fields[i].trim().parse::<i64>().with_context(|| format!("field {i} is not a number"));
        match fields[0].trim() {
            "E" => {
                ensure!(fields.len() == 15, "row has {} fields, expected 15", fields.len());
                let character = unhex(fields[1])?;
                let entry = LogEntry {
                    account: accounts.get(character.as_str()).context("row of a character not asked for")?.to_string(),
                    character,
                    seq: number(2)?,
                    at_ms: number(3)?,
                    category: name_of(&CATEGORIES, number(4)?, "未知类别"),
                    kind: name_of(&KINDS, number(5)?, "未知记录"),
                    subject: unhex(fields[6])?,
                    subject_id: unhex(fields[7])?,
                    counterpart: unhex(fields[8])?,
                    place: unhex(fields[9])?,
                    quantity: number(10)?,
                    amount: number(11)?,
                    gold_delta: number(12)?,
                    before: number(13)?,
                    after: number(14)?,
                };
                // The last row of a character becomes its position.
                let ordered = entries.last().is_none_or(|e| e.character != entry.character || e.seq < entry.seq);
                ensure!(ordered, "rows are out of order");
                entries.push(entry);
            }
            "S" => columns = fields.get(1).map(|c| c.trim().to_string()),
            _ => bail!("unknown row"),
        }
    }
    let columns = columns.context("the read ended early")?;
    ensure!(columns == COLUMNS, "unknown schema, nothing read; its columns: {columns}");
    Ok(entries)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogRead {
    pub entries: usize,
    /// More is waiting on the host.
    pub more: bool,
}

/// Copies the new entries of the characters seen lately, or of every
/// character when `full`.
pub async fn read(store: &Mutex<Store>, remote: &impl Remote, save: &Save, full: bool, now_ms: i64) -> Result<LogRead> {
    let since = if full { i64::MIN } else { now_ms - ACTIVE_MS };
    let mut positions = store.lock().unwrap().log_positions(since)?;
    let (mut done, mut full_pages) = (LogRead::default(), 0);
    for positions in positions.chunks_mut(NAMES_PER_READ) {
        loop {
            let text = remote.run(&read_command(save, positions)).await?;
            let entries = parse(&text, positions)?;
            done.entries += store.lock().unwrap().add_log(&entries)?;
            if entries.len() < PAGE_ROWS {
                break;
            }
            full_pages += 1;
            if full_pages == PAGES_PER_READ {
                done.more = true;
                return Ok(done);
            }
            let last: HashMap<&str, &LogEntry> = entries.iter().map(|e| (e.character.as_str(), e)).collect();
            for p in positions.iter_mut() {
                if let Some(e) = last.get(p.character.as_str()) {
                    (p.seq, p.at_ms) = (e.seq, e.at_ms);
                }
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests;
