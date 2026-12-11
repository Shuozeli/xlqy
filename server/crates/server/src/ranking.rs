//! Source `top10_0`..`top10_5` ranking projection.

use crate::guild::GuildRegistry;
use std::collections::HashMap;
use xlqy3_shared::models::{Gender, PlayerState, TopTenRow};

fn gender_label(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => xlqy3_shared::tr!("男"),
        Gender::Female => xlqy3_shared::tr!("女"),
    }
}

fn player_metric(player: &PlayerState, category: u8) -> i128 {
    match category {
        0 => i128::from(player.progress.level),
        1 => i128::from(player.progress.numen),
        // The selected database stored 财富 beside 现金 and 存款. The
        // standalone save model retains those components as gold/store_gold.
        2 => i128::from(player.wallet.gold) + i128::from(player.wallet.store_gold),
        3 => i128::from(player.relations.favor),
        4 => i128::from(player.standing.honor),
        _ => 0,
    }
}

/// Sort key of `category`. The level ranking orders by ascension stage
/// first (an ascended level 1 outranks a white-name level 60; the remake
/// resets the level on 一至三飞), then by level; the cell still shows the level.
fn rank_key(player: &PlayerState, category: u8) -> (u8, i128) {
    let stage = if category == 0 {
        player.profile.asc_class as u8
    } else {
        0
    };
    (stage, player_metric(player, category))
}

fn ranked_players(players: &[PlayerState], category: u8) -> Vec<&PlayerState> {
    let mut ranked: Vec<&PlayerState> = players.iter().collect();
    ranked.sort_by(|left, right| {
        rank_key(right, category)
            .cmp(&rank_key(left, category))
            .then_with(|| left.name.cmp(&right.name))
    });
    ranked
}

pub fn player_rows(players: &[PlayerState], category: u8) -> Vec<TopTenRow> {
    if category > 4 {
        return Vec::new();
    }
    ranked_players(players, category)
        .into_iter()
        .take(10)
        .map(|player| TopTenRow {
            item0: player.name.clone(),
            item1: gender_label(player.profile.gender).into(),
            item2: player.profile.profession.display_name().into(),
            item3: player_metric(player, category).to_string(),
        })
        .collect()
}

/// Source `top1000` size: `QueryTop1000` numbers its rows from 1, and
/// `m_Top1000.GetInt("排名", name, 0)` gives 0 (没有排名) to everyone else.
pub const SOURCE_TOP_RANKED_PLAYERS: usize = 1_000;

/// Source `QueryTop1000` (GameServer GameMain.cpp:7811-7822): the 全区排名
/// table, name to 1-based rank. The selected database view is not in the
/// source tree, so the level ranking (`top10_0` order) stands in for it.
pub fn level_ranks(players: &[PlayerState]) -> HashMap<String, i32> {
    ranked_players(players, 0)
        .into_iter()
        .take(SOURCE_TOP_RANKED_PLAYERS)
        .zip(1..)
        .map(|(player, rank)| (player.name.clone(), rank))
        .collect()
}

/// Reload the 全区排名 table from storage (start-up and the hourly source
/// refresh). Login reads it into `PlayerState::rank` (`m_Rank`).
pub async fn refresh_level_ranks(world: &crate::world::SharedWorld, storage_url: &str) {
    let url = storage_url.to_string();
    let loaded = tokio::task::spawn_blocking(move || crate::db::active_players(&url)).await;
    match loaded {
        Ok(Ok(players)) => {
            crate::session::world_job::on_world(world, |job_world| {
                job_world.source_level_ranks = level_ranks(&players);
            })
            .await;
        }
        Ok(Err(error)) => tracing::warn!(%error, "level rank refresh failed"),
        Err(error) => tracing::warn!(%error, "level rank refresh task failed"),
    }
}

pub fn guild_rows(registry: &GuildRegistry) -> Vec<TopTenRow> {
    let mut guilds: Vec<_> = registry.guilds.values().collect();
    guilds.sort_by(|left, right| {
        right
            .level
            .cmp(&left.level)
            .then_with(|| right.members.len().cmp(&left.members.len()))
            .then_with(|| left.name.cmp(&right.name))
    });
    guilds
        .into_iter()
        .take(10)
        .map(|guild| TopTenRow {
            item0: guild.name.clone(),
            item1: guild.level.to_string(),
            item2: guild.members.len().to_string(),
            item3: guild.master.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guild::GuildRegistry;
    use xlqy3_shared::models::Profession;

    #[test]
    fn player_rankings_include_offline_inputs_and_source_cells() {
        let mut low = PlayerState {
            name: "乙".into(),
            profile: xlqy3_shared::models::PlayerProfile {
                profession: Profession::Taoist,
                gender: Gender::Female,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 20,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 10,
                store_gold: 90,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let high = PlayerState {
            name: "甲".into(),
            profile: xlqy3_shared::models::PlayerProfile {
                profession: Profession::Scholar,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 30,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 80,
                store_gold: 40,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        low.standing.honor = 500;

        assert_eq!(
            player_rows(&[low.clone(), high.clone()], 0)[0],
            TopTenRow {
                item0: "甲".into(),
                item1: "男".into(),
                item2: "儒家".into(),
                item3: "30".into(),
            }
        );
        assert_eq!(player_rows(&[low, high], 2)[0].item0, "甲");
    }

    #[test]
    fn level_ranks_follow_the_level_order_and_stop_at_one_thousand() {
        // Arrange
        let players: Vec<PlayerState> = (0..1_001)
            .map(|index| PlayerState {
                name: format!("p{index:04}"),
                progress: xlqy3_shared::models::PlayerProgress {
                    level: if index == 7 { 99 } else { 10 },
                    ..Default::default()
                },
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
            progress: xlqy3_shared::models::PlayerProgress {
                level: 60,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let ascended = PlayerState {
            name: "一飞".into(),
            progress: xlqy3_shared::models::PlayerProgress {
                level: 5,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::First,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let rows = player_rows(&[white, ascended], 0);

        // Assert
        let order: Vec<_> = rows
            .iter()
            .map(|row| (row.item0.as_str(), row.item3.as_str()))
            .collect();
        assert_eq!(order, [("一飞", "5"), ("白名", "60")]);
    }

    #[test]
    fn guild_rankings_use_level_member_count_and_master() {
        let mut registry = GuildRegistry::new();
        let mut founder = PlayerState {
            name: "帮主".into(),
            standing: xlqy3_shared::models::PlayerStanding {
                fame: 30,
                ..Default::default()
            },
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
