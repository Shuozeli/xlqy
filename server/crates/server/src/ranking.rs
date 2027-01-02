//! Source `top10_0`..`top10_5` + XLQY 3.0 `top10_7` (华中击杀榜) & `top10_8`
//! (装备收集榜) ranking projection, snapshot cache, and #1 crown resolution.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use crate::guild::GuildRegistry;
use crate::social::PkRules;
use crate::v3_store::{EquipCollectionCodex, V3PlayerRecord};
use xlqy3_shared::models::{Gender, PlayerState, TopTenRow};

fn gender_label(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => xlqy3_shared::tr!("男"),
        Gender::Female => xlqy3_shared::tr!("女"),
    }
}

/// The original's 财富 page. It is gone: nobody sees what others own.
pub(crate) const WEALTH: u8 = 2;
/// XLQY 3.0 weekly 华中 (Central China) monster kill leaderboard.
pub(crate) const CENTRAL_CHINA_KILLS: u8 = 7;
/// XLQY 3.0 self-found equipment collection codex leaderboard.
pub(crate) const EQUIP_COLLECTION: u8 = 8;

/// Dynamic #1 crown title IDs (explicitly excluding `杀手榜` category 4).
pub const CROWN_LEVEL: &str = "rank1_level";
pub const CROWN_NUMEN: &str = "rank1_numen";
pub const CROWN_FAVOR: &str = "rank1_favor";
pub const CROWN_GUILD_MASTER: &str = "rank1_guild_master";
pub const CROWN_HUAZHONG_KILLS: &str = "rank1_huazhong_kills";
pub const CROWN_EQUIP_COLLECTION: &str = "rank1_equip_collection";

pub const ALL_RANKING_CROWN_IDS: [&str; 6] = [
    CROWN_LEVEL,
    CROWN_NUMEN,
    CROWN_FAVOR,
    CROWN_GUILD_MASTER,
    CROWN_HUAZHONG_KILLS,
    CROWN_EQUIP_COLLECTION,
];

/// Minimum eligibility floors so fresh/empty servers never hand #1 crowns to rank-0 characters.
pub const MIN_CROWN_LEVEL: u8 = 30;
pub const MIN_CROWN_NUMEN: i32 = 100;
pub const MIN_CROWN_FAVOR: i32 = 100;
pub const MIN_CROWN_GUILD_MEMBERS: usize = 2;
pub const MIN_CROWN_HUAZHONG_WEEKLY_KILLS: u64 = 100;
pub const MIN_CROWN_EQUIP_COLLECTION_SCORE: u64 = 300;

/// Combined character + V3 record snapshot used for ranking computation.
#[derive(Debug, Clone)]
pub struct RankingPlayerSnapshot {
    pub player: PlayerState,
    pub v3: Option<V3PlayerRecord>,
}

/// Cached top-10 rows for `C2sTopTenRequest`, updated on startup & every 15 minutes.
#[derive(Debug, Clone, Default)]
pub(crate) struct RankingCache {
    pub(crate) populated: bool,
    pub(crate) categories: BTreeMap<u8, Vec<TopTenRow>>,
}

fn player_metric(player: &PlayerState, category: u8) -> i128 {
    match category {
        0 => i128::from(player.level),
        1 => i128::from(player.numen),
        3 => i128::from(player.favor),
        4 => i128::from(player.honor_v2),
        _ => 0,
    }
}

/// Sort key of `category`. The level ranking orders by ascension stage
/// first (an ascended level 1 outranks a white-name level 60; the remake
/// resets the level on 一至三飞), then by level; the cell still shows the level.
fn rank_key(player: &PlayerState, category: u8) -> (u8, i128) {
    let stage = if category == 0 {
        player.asc_class as u8
    } else {
        0
    };
    (stage, player_metric(player, category))
}

pub fn player_rows(players: &[PlayerState], category: u8) -> Vec<TopTenRow> {
    if category > 4 || category == WEALTH {
        return Vec::new();
    }
    mmorpg_leaderboard::top_n(
        players,
        10,
        |player| rank_key(player, category),
        |player| player.name.clone(),
    )
    .into_iter()
    .map(|player| TopTenRow {
        item0: player.name.clone(),
        item1: gender_label(player.gender).into(),
        item2: player.profession.display_name().into(),
        item3: player_metric(player, category).to_string(),
    })
    .collect()
}

fn effective_equip_codex(entry: &RankingPlayerSnapshot) -> EquipCollectionCodex {
    let mut codex = entry
        .v3
        .as_ref()
        .map(|rec| rec.equip_codex.clone())
        .unwrap_or_default();
    if !codex.backfilled {
        codex.backfill_veteran_once(&entry.player);
    }
    codex
}

