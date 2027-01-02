//! Live XLQY 3.0 server coordinator tying together all config-driven 3.0
//! systems with zero orphaned modules:
//! - Startup-loaded `v3_config` (`data/v3/*.json`)
//! - 90-minute 华中 「灵气潮汐」 broadcast tick & HUD 「天时灵气看板」
//! - Live World Boss scheduler (individual highest-damage ownership, clickable
//!   walk-only coord announcements, fixed Boss guaranteed 神器, rare Boss
//!   random-special-affix upgradable mounts)
//! - Monster kill dispatch (`v3_loot` + 6 传世神兽 passives + `V3InfiniteBag`)
//! - 0% tax traditional stall transfer (preserving live 24h enchant & pet-bound 灵泉)
//! - `天兽令` gacha pull (120/25 transparent hard pity)
//! - Weekly Sunday 24:00 通天塔 Ranking mail settlement & fresh v3 SQLite persistence.

mod boss_notice;
mod combat_power;
mod equipment;
mod gear;
pub(crate) mod kept_bosses;
mod kills;
mod migration;
mod mount_bosses;
mod records;
mod session_action;
pub use combat_power::{compute_player_combat_power, map_underpower_multipliers};
pub use gear::Wearer;
pub(crate) use gear::{ordinary_equipment, refresh_enchants, GearTable};
pub(crate) use kills::BossSettlement;
pub(crate) use migration::migrate_legacy_bag_on_login;
pub(crate) use session_action::dungeon_page;
mod stalls;
mod tick;
mod timed_realm;
mod titles;
mod tower;
pub(crate) mod wardrobe;
mod wire_state;
pub mod world_bag;
pub(crate) use timed_realm::{sanitize_expired_timed_realm_on_login, tick_timed_realms};

use std::collections::BTreeMap;

use rand::Rng;
use xlqy3_shared::models::{AscClass, ItemSlot, PlayerState};
use xlqy3_shared::v3::codec::{
    V3ActionKind, V3CombatPowerWire, V3DailyCapWire, V3EquipFilterWire, V3GachaOutcomeWire,
    V3MapRecWire, V3RealmOptionWire, V3StateWire, V3TideMapWire, V3TimedRealmTierWire,
    V3TitleEntryWire,
    V3TitleMilestoneWire, V3TowerRankRowWire,
};
use xlqy3_shared::v3::combat_power::{
    assess_map_for_cp, build_map_recommendations, compute_combat_power,
    underpower_combat_multipliers, CombatPowerBreakdown, CombatPowerInput, MapDifficultyStatus,
};
use xlqy3_shared::v3::config::{EquipTier, MapTrack};
use xlqy3_shared::v3::currency::credit_money;
use xlqy3_shared::v3::dungeons_ranking::{
    ranking_tier, sort_tower_ranking, tower_floor_reward, TowerRankingEntry,
};
use xlqy3_shared::v3::dynamic_rates::{build_sky_board_snapshot, SkyBoardSnapshot};
use xlqy3_shared::v3::economy_cycle::{
    cap_kind_for_rare_consumable, execute_alchemy_craft, execute_filter_purify_with_money,
    execute_material_repair_tier, DailyCoreCapKind, DailyCoreCapTracker,
};
use xlqy3_shared::v3::equipment::{
    price_temp_enchant, recycle_tiers_batch, should_keep_bag_slot, RecycleSummary,
    TempEnchantReceipt,
};
use xlqy3_shared::v3::pets_gacha::{active_mythic_passive, pull_beast_token, GachaRewardTier};
use xlqy3_shared::v3::titles::{
    compute_effective_titles, equip_title, prune_expired_titles, revoke_title, unlock_title,
    PlayerTitleState, TitleUnlockOutcome,
};
use xlqy3_shared::v3::world_boss::{
    effective_boss_respawn_ms, format_boss_spawn_announcement, roll_fixed_boss_loot,
    roll_rare_world_boss_loot, BossDamageLedger, FixedBossLoot, MountBossLoot,
    RareWorldBossLoot,
};

use crate::v3_config;
use crate::v3_loot::{
    luck_tide_broadcast_message, resolve_monster_kill_loot, MonsterKillLootOutcome,
};
use crate::v3_store::{TowerHistory, V3PlayerRecord, V3Unsaved};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossKind {
    Fixed,
    Rare,
    /// It exists for its mount (`mount_bosses`).
    Mount,
}

#[derive(Debug, Clone)]
pub struct LiveBossInstance {
    pub boss_id: String,
    pub name: String,
    pub map_name: String,
    pub coord: [i32; 2],
    pub kind: BossKind,
    pub alive: bool,
    pub next_spawn_ms: u64,
    pub damage_ledger: BossDamageLedger,
}

