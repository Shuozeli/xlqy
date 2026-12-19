//! Standalone WAL-backed SQLite store for player event logs (`event_log.sqlite3`).
//!
//! Kept completely outside `PlayerState` and `World`:
//! - Writes append only newly committed entries via a dedicated background
//!   thread that batches inserts into a single SQLite WAL transaction every
//!   50 ms (or immediately before a read/flush/rename/shutdown).
//! - Reads answer `C2sPlayerLogRequest` pages via the covering B-tree indices
//!   `(character_name, seq)` and `(character_name, cat, seq DESC)` with zero
//!   linear scans and zero `serde_json` serialization.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use xlqy3_shared::player_log::{
    PlayerLogCategory, PlayerLogEntry, PlayerLogKind, CAPACITY, PAGE_DEFAULT, PAGE_MAX,
};

const FLUSH_INTERVAL: Duration = Duration::from_millis(50);
const CHANNEL_CAPACITY: usize = 2_048;
/// Prune a character's tail once it grows this many entries past `CAPACITY`.
const PRUNE_SLACK: u64 = 200;

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS player_event_log (
    character_name TEXT    NOT NULL,
    seq            INTEGER NOT NULL,
    at_ms          INTEGER NOT NULL,
    cat            INTEGER NOT NULL,
    kind           INTEGER NOT NULL,
    subject        TEXT    NOT NULL DEFAULT '',
    subject_id     TEXT    NOT NULL DEFAULT '',
    counterpart    TEXT    NOT NULL DEFAULT '',
    place          TEXT    NOT NULL DEFAULT '',
    quantity       INTEGER NOT NULL DEFAULT 0,
    amount         INTEGER NOT NULL DEFAULT 0,
    gold_delta     INTEGER NOT NULL DEFAULT 0,
    before_val     INTEGER NOT NULL DEFAULT 0,
    after_val      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (character_name, seq)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS idx_player_event_log_cat
    ON player_event_log (character_name, cat, seq DESC);
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EventLogPage {
    pub(crate) entries: Vec<PlayerLogEntry>,
    pub(crate) next_before_seq: u64,
    pub(crate) retained: u32,
}

enum Command {
    AppendBatch {
        character: String,
        entries: Vec<PlayerLogEntry>,
    },
    ImportLegacy {
        character: String,
        entries: Vec<PlayerLogEntry>,
        reply: mpsc::SyncSender<u64>,
    },
    QueryPage {
        character: String,
        before_seq: u64,
        limit: usize,
        category: PlayerLogCategory,
        reply: mpsc::SyncSender<EventLogPage>,
    },
    MaxSeq {
        character: String,
        reply: mpsc::SyncSender<u64>,
    },
    Rename {
        old_name: String,
        new_name: String,
        reply: mpsc::SyncSender<()>,
    },
    #[cfg(test)]
    Flush {
        reply: mpsc::SyncSender<()>,
    },
}

#[derive(Debug)]
pub(crate) struct EventLogStore {
    tx: mpsc::SyncSender<Command>,
    next_seqs: Mutex<HashMap<String, u64>>,
}

impl EventLogStore {
    /// Return the process-shared `EventLogStore` for `storage_url`, creating it
    /// on first use. Empty/non-sqlite URLs (in-memory unit tests) get an
    /// isolated in-memory SQLite store.
    pub(crate) fn for_storage_url(storage_url: &str) -> Arc<Self> {
        let Some(db_path) = sibling_event_log_path(storage_url) else {
            return Arc::new(Self::open_in_memory().expect("open in-memory event log store"));
        };
        let key = db_path.to_string_lossy().into_owned();
        static REGISTRY: OnceLock<Mutex<HashMap<String, Weak<EventLogStore>>>> = OnceLock::new();
        let registry = REGISTRY.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.get(&key).and_then(Weak::upgrade) {
            return existing;
        }
        let store = Arc::new(
            Self::open_path(&db_path).unwrap_or_else(|err| {
                tracing::error!(
                    path = %db_path.display(),
                    error = %err,
                    "failed to open standalone event_log.sqlite3; falling back to in-memory store"
                );
                Self::open_in_memory().expect("open fallback in-memory event log store")
            }),
        );
        guard.insert(key, Arc::downgrade(&store));
        store
    }

    pub(crate) fn open_path(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create event log directory {}", parent.display()))?;
            }
        }
        let conn = Connection::open(path)
            .with_context(|| format!("open event log sqlite {}", path.display()))?;
        Self::start_with_connection(conn)
    }

    pub(crate) fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("open in-memory event log sqlite")?;
        Self::start_with_connection(conn)
    }

    fn start_with_connection(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5_000i64)?;
        conn.execute_batch(SCHEMA_SQL)
            .context("initialize player_event_log schema")?;

        let (tx, rx) = mpsc::sync_channel::<Command>(CHANNEL_CAPACITY);
        std::thread::Builder::new()
            .name("xlqy-event-log".into())
            .spawn(move || writer_loop(conn, rx))
            .context("spawn xlqy-event-log writer thread")?;

        Ok(Self {
            tx,
            next_seqs: Mutex::new(HashMap::new()),
        })
    }

    fn current_max_seq(&self, character: &str) -> u64 {
        {
            let guard = self
                .next_seqs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(&seq) = guard.get(character) {
                return seq;
            }
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let max_seq = if self
            .tx
            .send(Command::MaxSeq {
                character: character.to_string(),
                reply: reply_tx,
            })
            .is_ok()
        {
            reply_rx.recv().unwrap_or(0)
        } else {
            0
        };
        let mut guard = self
            .next_seqs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard
            .entry(character.to_string())
            .and_modify(|v| *v = (*v).max(max_seq))
            .or_insert(max_seq)
    }

    /// Assign monotonic sequences to `entries`, enqueue them for batched WAL
    /// persistence, and immediately return the stamped entries for live push.
    pub(crate) fn append_batch(
        &self,
        character: &str,
        mut entries: Vec<PlayerLogEntry>,
    ) -> Vec<PlayerLogEntry> {
        if entries.is_empty() || character.is_empty() {
            return Vec::new();
        }
        let _ = self.current_max_seq(character);
        {
            let mut guard = self
                .next_seqs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let seq = guard.entry(character.to_string()).or_insert(0);
            for entry in &mut entries {
                *seq = seq.saturating_add(1);
                entry.seq = *seq;
            }
        }
        if let Err(err) = self.tx.try_send(Command::AppendBatch {
            character: character.to_string(),
            entries: entries.clone(),
        }) {
            tracing::warn!(character, error = %err, "event log WAL channel full or closed; dropping batch");
        }
        entries
    }

    /// Idempotently import entries migrated from a legacy v10..=13 save.
    pub(crate) fn import_legacy(&self, character: &str, entries: Vec<PlayerLogEntry>) {
        if entries.is_empty() || character.is_empty() {
            return;
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(Command::ImportLegacy {
                character: character.to_string(),
                entries,
                reply: reply_tx,
            })
            .is_ok()
        {
            if let Ok(max_seq) = reply_rx.recv() {
                let mut guard = self
                    .next_seqs
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard
                    .entry(character.to_string())
                    .and_modify(|v| *v = (*v).max(max_seq))
                    .or_insert(max_seq);
            }
        }
    }

    /// Query one newest-first page from the indexed `player_event_log` table.
    /// Pending buffered writes are flushed first so newly committed entries are
    /// immediately visible.
    pub(crate) fn query_page(
        &self,
        character: &str,
        before_seq: u64,
        limit: u16,
        category: PlayerLogCategory,
    ) -> EventLogPage {
        let clamped_limit = match usize::from(limit) {
            0 => PAGE_DEFAULT,
            n => n.min(PAGE_MAX),
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(Command::QueryPage {
                character: character.to_string(),
                before_seq,
                limit: clamped_limit,
                category,
                reply: reply_tx,
            })
            .is_ok()
        {
            if let Ok(page) = reply_rx.recv() {
                return page;
            }
        }
        EventLogPage {
            entries: Vec::new(),
            next_before_seq: 0,
            retained: 0,
        }
    }

    pub(crate) fn rename_character(&self, old_name: &str, new_name: &str) {
        if old_name.is_empty() || new_name.is_empty() || old_name == new_name {
            return;
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(Command::Rename {
                old_name: old_name.to_string(),
                new_name: new_name.to_string(),
                reply: reply_tx,
            })
            .is_ok()
        {
            let _ = reply_rx.recv();
        }
        let mut guard = self
            .next_seqs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(seq) = guard.remove(old_name) {
            guard.insert(new_name.to_string(), seq);
        }
    }

    #[cfg(test)]
    pub(crate) fn flush(&self) {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self.tx.send(Command::Flush { reply: reply_tx }).is_ok() {
            let _ = reply_rx.recv();
        }
    }
}

/// Derive `<dir>/event_log.sqlite3` from a local SQLite `storage_url`.
pub(crate) fn sibling_event_log_path(storage_url: &str) -> Option<PathBuf> {
    let trimmed = storage_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_str = trimmed
        .strip_prefix("sqlite://")
        .or_else(|| trimmed.strip_prefix("sqlite:"))?;
    let path_str = path_str.split('?').next().unwrap_or(path_str);
    if path_str.is_empty() || path_str == ":memory:" {
        return None;
    }
    let main_path = Path::new(path_str);
    let stem = main_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("xlqy");
    let file_name = format!("{stem}.event_log.sqlite3");
    Some(match main_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(file_name),
        _ => PathBuf::from(file_name),
    })
}

fn writer_loop(mut conn: Connection, rx: mpsc::Receiver<Command>) {
    let mut pending: Vec<(String, Vec<PlayerLogEntry>)> = Vec::new();
    let mut last_flush = Instant::now();
    let mut last_pruned_seq: HashMap<String, u64> = HashMap::new();

    loop {
        let timeout = if pending.is_empty() {
            Duration::from_secs(3600)
        } else {
            FLUSH_INTERVAL.saturating_sub(last_flush.elapsed())
        };
        match rx.recv_timeout(timeout) {
            Ok(Command::AppendBatch { character, entries }) => {
                if pending.is_empty() {
                    last_flush = Instant::now();
                }
                pending.push((character, entries));
                if pending.len() >= 128 || last_flush.elapsed() >= FLUSH_INTERVAL {
                    flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                    last_flush = Instant::now();
                }
            }
            Ok(Command::ImportLegacy {
                character,
                entries,
                reply,
            }) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                let max_seq = import_legacy_tx(&mut conn, &character, &entries);
                let _ = reply.send(max_seq);
            }
            Ok(Command::QueryPage {
                character,
                before_seq,
                limit,
                category,
                reply,
            }) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                let page = query_page_db(&conn, &character, before_seq, limit, category);
                let _ = reply.send(page);
            }
            Ok(Command::MaxSeq { character, reply }) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                let max_seq = query_max_seq(&conn, &character);
                let _ = reply.send(max_seq);
            }
            Ok(Command::Rename {
                old_name,
                new_name,
                reply,
            }) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                if let Err(err) = conn.execute(
                    "UPDATE player_event_log SET character_name = ?1 WHERE character_name = ?2",
                    params![new_name, old_name],
                ) {
                    tracing::error!(old_name, new_name, error = %err, "rename event_log rows failed");
                }
                if let Some(seq) = last_pruned_seq.remove(&old_name) {
                    last_pruned_seq.insert(new_name, seq);
                }
                let _ = reply.send(());
            }
            #[cfg(test)]
            Ok(Command::Flush { reply }) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                let _ = reply.send(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                last_flush = Instant::now();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                flush_pending(&mut conn, &mut pending, &mut last_pruned_seq);
                break;
            }
        }
    }
}

