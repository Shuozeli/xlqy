//! The 3.0 progress of a character: bag, filter, pity counters, titles.
//!
//! It is stored in the character's own row (`characters.v3`), so both are
//! always saved together, and a renamed, deleted or restored character keeps
//! exactly its own. The tower weeks have two tables of their own.
//!
//! The game thread never waits here. It notes what changed ([`V3Unsaved`]);
//! the saver writes it with the characters ([`crate::storage_snapshot`]).
//! What the game needs is read first: the tower weeks when the server
//! starts, a record before its character enters the world.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use xlqy3_shared::shared_part::Shared;
use xlqy3_shared::v3::bag::V3InfiniteBag;
use xlqy3_shared::v3::dungeons_ranking::TowerRankingEntry;
use xlqy3_shared::v3::dynamic_rates::SoftPityState;
use xlqy3_shared::v3::economy_cycle::DailyCoreCapTracker;
use xlqy3_shared::v3::equipment::EquipFilterRule;
use xlqy3_shared::v3::pets_gacha::GachaPityState;
use xlqy3_shared::v3::titles::PlayerTitleState;

/// How far a character is with the default that recycles drops (3.0.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterNews {
    /// Saved by an older server: an untouched rule is still the old default.
    #[default]
    OldDefault,
    /// The first recycled drop still has to say where to change the rule.
    Untold,
    /// The player was told, or has saved a rule.
    Known,
}

impl V3PlayerRecord {
    /// Give the new default to a character that never changed its rule.
    pub(crate) fn update_filter_default(&mut self) {
        if self.filter_news != FilterNews::OldDefault {
            return;
        }
        self.filter_news = FilterNews::Known;
        if self.filter_rule == EquipFilterRule::default_before_3_0_4() {
            self.filter_rule = EquipFilterRule::default();
            self.filter_news = FilterNews::Untold;
        }
    }
}

fn is_empty_bag(bag: &Shared<V3InfiniteBag>) -> bool {
    bag.is_empty() && bag.next_uid == 0
}

/// Weekly and lifetime 华中 (Central China) non-instance monster kill stats.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CentralChinaKillStats {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub elite_total: u64,
    #[serde(default)]
    pub week_id: i64,
    #[serde(default)]
    pub weekly: u64,
}

impl CentralChinaKillStats {
    pub fn record_kill(&mut self, week_id: i64, is_elite: bool) {
        if self.week_id != week_id {
            self.week_id = week_id;
            self.weekly = 0;
        }
        self.total = self.total.saturating_add(1);
        if is_elite {
            self.elite_total = self.elite_total.saturating_add(1);
        }
        self.weekly = self.weekly.saturating_add(1);
    }

    pub fn weekly_for(&self, current_week_id: i64) -> u64 {
        if self.week_id == current_week_id {
            self.weekly
        } else {
            0
        }
    }
}

/// Highest self-found tier and gold-affix count observed for one equipment template.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipCodexEntry {
    #[serde(default)]
    pub highest_tier: u8,
    #[serde(default)]
    pub max_gold_affixes: u8,
}

/// Provenance-locked self-found equipment drop codex (`装备收集图鉴`).
/// Trade, stall, and floor-pickup never record entries; only personal loot drops
/// (plus a one-time veteran backfill over worn/bound gear) count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipCollectionCodex {
    #[serde(default)]
    pub entries: BTreeMap<String, EquipCodexEntry>,
    #[serde(default)]
    pub backfilled: bool,
}

