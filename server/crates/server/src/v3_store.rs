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

use rusqlite::{params, Connection};
use xlqy3_shared::v3::bag::V3InfiniteBag;
use xlqy3_shared::v3::dungeons_ranking::TowerRankingEntry;
use xlqy3_shared::v3::dynamic_rates::SoftPityState;
use xlqy3_shared::v3::economy_cycle::DailyCoreCapTracker;
use xlqy3_shared::v3::equipment::EquipFilterRule;
use xlqy3_shared::v3::pets_gacha::GachaPityState;
use xlqy3_shared::v3::titles::PlayerTitleState;

pub const V3_SCHEMA_VERSION: i64 = 3;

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

pub struct V3SqliteStore {
    conn: Connection,
}

impl V3SqliteStore {
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("sqlite open: {e}"))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_file(path: &std::path::Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("sqlite open: {e}"))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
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
        let _ = self.conn.execute(
            "ALTER TABLE v3_player_state ADD COLUMN titles_json TEXT NOT NULL DEFAULT '{}'",
            [],
        );
        let _ = self.conn.execute(
            "ALTER TABLE v3_player_state ADD COLUMN daily_caps_json TEXT NOT NULL DEFAULT '{}'",
            [],
        );
        self.conn
            .execute(
                "INSERT OR REPLACE INTO v3_meta (key, value) VALUES ('schema_version', ?1)",
                params![V3_SCHEMA_VERSION],
            )
            .map_err(|e| format!("v3 meta write: {e}"))?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64, String> {
        self.conn
            .query_row(
                "SELECT value FROM v3_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("v3 meta read: {e}"))
    }

    pub fn save_player(&self, rec: &V3PlayerRecord, now_ms: u64) -> Result<(), String> {
        let money_i64 = i64::try_from(rec.money)
            .map_err(|_| "money exceeds SQLite i64::MAX safe boundary".to_string())?;
        let bag_json = serde_json::to_string(&rec.bag).map_err(|e| e.to_string())?;
        let filter_json = serde_json::to_string(&rec.filter_rule).map_err(|e| e.to_string())?;
        let soft_pity_json = serde_json::to_string(&rec.soft_pity).map_err(|e| e.to_string())?;
        let gacha_pity_json = serde_json::to_string(&rec.gacha_pity).map_err(|e| e.to_string())?;
        let titles_json = serde_json::to_string(&rec.titles).map_err(|e| e.to_string())?;
        let daily_caps_json = serde_json::to_string(&rec.daily_caps).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO v3_player_state
                 (player_name, money, bag_json, filter_json, soft_pity_json, gacha_pity_json, titles_json, daily_caps_json, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    rec.player_name,
                    money_i64,
                    bag_json,
                    filter_json,
                    soft_pity_json,
                    gacha_pity_json,
                    titles_json,
                    daily_caps_json,
                    now_ms as i64
                ],
            )
            .map_err(|e| format!("v3 save_player: {e}"))?;
        Ok(())
    }

    pub fn load_player(&self, player_name: &str) -> Result<Option<V3PlayerRecord>, String> {
        let mut stmt = self
            .conn
            .prepare(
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

    pub fn record_tower_entry(&self, week_key: &str, entry: &TowerRankingEntry) -> Result<(), String> {
        self.conn
            .execute(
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
                params![
                    week_key,
                    entry.player_name,
                    entry.profession,
                    entry.highest_floor as i64,
                    entry.clear_time_ms as i64
                ],
            )
            .map_err(|e| format!("v3 record_tower_entry: {e}"))?;
        Ok(())
    }

    pub fn load_tower_week(&self, week_key: &str) -> Result<Vec<TowerRankingEntry>, String> {
        let mut stmt = self
            .conn
            .prepare(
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

    pub fn mark_week_settled(
        &self,
        week_key: &str,
        settled_at_ms: u64,
        recipient_count: usize,
    ) -> Result<bool, String> {
        let changed = self
            .conn
            .execute(
                "INSERT OR IGNORE INTO v3_weekly_settlements (week_key, settled_at_ms, recipient_count)
                 VALUES (?1, ?2, ?3)",
                params![week_key, settled_at_ms as i64, recipient_count as i64],
            )
            .map_err(|e| e.to_string())?;
        Ok(changed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(loaded.titles.equipped_title_id.as_deref(), Some("starter_welcome"));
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
        assert!(store.mark_week_settled("2026-W51", 1_700_100_000_000, 1).unwrap());
        // Idempotent: second settle for same week returns false!
        assert!(!store.mark_week_settled("2026-W51", 1_700_100_000_000, 1).unwrap());
    }
}
