//! One-time idempotent wipe of legacy `遗落宝箱钥匙` stacks across all persisted
//! characters (owner decision 2027-01-02 when reworking `遗落宝箱` rewards).
//!
//! Runs atomically inside a single SQLite `IMMEDIATE` transaction at server
//! startup and records `migration_clear_legacy_lost_chest_keys_v1` in `db_meta`,
//! so subsequent restarts never wipe newly earned keys. A login-time safety net
//! in `db::decode_player` also strips legacy keys from any offline pre-v15 save
//! blob imported later, while v15 saves are never touched after the migration.

use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::{decode_player_inner, encode_player, local_sqlite, normalize_inventory, saved_at_unix_ms};

pub(crate) const MIGRATION_KEY: &str = "migration_clear_legacy_lost_chest_keys_v1";
pub(crate) const LEGACY_KEY_NAME: &str = xlqy3_shared::tr!("遗落宝箱钥匙");

const DB_META_TABLE: &str = "CREATE TABLE IF NOT EXISTS db_meta (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) WITHOUT ROWID;";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WipeReport {
    pub already_ran: bool,
    pub characters_scanned: usize,
    pub characters_cleared: usize,
    pub keys_cleared: u64,
}

/// Remove every stack of `遗落宝箱钥匙` from all inventory containers on `player`,
/// leaving `五行宝箱钥匙` and every other item untouched. Returns the total key
/// quantity removed.
pub(crate) fn strip_player_keys(player: &mut PlayerState) -> u64 {
    let is_lost_key = |item: &ItemSlot| item.name == LEGACY_KEY_NAME;
    let inventory = &mut player.inventory;
    let mut removed = 0_u64;
    for cells in [
        &mut inventory.equip,
        &mut inventory.bag,
        &mut inventory.quick,
        &mut inventory.craft,
        &mut inventory.sale,
        &mut inventory.store,
        &mut inventory.trade,
    ] {
        cells.edit_where(is_lost_key, |cell| {
            removed = removed.saturating_add(u64::from(cell.take().unwrap().quantity));
        });
    }
    if let Some(item) = inventory.cursor.take_if(|item| is_lost_key(item)) {
        removed = removed.saturating_add(u64::from(item.quantity));
    }
    if inventory.pending_pick_items.iter().any(is_lost_key) {
        for item in inventory.pending_pick_items.iter() {
            if is_lost_key(item) {
                removed = removed.saturating_add(u64::from(item.quantity));
            }
        }
        inventory.pending_pick_items.retain(|item| !is_lost_key(item));
    }
    removed
}