#[derive(Debug, Clone)]
pub enum BossKillOutcome {
    Fixed {
        owner: String,
        loot: FixedBossLoot,
    },
    Rare {
        owner: String,
        loot: RareWorldBossLoot,
    },
    Mount {
        owner: String,
        loot: MountBossLoot,
    },
}

/// Authoritative XLQY 3.0 runtime service held by the server.
pub struct V3RuntimeService {
    /// What the next save writes ([`crate::world::World::save_v3_changes`]).
    pub(crate) unsaved: V3Unsaved,
    /// The account of every character whose record was read from storage, or
    /// found missing there. Only their records are saved: anything else
    /// would replace a record nobody has read. `None`: there is no storage.
    owners: Option<BTreeMap<String, String>>,
    pub last_tide_window: Option<u64>,
    pub next_rare_wave_ms: Option<u64>,
    pub bosses: BTreeMap<String, LiveBossInstance>,
    pub next_equip_uid: u64,
    pub players: BTreeMap<String, V3PlayerRecord>,
    /// The bag of everybody who has none yet.
    empty_bag: crate::item_ledger::Bag,
    gear: GearTable,
    /// Who played since the server started, for what is made for one of them
    /// who is away ([`Self::wearer`]).
    seen: BTreeMap<String, Wearer>,
    pub last_gacha_rewards: BTreeMap<String, String>,
    /// The number of each character's last pull in this run of the server.
    pub gacha_pull_seqs: BTreeMap<String, u64>,
    /// The highest of them ([`Self::next_gacha_pull_seq`]).
    last_gacha_pull_seq: u64,
    pub last_gacha_batches: BTreeMap<String, Vec<V3GachaOutcomeWire>>,
    pub tower_week_cache: BTreeMap<String, Vec<TowerRankingEntry>>,
    /// Transient 5-min / 1-min expiry warning flags keyed by `(player_name, expires_at_ms)`.
    pub(crate) timed_realm_warnings: BTreeMap<(String, u64), u8>,
    /// Transient throttle timestamps (`unix_ms`) while a `TimedRealmExit` is in flight.
    pub(crate) timed_realm_exiting: BTreeMap<String, u64>,
    /// Active ranking #1 crown title holders (`title_id -> holder_player_name`).
    pub current_crowns: BTreeMap<String, String>,
    /// True once the initial startup ranking crown reconciliation has completed.
    pub(crate) crowns_initialized: bool,
}

impl V3RuntimeService {
    /// Without storage: for tools and tests.
    pub fn without_storage() -> Self {
        Self::new(TowerHistory::default(), None)
    }

    pub(crate) fn with_storage(history: TowerHistory) -> Self {
        Self::new(history, Some(BTreeMap::new()))
    }

    fn new(history: TowerHistory, owners: Option<BTreeMap<String, String>>) -> Self {
        Self {
            unsaved: V3Unsaved::default(),
            owners,
            last_tide_window: None,
            next_rare_wave_ms: None,
            bosses: BTreeMap::new(),
            next_equip_uid: 10_000,
            players: BTreeMap::new(),
            empty_bag: Default::default(),
            gear: GearTable::default(),
            seen: BTreeMap::new(),
            last_gacha_rewards: BTreeMap::new(),
            gacha_pull_seqs: BTreeMap::new(),
            last_gacha_pull_seq: 0,
            last_gacha_batches: BTreeMap::new(),
            tower_week_cache: history.weeks,
            timed_realm_warnings: BTreeMap::new(),
            timed_realm_exiting: BTreeMap::new(),
            current_crowns: BTreeMap::new(),
            crowns_initialized: false,
        }
    }

    /// The number of a new pull. A client shows a result only when its number
    /// is higher than the last one it saw, and it stays open over a restart
    /// and a change of the character. So all characters share one rising
    /// number, and the clock carries it over a restart: pulls never come
    /// faster than one per millisecond for long.
    ///
    /// In one run no number comes twice, whatever the clock does. Set back
    /// between two runs, it gives lower numbers: a client that stayed open
    /// shows no results until the clock is past the old time or it restarts.
    fn next_gacha_pull_seq(&mut self, now_ms: u64) -> u64 {
        self.last_gacha_pull_seq = now_ms.max(self.last_gacha_pull_seq.saturating_add(1));
        self.last_gacha_pull_seq
    }

    pub fn sky_board(&self, now_ms: u64) -> SkyBoardSnapshot {
        let cfg = v3_config::current();
        build_sky_board_snapshot(now_ms, &cfg.dynamic_rates)
    }
}

#[cfg(test)]
mod gacha_number_tests;
#[cfg(test)]
mod gear_tests;
#[cfg(test)]
mod kills_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod repair_tests;
#[cfg(test)]
mod wardrobe_tests;
#[cfg(test)]
mod tests;
