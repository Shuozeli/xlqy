//! Fresh XLQY 3.0 SQLite persistence store (`schema_version = 3`).
//!
//! Stores 3.0 player progression cleanly without carrying legacy v1/v2 migration
//! glue:
//! - `money` as `u64` (validated `<= i64::MAX` for SQLite `INTEGER`)
//! - `V3InfiniteBag` (uncapped `item_uid`-keyed equip & categorized item bags)
//! - `EquipFilterRule` (寻道大千 filter preset)
//! - `SoftPityState` (3 independent 华中 dry-streak counters)
//! - `GachaPityState` (`天兽令` 120/25 hard pity counters)
//! - Weekly 通天塔 Ranking table & settlement audit log.
//!
//! File-backed stores use a dedicated background writer thread (`xlqy-v3-store`)
//! with `PRAGMA journal_mode=WAL`, `PRAGMA synchronous=NORMAL`, and 50 ms
//! coalesced WAL transactions so `World` lock holders never block on JSON
//! serialization or synchronous SQLite `fsync` calls.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rusqlite::{params, Connection};
use xlqy3_shared::v3::bag::V3InfiniteBag;
use xlqy3_shared::v3::dungeons_ranking::TowerRankingEntry;
use xlqy3_shared::v3::dynamic_rates::SoftPityState;
use xlqy3_shared::v3::economy_cycle::DailyCoreCapTracker;
use xlqy3_shared::v3::equipment::EquipFilterRule;
use xlqy3_shared::v3::pets_gacha::GachaPityState;
use xlqy3_shared::v3::titles::PlayerTitleState;

pub const V3_SCHEMA_VERSION: i64 = 3;

const FLUSH_INTERVAL: Duration = Duration::from_millis(50);
const CHANNEL_CAPACITY: usize = 2_048;
const MAX_BATCH_WRITES: usize = 128;

#[derive(Debug, Clone)]
pub struct V3PlayerRecord {
    pub player_name: String,
    pub money: u64,
    pub bag: V3InfiniteBag,
    pub filter_rule: EquipFilterRule,
    pub soft_pity: SoftPityState,
    pub gacha_pity: GachaPityState,
    pub titles: PlayerTitleState,
    pub daily_caps: DailyCoreCapTracker,
}

/// Resolve the main SQLite database file path from `storage_url` so `v3_*`
/// tables live inside the SAME WAL SQLite database as `characters`, enabling
/// single-transaction atomic commits across player state and V3 records.
/// Supports both `sqlite://path/to/db` and single-slash `sqlite:/path/to/db`.
/// Returns `None` for empty, non-sqlite, or `:memory:` URLs.
pub fn main_v3_db_path(storage_url: &str) -> Option<PathBuf> {
    let trimmed = storage_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_str = trimmed
        .strip_prefix("sqlite://")
        .or_else(|| trimmed.strip_prefix("sqlite:"))?;
    let clean = path_str.split('?').next().unwrap_or(path_str).trim();
    if clean.is_empty() || clean == ":memory:" {
        return None;
    }
    Some(PathBuf::from(clean))
}

/// Derive `<path>.v3.sqlite3` from a local SQLite `storage_url` (kept for
/// legacy compatibility / sibling inspection tools).
pub fn sibling_v3_db_path(storage_url: &str) -> Option<PathBuf> {
    main_v3_db_path(storage_url).map(|p| p.with_extension("v3.sqlite3"))
}

enum StoreCommand {
    SavePlayer {
        rec: V3PlayerRecord,
        now_ms: u64,
    },
    RecordTower {
        week_key: String,
        entry: TowerRankingEntry,
    },
    LoadPlayer {
        player_name: String,
        reply: mpsc::SyncSender<Result<Option<V3PlayerRecord>, String>>,
    },
    LoadTowerWeek {
        week_key: String,
        reply: mpsc::SyncSender<Result<Vec<TowerRankingEntry>, String>>,
    },
    MarkWeekSettled {
        week_key: String,
        settled_at_ms: u64,
        recipient_count: usize,
        reply: mpsc::SyncSender<Result<bool, String>>,
    },
    RenamePlayer {
        old_name: String,
        new_name: String,
        reply: mpsc::SyncSender<Result<(), String>>,
    },
    SchemaVersion {
        reply: mpsc::SyncSender<Result<i64, String>>,
    },
    Flush {
        reply: mpsc::SyncSender<Result<(), String>>,
    },
}