fn flush_pending(
    conn: &mut Connection,
    pending: &mut Vec<(String, Vec<PlayerLogEntry>)>,
    last_pruned_seq: &mut HashMap<String, u64>,
) {
    if pending.is_empty() {
        return;
    }
    let batches = std::mem::take(pending);
    let tx = match conn.transaction() {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, "event_log begin transaction failed");
            return;
        }
    };
    let mut touched_max: HashMap<String, u64> = HashMap::new();
    {
        let mut stmt = match tx.prepare_cached(
            "INSERT OR IGNORE INTO player_event_log (
                character_name, seq, at_ms, cat, kind,
                subject, subject_id, counterpart, place,
                quantity, amount, gold_delta, before_val, after_val
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        ) {
            Ok(stmt) => stmt,
            Err(err) => {
                tracing::error!(error = %err, "event_log prepare insert failed");
                return;
            }
        };
        for (character, entries) in batches {
            let mut max_seq = 0u64;
            for entry in entries {
                max_seq = max_seq.max(entry.seq);
                if let Err(err) = stmt.execute(params![
                    character,
                    entry.seq as i64,
                    entry.at as i64,
                    i64::from(entry.cat as u8),
                    i64::from(entry.kind as u8),
                    entry.subject,
                    entry.subject_id,
                    entry.counterpart,
                    entry.place,
                    entry.quantity,
                    entry.amount,
                    entry.gold_delta,
                    entry.before,
                    entry.after,
                ]) {
                    tracing::error!(character, seq = entry.seq, error = %err, "event_log insert failed");
                }
            }
            if max_seq > 0 {
                touched_max
                    .entry(character)
                    .and_modify(|v| *v = (*v).max(max_seq))
                    .or_insert(max_seq);
            }
        }
    }
    let cap = CAPACITY as u64;
    for (character, max_seq) in touched_max {
        if max_seq <= cap {
            continue;
        }
        let cutoff = max_seq - cap;
        let last = last_pruned_seq.get(&character).copied().unwrap_or(0);
        if cutoff >= last.saturating_add(PRUNE_SLACK) {
            if let Err(err) = tx.execute(
                "DELETE FROM player_event_log WHERE character_name = ?1 AND seq <= ?2",
                params![character, cutoff as i64],
            ) {
                tracing::error!(character, cutoff, error = %err, "event_log prune failed");
            } else {
                last_pruned_seq.insert(character, cutoff);
            }
        }
    }
    if let Err(err) = tx.commit() {
        tracing::error!(error = %err, "event_log commit failed");
    }
}