impl EquipCollectionCodex {
    pub fn record_drop(&mut self, name: &str, tier: u8, gold_affixes: u8) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() || tier < 2 {
            return false;
        }
        let clamped_tier = tier.min(4);
        let clamped_gold = gold_affixes.min(4);
        let entry = self.entries.entry(trimmed.to_owned()).or_default();
        let mut changed = false;
        if clamped_tier > entry.highest_tier {
            entry.highest_tier = clamped_tier;
            changed = true;
        }
        if clamped_tier >= 3 && clamped_gold > entry.max_gold_affixes {
            entry.max_gold_affixes = clamped_gold;
            changed = true;
        }
        changed
    }

    pub fn entry_score(entry: &EquipCodexEntry) -> u64 {
        let tier_pts: u64 = match entry.highest_tier {
            2 => 5,
            3 => 25,
            4.. => 100,
            _ => 0,
        };
        let gold_pts: u64 = if entry.highest_tier >= 3 {
            u64::from(entry.max_gold_affixes.min(4)) * 30
        } else {
            0
        };
        tier_pts + gold_pts
    }

    pub fn total_score(&self) -> u64 {
        self.entries
            .values()
            .map(Self::entry_score)
            .fold(0u64, u64::saturating_add)
    }

    pub fn divine_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| e.highest_tier >= 4)
            .count()
    }

    pub fn total_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| e.highest_tier >= 2)
            .count()
    }

    /// One-time veteran backfill scanning worn main gear (`equip[0..=7]`) and
    /// bound (`bound == true`) gear in bag/store. Sets `backfilled = true` so
    /// unbound/traded items can never inflate collection score later.
    pub fn backfill_veteran_once(&mut self, player: &xlqy3_shared::models::PlayerState) -> bool {
        if self.backfilled {
            return false;
        }
        self.backfilled = true;
        for item in player.inventory.equip.iter().take(8).flatten() {
            if item.kind <= 6 && item.item_class >= 2 {
                let gold = item
                    .innate_affixes
                    .iter()
                    .filter(|a| a.is_gold)
                    .count()
                    .min(4) as u8;
                self.record_drop(&item.name, item.item_class.clamp(0, 4) as u8, gold);
            }
        }
        for item in player
            .inventory
            .bag
            .iter()
            .chain(player.inventory.store.iter())
            .flatten()
        {
            if item.kind <= 6 && item.bound && item.item_class >= 2 {
                let gold = item
                    .innate_affixes
                    .iter()
                    .filter(|a| a.is_gold)
                    .count()
                    .min(4) as u8;
                self.record_drop(&item.name, item.item_class.clamp(0, 4) as u8, gold);
            }
        }
        true
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct V3PlayerRecord {
    /// The row it is stored in says whose it is.
    #[serde(skip)]
    pub player_name: String,
    #[serde(default, skip_serializing_if = "is_empty_bag")]
    pub bag: Shared<V3InfiniteBag>,
    pub filter_rule: EquipFilterRule,
    /// What the player knows of recycling by default ([`FilterNews`]).
    #[serde(default)]
    pub filter_news: FilterNews,
    pub soft_pity: SoftPityState,
    pub gacha_pity: GachaPityState,
    pub titles: PlayerTitleState,
    /// Empty (`{}`) in the oldest saves.
    #[serde(default, deserialize_with = "or_empty")]
    pub daily_caps: DailyCoreCapTracker,
    /// Player Wardrobe & Pet Transmog overrides + gold-only owned exclusives.
    #[serde(default)]
    pub wardrobe: xlqy3_shared::v3::wardrobe::PlayerWardrobeState,
    /// Timed secret-realm ticket expiries: `map_name -> expires_at_ms` (wall-clock Unix ms).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timed_realms: BTreeMap<String, u64>,
    /// Weekly and cumulative 华中 monster kill counters (category 7 leaderboard).
    #[serde(default)]
    pub central_china_kills: CentralChinaKillStats,
    /// Provenance-locked self-found equipment drop codex (category 8 leaderboard).
    #[serde(default)]
    pub equip_codex: EquipCollectionCodex,
}

fn or_empty<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<DailyCoreCapTracker, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok(DailyCoreCapTracker::default());
    }
    serde_json::from_value(value).map_err(serde::de::Error::custom)
}

/// The tower weeks, read when the server starts.
#[derive(Debug, Default)]
pub struct TowerHistory {
    /// Sorted by rank.
    pub weeks: BTreeMap<String, Vec<TowerRankingEntry>>,
}

/// What changed since the last save.
#[derive(Debug, Default)]
pub(crate) struct V3Unsaved {
    /// Characters whose record changed.
    pub players: BTreeSet<String>,
    pub tower: Vec<(String, TowerRankingEntry)>,
    /// A world boss appeared or died, or its time changed.
    pub bosses: bool,
}

impl V3Unsaved {
    pub(crate) fn is_empty(&self) -> bool {
        self.players.is_empty() && self.tower.is_empty() && !self.bosses
    }

    pub(crate) fn record(&mut self, record: &V3PlayerRecord) {
        if !self.players.contains(&record.player_name) {
            self.players.insert(record.player_name.clone());
        }
    }

    pub(crate) fn rename(&mut self, old_name: &str, new_name: &str) {
        if self.players.remove(old_name) {
            self.players.insert(new_name.to_owned());
        }
        rename_entries(&mut self.tower, old_name, new_name);
    }
}

/// Tower results that wait to be saved, under a character's new name.
pub(crate) fn rename_entries(
    tower: &mut [(String, TowerRankingEntry)],
    old_name: &str,
    new_name: &str,
) {
    for (_, entry) in tower {
        if entry.player_name == old_name {
            entry.player_name = new_name.to_owned();
        }
    }
}