struct AsyncWalHandle {
    tx: Option<mpsc::SyncSender<StoreCommand>>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for AsyncWalHandle {
    fn drop(&mut self) {
        // Close the command channel so the writer thread flushes all remaining
        // buffered WAL writes and exits cleanly before returning.
        self.tx.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

enum StoreBackend {
    InMemory(Connection),
    AsyncWal(AsyncWalHandle),
}

pub struct V3SqliteStore {
    backend: StoreBackend,
}

impl V3SqliteStore {
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("sqlite open: {e}"))?;
        init_schema(&conn)?;
        Ok(Self {
            backend: StoreBackend::InMemory(conn),
        })
    }

    pub fn open_file(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create v3 store dir {}: {e}", parent.display()))?;
            }
        }
        let conn = Connection::open(path).map_err(|e| format!("sqlite open: {e}"))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| format!("v3 pragma journal_mode: {e}"))?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| format!("v3 pragma synchronous: {e}"))?;
        conn.pragma_update(None, "busy_timeout", 5_000i64)
            .map_err(|e| format!("v3 pragma busy_timeout: {e}"))?;
        init_schema(&conn)?;

        let (tx, rx) = mpsc::sync_channel::<StoreCommand>(CHANNEL_CAPACITY);
        let worker = std::thread::Builder::new()
            .name("xlqy-v3-store".into())
            .spawn(move || writer_loop(conn, rx))
            .map_err(|e| format!("spawn xlqy-v3-store writer thread: {e}"))?;

        Ok(Self {
            backend: StoreBackend::AsyncWal(AsyncWalHandle {
                tx: Some(tx),
                worker: Some(worker),
            }),
        })
    }

    pub fn schema_version(&self) -> Result<i64, String> {
        match &self.backend {
            StoreBackend::InMemory(conn) => query_schema_version(conn),
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(wal, StoreCommand::SchemaVersion { reply: reply_tx })?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }

    pub fn save_player(&self, rec: &V3PlayerRecord, now_ms: u64) -> Result<(), String> {
        let _ = i64::try_from(rec.money)
            .map_err(|_| "money exceeds SQLite i64::MAX safe boundary".to_string())?;
        match &self.backend {
            StoreBackend::InMemory(conn) => write_player_row(conn, rec, now_ms),
            StoreBackend::AsyncWal(wal) => {
                let cmd = StoreCommand::SavePlayer {
                    rec: rec.clone(),
                    now_ms,
                };
                wal_enqueue(wal, cmd)
            }
        }
    }

    pub fn load_player(&self, player_name: &str) -> Result<Option<V3PlayerRecord>, String> {
        match &self.backend {
            StoreBackend::InMemory(conn) => query_player_row(conn, player_name),
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(
                    wal,
                    StoreCommand::LoadPlayer {
                        player_name: player_name.to_string(),
                        reply: reply_tx,
                    },
                )?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }

    pub fn record_tower_entry(
        &self,
        week_key: &str,
        entry: &TowerRankingEntry,
    ) -> Result<(), String> {
        match &self.backend {
            StoreBackend::InMemory(conn) => write_tower_row(conn, week_key, entry),
            StoreBackend::AsyncWal(wal) => wal_enqueue(
                wal,
                StoreCommand::RecordTower {
                    week_key: week_key.to_string(),
                    entry: entry.clone(),
                },
            ),
        }
    }

    pub fn load_tower_week(&self, week_key: &str) -> Result<Vec<TowerRankingEntry>, String> {
        match &self.backend {
            StoreBackend::InMemory(conn) => query_tower_week(conn, week_key),
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(
                    wal,
                    StoreCommand::LoadTowerWeek {
                        week_key: week_key.to_string(),
                        reply: reply_tx,
                    },
                )?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }

    pub fn mark_week_settled(
        &self,
        week_key: &str,
        settled_at_ms: u64,
        recipient_count: usize,
    ) -> Result<bool, String> {
        match &self.backend {
            StoreBackend::InMemory(conn) => {
                write_week_settled(conn, week_key, settled_at_ms, recipient_count)
            }
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(
                    wal,
                    StoreCommand::MarkWeekSettled {
                        week_key: week_key.to_string(),
                        settled_at_ms,
                        recipient_count,
                        reply: reply_tx,
                    },
                )?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }

    pub fn rename_player(&self, old_name: &str, new_name: &str) -> Result<(), String> {
        if old_name.is_empty() || new_name.is_empty() || old_name == new_name {
            return Ok(());
        }
        match &self.backend {
            StoreBackend::InMemory(conn) => rename_player_rows(conn, old_name, new_name),
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(
                    wal,
                    StoreCommand::RenamePlayer {
                        old_name: old_name.to_string(),
                        new_name: new_name.to_string(),
                        reply: reply_tx,
                    },
                )?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }

    /// Synchronously flush any buffered async WAL writes to SQLite.
    pub fn flush(&self) -> Result<(), String> {
        match &self.backend {
            StoreBackend::InMemory(_) => Ok(()),
            StoreBackend::AsyncWal(wal) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                wal_send(wal, StoreCommand::Flush { reply: reply_tx })?;
                reply_rx
                    .recv()
                    .map_err(|_| "v3 store writer stopped".to_string())?
            }
        }
    }
}

fn wal_send(wal: &AsyncWalHandle, cmd: StoreCommand) -> Result<(), String> {
    let tx = wal
        .tx
        .as_ref()
        .ok_or_else(|| "v3 store writer closed".to_string())?;
    tx.send(cmd)
        .map_err(|_| "v3 store writer stopped".to_string())
}

fn wal_enqueue(wal: &AsyncWalHandle, cmd: StoreCommand) -> Result<(), String> {
    let tx = wal
        .tx
        .as_ref()
        .ok_or_else(|| "v3 store writer closed".to_string())?;
    match tx.try_send(cmd) {
        Ok(()) => Ok(()),
        Err(mpsc::TrySendError::Full(cmd)) => {
            tracing::warn!("xlqy-v3-store WAL queue saturated; waiting for writer backpressure");
            tx.send(cmd)
                .map_err(|_| "v3 store writer stopped".to_string())
        }
        Err(mpsc::TrySendError::Disconnected(_)) => Err("v3 store writer stopped".to_string()),
    }
}

fn writer_loop(mut conn: Connection, rx: mpsc::Receiver<StoreCommand>) {
    let mut pending_players: BTreeMap<String, (V3PlayerRecord, u64)> = BTreeMap::new();
    let mut pending_tower: Vec<(String, TowerRankingEntry)> = Vec::new();
    let mut last_flush = Instant::now();

    loop {
        let has_pending = !pending_players.is_empty() || !pending_tower.is_empty();
        let timeout = if !has_pending {
            Duration::from_secs(3600)
        } else {
            FLUSH_INTERVAL.saturating_sub(last_flush.elapsed())
        };

        match rx.recv_timeout(timeout) {
            Ok(StoreCommand::SavePlayer { rec, now_ms }) => {
                if !has_pending {
                    last_flush = Instant::now();
                }
                pending_players.insert(rec.player_name.clone(), (rec, now_ms));
                if pending_players.len() + pending_tower.len() >= MAX_BATCH_WRITES
                    || last_flush.elapsed() >= FLUSH_INTERVAL
                {
                    if let Err(err) = flush_pending(&mut conn, &mut pending_players, &mut pending_tower) {
                        tracing::error!(error = %err, "v3_store WAL batch flush failed");
                    }
                    last_flush = Instant::now();
                }
            }
            Ok(StoreCommand::RecordTower { week_key, entry }) => {
                if !has_pending {
                    last_flush = Instant::now();
                }
                pending_tower.push((week_key, entry));
                if pending_players.len() + pending_tower.len() >= MAX_BATCH_WRITES
                    || last_flush.elapsed() >= FLUSH_INTERVAL
                {
                    if let Err(err) = flush_pending(&mut conn, &mut pending_players, &mut pending_tower) {
                        tracing::error!(error = %err, "v3_store WAL batch flush failed");
                    }
                    last_flush = Instant::now();
                }
            }
            Ok(StoreCommand::LoadPlayer { player_name, reply }) => {
                let res = flush_pending(&mut conn, &mut pending_players, &mut pending_tower)
                    .and_then(|()| query_player_row(&conn, &player_name));
                last_flush = Instant::now();
                let _ = reply.send(res);
            }
            Ok(StoreCommand::LoadTowerWeek { week_key, reply }) => {
                let res = flush_pending(&mut conn, &mut pending_players, &mut pending_tower)
                    .and_then(|()| query_tower_week(&conn, &week_key));
                last_flush = Instant::now();
                let _ = reply.send(res);
            }
            Ok(StoreCommand::MarkWeekSettled {
                week_key,
                settled_at_ms,
                recipient_count,
                reply,
            }) => {
                let res = flush_pending(&mut conn, &mut pending_players, &mut pending_tower)
                    .and_then(|()| {
                        write_week_settled(&conn, &week_key, settled_at_ms, recipient_count)
                    });
                last_flush = Instant::now();
                let _ = reply.send(res);
            }
            Ok(StoreCommand::RenamePlayer {
                old_name,
                new_name,
                reply,
            }) => {
                let res = flush_pending(&mut conn, &mut pending_players, &mut pending_tower)
                    .and_then(|()| rename_player_rows(&conn, &old_name, &new_name));
                last_flush = Instant::now();
                let _ = reply.send(res);
            }
            Ok(StoreCommand::SchemaVersion { reply }) => {
                let _ = reply.send(query_schema_version(&conn));
            }
            Ok(StoreCommand::Flush { reply }) => {
                let res = flush_pending(&mut conn, &mut pending_players, &mut pending_tower);
                last_flush = Instant::now();
                let _ = reply.send(res);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Err(err) = flush_pending(&mut conn, &mut pending_players, &mut pending_tower) {
                    tracing::error!(error = %err, "v3_store periodic WAL flush failed");
                }
                last_flush = Instant::now();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Err(err) = flush_pending(&mut conn, &mut pending_players, &mut pending_tower) {
                    tracing::error!(error = %err, "v3_store shutdown WAL flush failed");
                }
                break;
            }
        }
    }
}

fn flush_pending(
    conn: &mut Connection,
    pending_players: &mut BTreeMap<String, (V3PlayerRecord, u64)>,
    pending_tower: &mut Vec<(String, TowerRankingEntry)>,
) -> Result<(), String> {
    if pending_players.is_empty() && pending_tower.is_empty() {
        return Ok(());
    }
    let players = std::mem::take(pending_players);
    let tower = std::mem::take(pending_tower);
    let tx = conn
        .transaction()
        .map_err(|e| format!("v3 begin WAL transaction: {e}"))?;
    for (_, (rec, now_ms)) in &players {
        write_player_row(&tx, rec, *now_ms)?;
    }
    for (week_key, entry) in &tower {
        write_tower_row(&tx, week_key, entry)?;
    }
    tx.commit()
        .map_err(|e| format!("v3 commit WAL transaction: {e}"))?;
    Ok(())
}

pub(crate) fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS v3_meta (
            key TEXT PRIMARY KEY,
            value INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS v3_player_state (
            player_name TEXT PRIMARY KEY,
            money INTEGER NOT NULL CHECK (money >= 0),
            bag_json TEXT NOT NULL,
            filter_json TEXT NOT NULL,
            soft_pity_json TEXT NOT NULL,
            gacha_pity_json TEXT NOT NULL,
            titles_json TEXT NOT NULL DEFAULT '{}',
            daily_caps_json TEXT NOT NULL DEFAULT '{}',
            updated_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS v3_tower_ranking (
            week_key TEXT NOT NULL,
            player_name TEXT NOT NULL,
            profession TEXT NOT NULL,
            highest_floor INTEGER NOT NULL,
            clear_time_ms INTEGER NOT NULL,
            PRIMARY KEY (week_key, player_name)
        );
        CREATE TABLE IF NOT EXISTS v3_weekly_settlements (
            week_key TEXT PRIMARY KEY,
            settled_at_ms INTEGER NOT NULL,
            recipient_count INTEGER NOT NULL
        );",
    )
    .map_err(|e| format!("v3 schema init: {e}"))?;
    // Backward-compatible column upgrade for existing v3 SQLite databases.
    let _ = conn.execute(
        "ALTER TABLE v3_player_state ADD COLUMN titles_json TEXT NOT NULL DEFAULT '{}'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE v3_player_state ADD COLUMN daily_caps_json TEXT NOT NULL DEFAULT '{}'",
        [],
    );
    conn.execute(
        "INSERT OR REPLACE INTO v3_meta (key, value) VALUES ('schema_version', ?1)",
        params![V3_SCHEMA_VERSION],
    )
    .map_err(|e| format!("v3 meta write: {e}"))?;
    Ok(())
}

fn query_schema_version(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT value FROM v3_meta WHERE key = 'schema_version'",
        [],
        |row| row.get(0),
    )
    .map_err(|e| format!("v3 meta read: {e}"))
}

pub(crate) fn write_player_row(conn: &Connection, rec: &V3PlayerRecord, now_ms: u64) -> Result<(), String> {
    let money_i64 = i64::try_from(rec.money)
        .map_err(|_| "money exceeds SQLite i64::MAX safe boundary".to_string())?;
    let bag_json = serde_json::to_string(&rec.bag).map_err(|e| e.to_string())?;
    let filter_json = serde_json::to_string(&rec.filter_rule).map_err(|e| e.to_string())?;
    let soft_pity_json = serde_json::to_string(&rec.soft_pity).map_err(|e| e.to_string())?;
    let gacha_pity_json = serde_json::to_string(&rec.gacha_pity).map_err(|e| e.to_string())?;
    let titles_json = serde_json::to_string(&rec.titles).map_err(|e| e.to_string())?;
    let daily_caps_json = serde_json::to_string(&rec.daily_caps).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare_cached(
            "INSERT OR REPLACE INTO v3_player_state
             (player_name, money, bag_json, filter_json, soft_pity_json, gacha_pity_json, titles_json, daily_caps_json, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .map_err(|e| format!("v3 save_player prepare: {e}"))?;
    stmt.execute(params![
        rec.player_name,
        money_i64,
        bag_json,
        filter_json,
        soft_pity_json,
        gacha_pity_json,
        titles_json,
        daily_caps_json,
        now_ms as i64
    ])
    .map_err(|e| format!("v3 save_player: {e}"))?;
    Ok(())
}

fn query_player_row(conn: &Connection, player_name: &str) -> Result<Option<V3PlayerRecord>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT money, bag_json, filter_json, soft_pity_json, gacha_pity_json, titles_json, daily_caps_json
             FROM v3_player_state WHERE player_name = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![player_name]).map_err(|e| e.to_string())?;
    let Some(row) = rows.next().map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let money_i64: i64 = row.get(0).map_err(|e| e.to_string())?;
    let money = u64::try_from(money_i64).map_err(|_| "negative money in db".to_string())?;
    let bag_json: String = row.get(1).map_err(|e| e.to_string())?;
    let filter_json: String = row.get(2).map_err(|e| e.to_string())?;
    let soft_pity_json: String = row.get(3).map_err(|e| e.to_string())?;
    let gacha_pity_json: String = row.get(4).map_err(|e| e.to_string())?;
    let titles_json: String = row.get(5).unwrap_or_else(|_| "{}".to_string());
    let titles: PlayerTitleState = if titles_json.trim().is_empty() || titles_json.trim() == "{}" {
        PlayerTitleState::default()
    } else {
        serde_json::from_str(&titles_json).map_err(|e| e.to_string())?
    };
    let daily_caps_json: String = row.get(6).unwrap_or_else(|_| "{}".to_string());
    let daily_caps: DailyCoreCapTracker =
        if daily_caps_json.trim().is_empty() || daily_caps_json.trim() == "{}" {
            DailyCoreCapTracker::default()
        } else {
            serde_json::from_str(&daily_caps_json).map_err(|e| e.to_string())?
        };
    Ok(Some(V3PlayerRecord {
        player_name: player_name.to_string(),
        money,
        bag: serde_json::from_str(&bag_json).map_err(|e| e.to_string())?,
        filter_rule: serde_json::from_str(&filter_json).map_err(|e| e.to_string())?,
        soft_pity: serde_json::from_str(&soft_pity_json).map_err(|e| e.to_string())?,
        gacha_pity: serde_json::from_str(&gacha_pity_json).map_err(|e| e.to_string())?,
        titles,
        daily_caps,
    }))
}

fn write_tower_row(
    conn: &Connection,
    week_key: &str,
    entry: &TowerRankingEntry,
) -> Result<(), String> {
    let mut stmt = conn
        .prepare_cached(
            "INSERT INTO v3_tower_ranking (week_key, player_name, profession, highest_floor, clear_time_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(week_key, player_name) DO UPDATE SET
               highest_floor = CASE
                 WHEN excluded.highest_floor > v3_tower_ranking.highest_floor THEN excluded.highest_floor
                 ELSE v3_tower_ranking.highest_floor
               END,
               clear_time_ms = CASE
                 WHEN excluded.highest_floor > v3_tower_ranking.highest_floor THEN excluded.clear_time_ms
                 WHEN excluded.highest_floor = v3_tower_ranking.highest_floor AND excluded.clear_time_ms < v3_tower_ranking.clear_time_ms THEN excluded.clear_time_ms
                 ELSE v3_tower_ranking.clear_time_ms
               END",
        )
        .map_err(|e| format!("v3 record_tower_entry prepare: {e}"))?;
    stmt.execute(params![
        week_key,
        entry.player_name,
        entry.profession,
        entry.highest_floor as i64,
        entry.clear_time_ms as i64
    ])
    .map_err(|e| format!("v3 record_tower_entry: {e}"))?;
    Ok(())
}

fn query_tower_week(conn: &Connection, week_key: &str) -> Result<Vec<TowerRankingEntry>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT player_name, profession, highest_floor, clear_time_ms
             FROM v3_tower_ranking WHERE week_key = ?1
             ORDER BY highest_floor DESC, clear_time_ms ASC, player_name ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![week_key], |row| {
            Ok(TowerRankingEntry {
                player_name: row.get(0)?,
                profession: row.get(1)?,
                highest_floor: row.get::<_, i64>(2)? as u32,
                clear_time_ms: row.get::<_, i64>(3)? as u64,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

fn write_week_settled(
    conn: &Connection,
    week_key: &str,
    settled_at_ms: u64,
    recipient_count: usize,
) -> Result<bool, String> {
    let changed = conn
        .execute(
            "INSERT OR IGNORE INTO v3_weekly_settlements (week_key, settled_at_ms, recipient_count)
             VALUES (?1, ?2, ?3)",
            params![week_key, settled_at_ms as i64, recipient_count as i64],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

fn rename_player_rows(conn: &Connection, old_name: &str, new_name: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE OR REPLACE v3_player_state SET player_name = ?2 WHERE player_name = ?1",
        params![old_name, new_name],
    )
    .map_err(|e| format!("v3 rename player state: {e}"))?;
    conn.execute(
        "UPDATE OR REPLACE v3_tower_ranking SET player_name = ?2 WHERE player_name = ?1",
        params![old_name, new_name],
    )
    .map_err(|e| format!("v3 rename tower ranking: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_v3_db_path_accepts_double_and_single_slash_sqlite_urls() {
        assert_eq!(
            sibling_v3_db_path("sqlite:///var/lib/xlqy/game.db?mode=rwc"),
            Some(PathBuf::from("/var/lib/xlqy/game.v3.sqlite3"))
        );
        assert_eq!(
            sibling_v3_db_path("sqlite:/tmp/xlqy_test.sqlite3"),
            Some(PathBuf::from("/tmp/xlqy_test.v3.sqlite3"))
        );
        assert_eq!(sibling_v3_db_path("sqlite::memory:"), None);
        assert_eq!(sibling_v3_db_path("sqlite://:memory:"), None);
        assert_eq!(sibling_v3_db_path(""), None);
    }

    #[test]
    fn v3_sqlite_roundtrips_huge_u64_money_infinite_bag_and_weekly_tower_ranking() {
        let store = V3SqliteStore::open_in_memory().expect("open v3 sqlite");
        assert_eq!(store.schema_version().unwrap(), V3_SCHEMA_VERSION);

        let mut bag = V3InfiniteBag::default();
        bag.add_item("天兽令", 0, 12, false, 0, 0, vec![]);
        let rec = V3PlayerRecord {
            player_name: "三飞大侠".into(),
            money: 15_000_000_000, // 150亿 > i32::MAX
            bag,
            filter_rule: EquipFilterRule::default(),
            soft_pity: SoftPityState {
                gold_equip_dry: 42,
                enhance_gem_dry: 15,
                rare_consumable_dry: 7,
            },
            gacha_pity: GachaPityState {
                mythic_pity: 88,
                rare_pity: 12,
                total_pulls: 88,
            },
            titles: PlayerTitleState {
                equipped_title_id: Some("starter_welcome".into()),
                owned: vec![xlqy3_shared::v3::titles::OwnedTitle {
                    id: "starter_welcome".into(),
                    unlocked_at_ms: 1_700_000_000_000,
                    expires_at_ms: 0,
                }],
                ..PlayerTitleState::default()
            },
            daily_caps: DailyCoreCapTracker {
                day_key: 20_500,
                enhance_gems: 3,
                ..DailyCoreCapTracker::default()
            },
        };
        store.save_player(&rec, 1_700_000_000_000).unwrap();
        let loaded = store.load_player("三飞大侠").unwrap().unwrap();
        assert_eq!(loaded.money, 15_000_000_000);
        assert_eq!(loaded.bag.count_item("天兽令"), 12);
        assert_eq!(loaded.soft_pity.gold_equip_dry, 42);
        assert_eq!(loaded.gacha_pity.mythic_pity, 88);
        assert_eq!(
            loaded.titles.equipped_title_id.as_deref(),
            Some("starter_welcome")
        );
        assert_eq!(loaded.titles.owned.len(), 1);
        assert_eq!(loaded.daily_caps.enhance_gems, 3);

        store
            .record_tower_entry(
                "2026-W51",
                &TowerRankingEntry {
                    player_name: "三飞大侠".into(),
                    profession: "道".into(),
                    highest_floor: 30,
                    clear_time_ms: 88_000,
                },
            )
            .unwrap();
        let ranked = store.load_tower_week("2026-W51").unwrap();
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].highest_floor, 30);
        assert!(store
            .mark_week_settled("2026-W51", 1_700_100_000_000, 1)
            .unwrap());
        // Idempotent: second settle for same week returns false!
        assert!(!store
            .mark_week_settled("2026-W51", 1_700_100_000_000, 1)
            .unwrap());
    }

    #[test]
    fn file_backed_async_wal_persists_coalesced_saves_across_restart_and_rename() {
        let dir = std::env::temp_dir().join(format!(
            "xlqy_v3_wal_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db_path = dir.join("game.v3.sqlite3");

        {
            let store = V3SqliteStore::open_file(&db_path).expect("open WAL store");
            assert_eq!(store.schema_version().unwrap(), V3_SCHEMA_VERSION);

            // Rapidly coalesce multiple updates for the same player.
            for money in [100_000u64, 500_000, 9_999_999] {
                let mut bag = V3InfiniteBag::default();
                bag.add_item("神器碎片", 0, 15, false, 0, 0, vec![]);
                store
                    .save_player(
                        &V3PlayerRecord {
                            player_name: "旧名剑仙".into(),
                            money,
                            bag,
                            filter_rule: EquipFilterRule::default(),
                            soft_pity: SoftPityState::default(),
                            gacha_pity: GachaPityState::default(),
                            titles: PlayerTitleState::default(),
                            daily_caps: DailyCoreCapTracker::default(),
                        },
                        1_700_000_000_000 + money,
                    )
                    .unwrap();
            }
            store
                .record_tower_entry(
                    "2026-W52",
                    &TowerRankingEntry {
                        player_name: "旧名剑仙".into(),
                        profession: "道家".into(),
                        highest_floor: 25,
                        clear_time_ms: 120_000,
                    },
                )
                .unwrap();

            // Rename flushes pending writes first, then rekeys both tables.
            store.rename_player("旧名剑仙", "新名剑圣").unwrap();
            // Drop closes channel and joins background thread after flushing.
        }

        // Reopen fresh handle to simulate server restart.
        let reopened = V3SqliteStore::open_file(&db_path).expect("reopen WAL store");
        assert!(reopened.load_player("旧名剑仙").unwrap().is_none());
        let loaded = reopened
            .load_player("新名剑圣")
            .unwrap()
            .expect("renamed player persisted across WAL restart");
        assert_eq!(loaded.money, 9_999_999);
        assert_eq!(loaded.bag.count_item("神器碎片"), 15);
        let ranks = reopened.load_tower_week("2026-W52").unwrap();
        assert_eq!(ranks.len(), 1);
        assert_eq!(ranks[0].player_name, "新名剑圣");
        assert_eq!(ranks[0].highest_floor, 25);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