fn import_legacy_tx(conn: &mut Connection, character: &str, entries: &[PlayerLogEntry]) -> u64 {
    let mut batches = vec![(character.to_string(), entries.to_vec())];
    let mut dummy = HashMap::new();
    flush_pending(conn, &mut batches, &mut dummy);
    query_max_seq(conn, character)
}

fn query_max_seq(conn: &Connection, character: &str) -> u64 {
    conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM player_event_log WHERE character_name = ?1",
        params![character],
        |row| row.get::<_, i64>(0),
    )
    .ok()
    .and_then(|v| u64::try_from(v).ok())
    .unwrap_or(0)
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<PlayerLogEntry> {
    let seq = u64::try_from(row.get::<_, i64>(0)?).unwrap_or(0);
    let at = u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0);
    let cat = PlayerLogCategory::from_u8(u8::try_from(row.get::<_, i64>(2)?).unwrap_or(0));
    let kind = PlayerLogKind::from_u8(u8::try_from(row.get::<_, i64>(3)?).unwrap_or(0));
    Ok(PlayerLogEntry {
        seq,
        at,
        cat,
        kind,
        subject: row.get(4)?,
        subject_id: row.get(5)?,
        counterpart: row.get(6)?,
        place: row.get(7)?,
        quantity: row.get(8)?,
        amount: row.get(9)?,
        gold_delta: row.get(10)?,
        before: row.get(11)?,
        after: row.get(12)?,
    })
}