fn huazhong_kill_key(entry: &RankingPlayerSnapshot, week_id: i64) -> (u64, u64, u64) {
    let Some(stats) = entry.v3.as_ref().map(|rec| &rec.central_china_kills) else {
        return (0, 0, 0);
    };
    let weekly = stats.weekly_for(week_id);
    (weekly, stats.elite_total, stats.total)
}

/// Category `7` (`华中击杀榜`): top 10 by weekly non-instance 华中 monster kills.
pub fn central_china_kill_rows(
    entries: &[RankingPlayerSnapshot],
    week_id: i64,
) -> Vec<TopTenRow> {
    let scored: Vec<(&RankingPlayerSnapshot, (u64, u64, u64))> = entries
        .iter()
        .filter_map(|entry| {
            let key = huazhong_kill_key(entry, week_id);
            (key.0 > 0).then_some((entry, key))
        })
        .collect();
    mmorpg_leaderboard::top_n(
        &scored,
        10,
        |(_, key)| *key,
        |(entry, _)| entry.player.name.clone(),
    )
    .into_iter()
    .map(|(entry, (weekly, elite, _total))| TopTenRow {
        item0: entry.player.name.clone(),
        item1: gender_label(entry.player.gender).into(),
        item2: entry.player.profession.display_name().into(),
        item3: xlqy3_shared::tr!("{} (精英{})", weekly, elite),
    })
    .collect()
}

/// Category `8` (`装备收集榜`): top 10 by provenance-locked self-found drop codex score.
pub fn equip_collection_rows(entries: &[RankingPlayerSnapshot]) -> Vec<TopTenRow> {
    let scored: Vec<(&RankingPlayerSnapshot, u64, usize, usize)> = entries
        .iter()
        .filter_map(|entry| {
            let codex = effective_equip_codex(entry);
            let score = codex.total_score();
            (score > 0).then_some((entry, score, codex.divine_count(), codex.total_count()))
        })
        .collect();
    mmorpg_leaderboard::top_n(
        &scored,
        10,
        |(_, score, divines, total)| (*score, *divines, *total),
        |(entry, _, _, _)| entry.player.name.clone(),
    )
    .into_iter()
    .map(|(entry, score, divines, total)| TopTenRow {
        item0: entry.player.name.clone(),
        item1: gender_label(entry.player.gender).into(),
        item2: entry.player.profession.display_name().into(),
        item3: xlqy3_shared::tr!("{}分 ({}神/{}件)", score, divines, total),
    })
    .collect()
}

/// Compute the #1 crown recipient for each eligible ranking board.
///
/// Anti-PK-griefing invariants:
/// 1. `杀手榜` (category 4) is NEVER awarded a crown.
/// 2. Currently red-named characters (`pk_rules.is_red(player)`) are skipped
///    and never selected for any crown (including `天下第一帮主`).
/// 3. Each board enforces a minimum activity/progress threshold.
pub fn compute_crown_winners(
    entries: &[RankingPlayerSnapshot],
    guilds: &GuildRegistry,
    pk_rules: &PkRules,
    week_id: i64,
) -> BTreeMap<&'static str, Option<String>> {
    let mut winners = BTreeMap::new();
    let is_red_by_name: HashMap<&str, bool> = entries
        .iter()
        .map(|e| (e.player.name.as_str(), pk_rules.is_red(&e.player)))
        .collect();

    let best_player = |predicate: &dyn Fn(&RankingPlayerSnapshot) -> Option<(u128, u128, u128)>| {
        entries
            .iter()
            .filter(|e| !pk_rules.is_red(&e.player))
            .filter_map(|e| predicate(e).map(|key| (key, Reverse(e.player.name.as_str()), &e.player.name)))
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, _, name)| name.clone())
    };

    winners.insert(
        CROWN_LEVEL,
        best_player(&|e| {
            let stage = e.player.asc_class as u8;
            if stage == 0 && e.player.level < MIN_CROWN_LEVEL {
                return None;
            }
            Some((u128::from(stage), u128::from(e.player.level), 0))
        }),
    );
    winners.insert(
        CROWN_NUMEN,
        best_player(&|e| {
            (e.player.numen >= MIN_CROWN_NUMEN)
                .then_some((e.player.numen as u128, 0, 0))
        }),
    );
    winners.insert(
        CROWN_FAVOR,
        best_player(&|e| {
            (e.player.favor >= MIN_CROWN_FAVOR)
                .then_some((e.player.favor as u128, 0, 0))
        }),
    );
    winners.insert(
        CROWN_HUAZHONG_KILLS,
        best_player(&|e| {
            let (weekly, elite, total) = huazhong_kill_key(e, week_id);
            (weekly >= MIN_CROWN_HUAZHONG_WEEKLY_KILLS)
                .then_some((u128::from(weekly), u128::from(elite), u128::from(total)))
        }),
    );
    winners.insert(
        CROWN_EQUIP_COLLECTION,
        best_player(&|e| {
            let codex = effective_equip_codex(e);
            let score = codex.total_score();
            (score >= MIN_CROWN_EQUIP_COLLECTION_SCORE).then_some((
                u128::from(score),
                codex.divine_count() as u128,
                codex.total_count() as u128,
            ))
        }),
    );
    let guild_master = guilds
        .guilds
        .values()
        .filter(|g| g.members.len() >= MIN_CROWN_GUILD_MEMBERS)
        .filter(|g| !is_red_by_name.get(g.master.as_str()).copied().unwrap_or(false))
        .max_by(|a, b| {
            (a.level, a.members.len())
                .cmp(&(b.level, b.members.len()))
                .then_with(|| Reverse(a.name.as_str()).cmp(&Reverse(b.name.as_str())))
        })
        .map(|g| g.master.clone());
    winners.insert(CROWN_GUILD_MASTER, guild_master);

    winners
}