/// Run the one-time legacy `遗落宝箱钥匙` wipe across all SQLite character rows
/// (both v15 paged saves and pre-v15 legacy saves, active and soft-deleted).
/// Persists [`MIGRATION_KEY`] in `db_meta` atomically so later restarts are no-ops.
pub(crate) fn run_once(storage_url: &str) -> Result<WipeReport> {
    let mut connection = local_sqlite::connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(DB_META_TABLE)
        .context("ensure db_meta table exists")?;

    let existing: Option<String> = tx
        .query_row(
            "SELECT value FROM db_meta WHERE key = ?1",
            [MIGRATION_KEY],
            |row| row.get(0),
        )
        .optional()
        .context("read legacy lost-chest key migration flag")?;
    if existing.is_some() {
        tx.commit()?;
        return Ok(WipeReport {
            already_ran: true,
            ..WipeReport::default()
        });
    }

    let rows: Vec<(String, String, String, i64)> = {
        let mut statement = tx.prepare(
            "SELECT account, name, data, revision FROM characters ORDER BY account, name",
        )?;
        let mapped = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        mapped.collect::<rusqlite::Result<_>>()?
    };

    let mut report = WipeReport {
        already_ran: false,
        characters_scanned: rows.len(),
        characters_cleared: 0,
        keys_cleared: 0,
    };

    for (account, name, json, revision) in rows {
        let (mut player, _) = decode_player_inner(&json, false)
            .with_context(|| format!("decode character '{name}' (account '{account}') during legacy key wipe"))?;
        let removed = strip_player_keys(&mut player);
        if removed == 0 {
            continue;
        }
        normalize_inventory(&mut player)?;
        let encoded = encode_player(&player)?;
        let next_revision = revision
            .checked_add(1)
            .context("player revision overflow during legacy key wipe")?;
        tx.execute(
            "UPDATE characters SET data = ?3, revision = ?4 WHERE account = ?1 AND name = ?2",
            params![account, name, encoded, next_revision],
        )?;
        report.characters_cleared += 1;
        report.keys_cleared = report.keys_cleared.saturating_add(removed);
    }

    let summary = format!(
        "scanned={};cleared_chars={};cleared_keys={};at_ms={}",
        report.characters_scanned,
        report.characters_cleared,
        report.keys_cleared,
        saved_at_unix_ms()
    );
    tx.execute(
        "INSERT INTO db_meta (key, value) VALUES (?1, ?2)",
        params![MIGRATION_KEY, summary],
    )?;
    tx.commit()?;

    tracing::info!(
        characters_scanned = report.characters_scanned,
        characters_cleared = report.characters_cleared,
        keys_cleared = report.keys_cleared,
        "Completed one-time legacy lost chest key wipe migration"
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{
        init_schema, load_player_record, save_player, verify_account, PLAYER_SAVE_VERSION,
    };
    use xlqy3_shared::models::ItemSlot;

    struct TempDb {
        dir: std::path::PathBuf,
        url: String,
    }

    impl TempDb {
        fn new(label: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "xlqy-legacy-lost-keys-{label}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("save.sqlite3");
            let url = format!("sqlite:{}", path.display());
            init_schema(&url).unwrap();
            Self { dir, url }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn item(name: &str, quantity: u16) -> Option<ItemSlot> {
        Some(ItemSlot {
            name: name.into(),
            quantity,
            ..ItemSlot::default()
        })
    }

    #[test]
    fn one_time_wipe_clears_v15_and_pre_v15_lost_keys_preserves_other_items_and_is_idempotent() {
        let db = TempDb::new("idempotent");
        verify_account(&db.url, "acc1", "pw1").unwrap();
        verify_account(&db.url, "acc2", "pw2").unwrap();

        // Character 1: active v15 paged save with lost keys across bag, store, quick, cursor,
        // plus 五行 keys and normal items that MUST survive.
        let mut p1 = PlayerState {
            name: "测试侠客".into(),
            ..PlayerState::default()
        };
        p1.inventory.bag[0] = item("遗落宝箱钥匙", 15);
        p1.inventory.bag[42] = item("遗落宝箱钥匙", 7);
        p1.inventory.bag[1] = item("金宝箱钥匙", 4);
        p1.inventory.bag[2] = item("强化宝石", 9);
        p1.inventory.store[5] = item("遗落宝箱钥匙", 20);
        p1.inventory.store[6] = item("土宝箱钥匙", 3);
        p1.inventory.quick[0] = item("遗落宝箱钥匙", 2);
        p1.inventory.cursor = item("遗落宝箱钥匙", 1);
        save_player(&db.url, "acc1", &p1).unwrap();

        // Character 2: raw pre-v15 (v14 flat bag array) save inserted directly into SQLite.
        let mut p2 = PlayerState {
            name: "老存档角色".into(),
            ..PlayerState::default()
        };
        p2.inventory.bag[0] = item("遗落宝箱钥匙", 11);
        p2.inventory.bag[1] = item("水宝箱钥匙", 2);
        let mut v14_val: serde_json::Value =
            serde_json::from_str(&encode_player(&p2).unwrap()).unwrap();
        v14_val["version"] = serde_json::json!(14);
        // Convert sparse bag/store back to pre-v15 flat arrays to simulate an offline v14 row.
        let mut flat_bag = vec![serde_json::Value::Null; 100];
        flat_bag[0] = serde_json::to_value(item("遗落宝箱钥匙", 11)).unwrap();
        flat_bag[1] = serde_json::to_value(item("水宝箱钥匙", 2)).unwrap();
        let flat_store = vec![serde_json::Value::Null; 100];
        v14_val["player"]["inventory"]["bag"] = serde_json::Value::Array(flat_bag);
        v14_val["player"]["inventory"]["store"] = serde_json::Value::Array(flat_store);
        let v14_json = serde_json::to_string(&v14_val).unwrap();
        {
            let conn = local_sqlite::connect(&db.url).unwrap();
            conn.execute(
                "INSERT INTO characters (account, name, data, revision, deleted) VALUES (?1, ?2, ?3, 1, 0)",
                params!["acc2", "老存档角色", v14_json],
            )
            .unwrap();
        }

        // First run: wipes all 45 + 11 = 56 legacy keys across both characters.
        let first = run_once(&db.url).unwrap();
        assert!(!first.already_ran);
        assert_eq!(first.characters_scanned, 2);
        assert_eq!(first.characters_cleared, 2);
        assert_eq!(first.keys_cleared, 56);

        let loaded1 = load_player_record(&db.url, "acc1", "测试侠客")
            .unwrap()
            .unwrap()
            .player;
        assert!(loaded1
            .inventory
            .bag
            .iter()
            .chain(loaded1.inventory.store.iter())
            .chain(loaded1.inventory.quick.iter())
            .flatten()
            .all(|i| i.name != "遗落宝箱钥匙"));
        assert!(loaded1.inventory.cursor.is_none());
        assert_eq!(loaded1.inventory.bag[1].as_ref().unwrap().name, "金宝箱钥匙");
        assert_eq!(loaded1.inventory.bag[1].as_ref().unwrap().quantity, 4);
        assert_eq!(loaded1.inventory.bag[2].as_ref().unwrap().name, "强化宝石");
        assert_eq!(loaded1.inventory.store[6].as_ref().unwrap().name, "土宝箱钥匙");

        let loaded2 = load_player_record(&db.url, "acc2", "老存档角色")
            .unwrap()
            .unwrap()
            .player;
        assert!(loaded2
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|i| i.name != "遗落宝箱钥匙"));
        assert_eq!(loaded2.inventory.bag[1].as_ref().unwrap().name, "水宝箱钥匙");

        // After migration, player earns a brand-new key and server restarts.
        let mut earned = loaded1;
        earned.inventory.bag[0] = item("遗落宝箱钥匙", 2);
        save_player(&db.url, "acc1", &earned).unwrap();

        let second = run_once(&db.url).unwrap();
        assert!(second.already_ran);
        assert_eq!(second.keys_cleared, 0);

        let after_restart = load_player_record(&db.url, "acc1", "测试侠客")
            .unwrap()
            .unwrap()
            .player;
        assert_eq!(
            after_restart.inventory.bag[0].as_ref().unwrap().name,
            "遗落宝箱钥匙"
        );
        assert_eq!(after_restart.inventory.bag[0].as_ref().unwrap().quantity, 2);

        // Login-time safety net: an offline pre-v15 save decoded later STILL strips legacy keys,
        // while a v15 save decoded later preserves newly earned keys.
        let (decoded_v14, migrated_v14) = crate::db::decode_player(&v14_json).unwrap();
        assert!(migrated_v14);
        assert!(decoded_v14
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|i| i.name != "遗落宝箱钥匙"));
        assert_eq!(decoded_v14.inventory.bag[1].as_ref().unwrap().name, "水宝箱钥匙");

        let v15_json = encode_player(&after_restart).unwrap();
        let v15_env: serde_json::Value = serde_json::from_str(&v15_json).unwrap();
        assert_eq!(v15_env["version"].as_u64(), Some(u64::from(PLAYER_SAVE_VERSION)));
        let (decoded_v15, _) = crate::db::decode_player(&v15_json).unwrap();
        assert_eq!(
            decoded_v15.inventory.bag[0].as_ref().unwrap().quantity,
            2,
            "v15 saves must retain newly earned keys"
        );
    }
}