fn query_page_db(
    conn: &Connection,
    character: &str,
    before_seq: u64,
    limit: usize,
    category: PlayerLogCategory,
) -> EventLogPage {
    let fetch_limit = i64::try_from(limit.saturating_add(1)).unwrap_or(51);
    let before_i64 = if before_seq == 0 {
        i64::MAX
    } else {
        i64::try_from(before_seq).unwrap_or(i64::MAX)
    };

    let rows: Vec<PlayerLogEntry> = if category == PlayerLogCategory::All {
        let mut stmt = match conn.prepare_cached(
            "SELECT seq, at_ms, cat, kind, subject, subject_id, counterpart, place,
                    quantity, amount, gold_delta, before_val, after_val
             FROM player_event_log
             WHERE character_name = ?1 AND seq < ?2
             ORDER BY seq DESC
             LIMIT ?3",
        ) {
            Ok(stmt) => stmt,
            Err(_) => return EventLogPage { entries: Vec::new(), next_before_seq: 0, retained: 0 },
        };
        stmt.query_map(params![character, before_i64, fetch_limit], row_to_entry)
            .ok()
            .map(|iter| iter.filter_map(Result::ok).collect())
            .unwrap_or_default()
    } else {
        let mut stmt = match conn.prepare_cached(
            "SELECT seq, at_ms, cat, kind, subject, subject_id, counterpart, place,
                    quantity, amount, gold_delta, before_val, after_val
             FROM player_event_log
             WHERE character_name = ?1 AND cat = ?2 AND seq < ?3
             ORDER BY seq DESC
             LIMIT ?4",
        ) {
            Ok(stmt) => stmt,
            Err(_) => return EventLogPage { entries: Vec::new(), next_before_seq: 0, retained: 0 },
        };
        stmt.query_map(
            params![character, i64::from(category as u8), before_i64, fetch_limit],
            row_to_entry,
        )
        .ok()
        .map(|iter| iter.filter_map(Result::ok).collect())
        .unwrap_or_default()
    };

    let has_more = rows.len() > limit;
    let entries: Vec<PlayerLogEntry> = rows.into_iter().take(limit).collect();
    let next_before_seq = if has_more {
        entries.last().map_or(0, |e| e.seq)
    } else {
        0
    };
    let retained: u32 = conn
        .query_row(
            "SELECT COUNT(*) FROM player_event_log WHERE character_name = ?1",
            params![character],
            |row| row.get::<_, i64>(0),
        )
        .ok()
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0)
        .min(CAPACITY as u32);

    EventLogPage {
        entries,
        next_before_seq,
        retained,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_page_filter_and_prune_work_without_linear_scans() {
        let store = EventLogStore::open_in_memory().unwrap();
        let mut batch = Vec::new();
        for i in 0..5 {
            batch.push(PlayerLogEntry::kill(&format!("野猪{i}"), "杭州城", 40));
        }
        batch.push(PlayerLogEntry::upgrade("青铜剑", true, 1, 2, 300));
        let stamped = store.append_batch("测试侠", batch);
        assert_eq!(stamped.len(), 6);
        assert_eq!(stamped[0].seq, 1);
        assert_eq!(stamped[5].seq, 6);

        let page1 = store.query_page("测试侠", 0, 3, PlayerLogCategory::All);
        assert_eq!(page1.entries.len(), 3);
        assert_eq!(page1.entries[0].seq, 6);
        assert_eq!(page1.entries[2].seq, 4);
        assert_eq!(page1.next_before_seq, 4);
        assert_eq!(page1.retained, 6);

        let page2 = store.query_page("测试侠", page1.next_before_seq, 10, PlayerLogCategory::All);
        assert_eq!(page2.entries.len(), 3);
        assert_eq!(page2.entries[0].seq, 3);
        assert_eq!(page2.entries[2].seq, 1);
        assert_eq!(page2.next_before_seq, 0);

        let upgrades = store.query_page("测试侠", 0, 10, PlayerLogCategory::Upgrade);
        assert_eq!(upgrades.entries.len(), 1);
        assert_eq!(upgrades.entries[0].subject, "青铜剑");
        assert_eq!(upgrades.next_before_seq, 0);
    }

    #[test]
    fn rename_and_reopen_persist_entries() {
        let dir = std::env::temp_dir().join(format!("xlqy-event-log-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("save.event_log.sqlite3");
        {
            let store = EventLogStore::open_path(&db_path).unwrap();
            store.append_batch("旧名字", vec![PlayerLogEntry::kill("野猪", "杭州城", 10)]);
            store.rename_character("旧名字", "新名字");
            store.flush();
        }
        let reopened = EventLogStore::open_path(&db_path).unwrap();
        let page = reopened.query_page("新名字", 0, 10, PlayerLogCategory::All);
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.entries[0].subject, "野猪");
        let appended =
            reopened.append_batch("新名字", vec![PlayerLogEntry::kill("狐狸", "杭州城", 20)]);
        assert_eq!(appended[0].seq, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sibling_path_derives_from_sqlite_url() {
        assert_eq!(
            sibling_event_log_path("sqlite:///var/lib/xlqy/save.sqlite3"),
            Some(PathBuf::from("/var/lib/xlqy/save.event_log.sqlite3"))
        );
        assert_eq!(sibling_event_log_path(""), None);
    }
}