/// Overlay live online characters and live V3 records onto a storage snapshot.
pub(crate) fn overlay_online_snapshot(
    db_rows: Vec<(PlayerState, Option<V3PlayerRecord>)>,
    world: &crate::world::World,
) -> Vec<RankingPlayerSnapshot> {
    let mut by_name: HashMap<String, RankingPlayerSnapshot> = db_rows
        .into_iter()
        .map(|(player, v3)| (player.name.clone(), RankingPlayerSnapshot { player, v3 }))
        .collect();
    for online in world.online.values() {
        let live_v3 = world.v3.players.get(&online.name).cloned();
        match by_name.get_mut(&online.name) {
            Some(entry) => {
                entry.player = online.clone();
                if live_v3.is_some() {
                    entry.v3 = live_v3;
                }
            }
            None => {
                by_name.insert(
                    online.name.clone(),
                    RankingPlayerSnapshot {
                        player: online.clone(),
                        v3: live_v3,
                    },
                );
            }
        }
    }
    for (name, rec) in &world.v3.players {
        if let Some(entry) = by_name.get_mut(name) {
            entry.v3 = Some(rec.clone());
        }
    }
    let mut entries: Vec<RankingPlayerSnapshot> = by_name.into_values().collect();
    entries.sort_by(|a, b| a.player.name.cmp(&b.player.name));
    entries
}

/// Apply a storage snapshot to `world`: refresh `source_level_ranks`, update
/// `ranking_cache` for categories `0, 1, 3, 4, 5, 7, 8`, and reconcile crowns.
pub(crate) fn apply_ranking_snapshot(
    world: &mut crate::world::World,
    db_rows: Vec<(PlayerState, Option<V3PlayerRecord>)>,
) {
    let now_ms = world.simulation_clock.unix_time_ms();
    let week_id = crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(now_ms));
    let entries = overlay_online_snapshot(db_rows, world);
    let players: Vec<PlayerState> = entries.iter().map(|e| e.player.clone()).collect();

    world.source_level_ranks = level_ranks(&players);
    world.ranking_cache.categories.insert(0, player_rows(&players, 0));
    world.ranking_cache.categories.insert(1, player_rows(&players, 1));
    world.ranking_cache.categories.insert(3, player_rows(&players, 3));
    world.ranking_cache.categories.insert(4, player_rows(&players, 4));
    world
        .ranking_cache
        .categories
        .insert(5, guild_rows(&world.guilds));
    world
        .ranking_cache
        .categories
        .insert(CENTRAL_CHINA_KILLS, central_china_kill_rows(&entries, week_id));
    world
        .ranking_cache
        .categories
        .insert(EQUIP_COLLECTION, equip_collection_rows(&entries));
    world.ranking_cache.populated = true;

    let winners = compute_crown_winners(&entries, &world.guilds, &world.data.pk_rules, week_id);
    world.reconcile_ranking_crowns(winners, now_ms);
}

/// Source `top1000` size: `QueryTop1000` numbers its rows from 1, and
/// `m_Top1000.GetInt("排名", name, 0)` gives 0 (没有排名) to everyone else.
pub const SOURCE_TOP_RANKED_PLAYERS: usize = 1_000;