/// Moves a save to records in the characters' rows. Before, they were in a
/// table by name, which a name's next owner could inherit.
pub(crate) const SCHEMA_RECORD_IN_CHARACTER: &str = "
ALTER TABLE characters ADD COLUMN v3 TEXT;
CREATE TABLE IF NOT EXISTS v3_tower_ranking (
    week_key TEXT NOT NULL,
    player_name TEXT NOT NULL,
    profession TEXT NOT NULL,
    highest_floor INTEGER NOT NULL,
    clear_time_ms INTEGER NOT NULL,
    PRIMARY KEY (week_key, player_name)
);
CREATE TABLE IF NOT EXISTS v3_player_state (
    player_name TEXT PRIMARY KEY,
    bag_json TEXT NOT NULL,
    filter_json TEXT NOT NULL,
    soft_pity_json TEXT NOT NULL,
    gacha_pity_json TEXT NOT NULL,
    titles_json TEXT NOT NULL DEFAULT '{}',
    daily_caps_json TEXT NOT NULL DEFAULT '{}'
);
UPDATE characters SET v3 = (
    SELECT json_object(
        'bag', json(old.bag_json),
        'filter_rule', json(old.filter_json),
        'soft_pity', json(old.soft_pity_json),
        'gacha_pity', json(old.gacha_pity_json),
        'titles', json(old.titles_json),
        'daily_caps', json(old.daily_caps_json))
    FROM v3_player_state AS old WHERE old.player_name = characters.name)
WHERE deleted = 0 OR NOT EXISTS (
    SELECT 1 FROM characters AS active
    WHERE active.deleted = 0 AND active.name = characters.name);
DROP TABLE v3_player_state;
DROP TABLE IF EXISTS v3_meta;
PRAGMA user_version = 5;";

pub(crate) fn encode(record: &V3PlayerRecord) -> Result<String, String> {
    serde_json::to_string(record).map_err(|error| error.to_string())
}

/// Store `json` in the row of a character that is already there.
pub(crate) fn write_record(
    conn: &Connection,
    account: &str,
    name: &str,
    json: &str,
) -> rusqlite::Result<()> {
    conn.prepare_cached("UPDATE characters SET v3 = ?3 WHERE account = ?1 AND name = ?2")?
        .execute(params![account, name, json])?;
    Ok(())
}

pub(crate) fn read_record(
    conn: &Connection,
    account: &str,
    name: &str,
) -> Result<Option<V3PlayerRecord>, String> {
    let json: Option<String> = conn
        .query_row(
            "SELECT v3 FROM characters WHERE account = ?1 AND name = ?2 AND deleted = 0",
            params![account, name],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .flatten();
    let Some(json) = json else {
        return Ok(None);
    };
    decode(&json, name).map(Some)
}

/// The record of the character `name`, from its row.
pub(crate) fn decode(json: &str, name: &str) -> Result<V3PlayerRecord, String> {
    let mut record: V3PlayerRecord =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    record.player_name = name.to_owned();
    Ok(record)
}

pub(crate) fn write_tower_row(
    conn: &Connection,
    week_key: &str,
    entry: &TowerRankingEntry,
) -> rusqlite::Result<()> {
    let mut stmt = conn
        .prepare_cached(
            "INSERT INTO v3_tower_ranking (week_key, player_name, profession, highest_floor, clear_time_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(week_key, player_name) DO UPDATE SET
               profession = excluded.profession,
               highest_floor = CASE
                 WHEN excluded.highest_floor > v3_tower_ranking.highest_floor THEN excluded.highest_floor
                 ELSE v3_tower_ranking.highest_floor
               END,
               clear_time_ms = CASE
                 WHEN excluded.highest_floor > v3_tower_ranking.highest_floor THEN excluded.clear_time_ms
                 WHEN excluded.highest_floor = v3_tower_ranking.highest_floor AND excluded.clear_time_ms < v3_tower_ranking.clear_time_ms THEN excluded.clear_time_ms
                 ELSE v3_tower_ranking.clear_time_ms
               END",
        )?;
    stmt.execute(params![
        week_key,
        entry.player_name,
        entry.profession,
        entry.highest_floor as i64,
        entry.clear_time_ms as i64
    ])?;
    Ok(())
}

pub(crate) fn query_tower_history(conn: &Connection) -> Result<TowerHistory, String> {
    let mut history = TowerHistory::default();
    let mut stmt = conn
        .prepare(
            "SELECT week_key, player_name, profession, highest_floor, clear_time_ms
             FROM v3_tower_ranking
             ORDER BY week_key, highest_floor DESC, clear_time_ms ASC, player_name ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                TowerRankingEntry {
                    player_name: row.get(1)?,
                    profession: row.get(2)?,
                    highest_floor: row.get::<_, i64>(3)? as u32,
                    clear_time_ms: row.get::<_, i64>(4)? as u64,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (week_key, entry) = row.map_err(|e| e.to_string())?;
        history.weeks.entry(week_key).or_default().push(entry);
    }
    Ok(history)
}

/// The tower results of a renamed character follow it.
pub(crate) fn rename_tower_rows(
    conn: &Connection,
    old_name: &str,
    new_name: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE OR REPLACE v3_tower_ranking SET player_name = ?2 WHERE player_name = ?1",
        params![old_name, new_name],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "v3_store_tests.rs"]
mod tests;