/// Source `QueryTop1000` (GameServer GameMain.cpp:7811-7822): the 全区排名
/// table, name to 1-based rank. The selected database view is not in the
/// source tree, so the level ranking (`top10_0` order) stands in for it.
pub fn level_ranks(players: &[PlayerState]) -> HashMap<String, i32> {
    mmorpg_leaderboard::rank_map(
        players,
        SOURCE_TOP_RANKED_PLAYERS,
        |player| rank_key(player, 0),
        |player| player.name.clone(),
    )
    .into_iter()
    .map(|(name, rank)| (name, rank as i32))
    .collect()
}

/// Reload rankings from storage off the game thread (start-up and every 15 minutes),
/// refreshing `source_level_ranks`, `ranking_cache`, and ranking #1 crown titles.
pub async fn refresh_rankings(world: &crate::world::SharedWorld, storage_url: &str) {
    let url = storage_url.to_string();
    let loaded =
        tokio::task::spawn_blocking(move || crate::db::active_players_with_v3(&url)).await;
    match loaded {
        Ok(Ok(rows)) => {
            crate::session::world_job::on_world(world, |job_world| {
                apply_ranking_snapshot(job_world, rows);
            })
            .await;
        }
        Ok(Err(error)) => tracing::warn!(%error, "ranking refresh failed"),
        Err(error) => tracing::warn!(%error, "ranking refresh task failed"),
    }
}

pub fn guild_rows(registry: &GuildRegistry) -> Vec<TopTenRow> {
    let guilds: Vec<_> = registry.guilds.values().collect();
    mmorpg_leaderboard::top_n(
        &guilds,
        10,
        |guild| (guild.level, guild.members.len()),
        |guild| guild.name.clone(),
    )
    .into_iter()
    .map(|guild| TopTenRow {
        item0: guild.name.clone(),
        item1: guild.level.to_string(),
        item2: guild.members.len().to_string(),
        item3: guild.master.clone(),
    })
    .collect()
}

#[cfg(test)]
#[path = "ranking_tests.rs"]
mod crown_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guild::GuildRegistry;
    use xlqy3_shared::models::Profession;

    #[test]
    fn player_rankings_include_offline_inputs_and_source_cells() {
        let mut low = PlayerState {
            name: "乙".into(),
            profession: Profession::Taoist,
            gender: Gender::Female,
            level: 20,
            gold: 10,
            store_gold: 90,
            ..PlayerState::default()
        };
        let high = PlayerState {
            name: "甲".into(),
            profession: Profession::Scholar,
            level: 30,
            gold: 80,
            store_gold: 40,
            ..PlayerState::default()
        };
        low.honor_v2 = 500;
        low.honor = 0;

        assert_eq!(
            player_rows(&[low.clone(), high.clone()], 0)[0],
            TopTenRow {
                item0: "甲".into(),
                item1: "男".into(),
                item2: "儒家".into(),
                item3: "30".into(),
            }
        );
        assert_eq!(player_rows(&[low, high], WEALTH), Vec::new());
    }

    #[test]
    fn level_ranks_follow_the_level_order_and_stop_at_one_thousand() {
        // Arrange
        let players: Vec<PlayerState> = (0..1_001)
            .map(|index| PlayerState {
                name: format!("p{index:04}"),
                level: if index == 7 { 99 } else { 10 },
                ..PlayerState::default()
            })
            .collect();

        // Act
        let ranks = level_ranks(&players);

        // Assert
        assert_eq!(ranks.len(), SOURCE_TOP_RANKED_PLAYERS);
        assert_eq!(ranks["p0007"], 1);
        assert_eq!(ranks["p0000"], 2);
        assert!(!ranks.contains_key("p1000"));
    }

    #[test]
    fn level_ranking_orders_by_ascension_stage_before_level() {
        // Arrange
        let white = PlayerState {
            name: "白名".into(),
            level: 60,
            ..PlayerState::default()
        };
        let ascended = PlayerState {
            name: "一飞".into(),
            level: 5,
            asc_class: xlqy3_shared::models::AscClass::First,
            ..PlayerState::default()
        };

        // Act
        let rows = player_rows(&[white, ascended], 0);

        // Assert
        let order: Vec<_> = rows.iter().map(|row| (row.item0.as_str(), row.item3.as_str())).collect();
        assert_eq!(order, [("一飞", "5"), ("白名", "60")]);
    }

    #[test]
    fn guild_rankings_use_level_member_count_and_master() {
        let mut registry = GuildRegistry::new();
        let mut founder = PlayerState {
            name: "帮主".into(),
            fame: 30,
            ..PlayerState::default()
        };
        registry.create("仙侣帮", &mut founder).unwrap();
        let rows = guild_rows(&registry);
        assert_eq!(
            rows,
            vec![TopTenRow {
                item0: "仙侣帮".into(),
                item1: "1".into(),
                item2: "1".into(),
                item3: "帮主".into(),
            }]
        );
    }
}
