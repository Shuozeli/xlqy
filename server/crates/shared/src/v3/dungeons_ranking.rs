//! XLQY 3.0 Dungeons (通天塔 / 灵兽谷 / 御风台), weekly Sunday 24:00 通天塔
//! Ranking mail settlement, and richer-钱 material-sink dailies/weeklies.

use serde::{Deserialize, Serialize};

use super::config::{DungeonsDailiesConfig, WeeklyRankingTier};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerRankingEntry {
    pub player_name: String,
    pub profession: String,
    pub highest_floor: u32,
    pub clear_time_ms: u64,
}

/// Sort 通天塔 ranking: highest floor DESC, fastest clear_time_ms ASC, name ASC.
pub fn sort_tower_ranking(entries: &mut [TowerRankingEntry]) {
    entries.sort_by(|a, b| {
        b.highest_floor
            .cmp(&a.highest_floor)
            .then_with(|| a.clear_time_ms.cmp(&b.clear_time_ms))
            .then_with(|| a.player_name.cmp(&b.player_name))
    });
}

/// The prize tier of a rank (from 1) in a finished week.
pub fn ranking_tier(rank: u32, cfg: &DungeonsDailiesConfig) -> Option<&WeeklyRankingTier> {
    cfg.sky_tower
        .weekly_ranking
        .tiers
        .iter()
        .find(|tier| (tier.min_rank..=tier.max_rank).contains(&rank))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TowerFloorReward {
    pub money: u64,
    pub upgrade_gems: u32,
    pub enhance_gems: u32,
    pub beast_tokens: u32,
}

pub fn tower_floor_reward(
    floor: u32,
    first_clear: bool,
    cfg: &DungeonsDailiesConfig,
) -> TowerFloorReward {
    let st = &cfg.sky_tower;
    let money = st
        .floor_clear_money_base
        .saturating_add((floor as u64).saturating_mul(st.floor_clear_money_per_floor));
    let mut out = TowerFloorReward {
        money,
        ..Default::default()
    };
    if first_clear {
        if let Some(m) = st.milestone_floors.iter().find(|m| m.floor == floor) {
            out.upgrade_gems = m.upgrade_gems;
            out.enhance_gems = m.enhance_gems;
            out.beast_tokens = m.beast_tokens;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use crate::v3::currency::DEFAULT_MAX_MONEY;
    use std::path::PathBuf;

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn the_ranking_is_by_floor_then_time_then_name() {
        // Arrange
        let entry = |name: &str, highest_floor, clear_time_ms| TowerRankingEntry {
            player_name: name.into(),
            profession: "道家".into(),
            highest_floor,
            clear_time_ms,
        };
        let mut entries = vec![
            entry("丙", 26, 60_000),
            entry("乙", 30, 95_000),
            entry("b", 30, 82_000),
            entry("a", 30, 82_000),
        ];

        // Act
        sort_tower_ranking(&mut entries);

        // Assert
        let names: Vec<_> = entries.iter().map(|e| e.player_name.as_str()).collect();
        assert_eq!(names, ["a", "b", "乙", "丙"]);
    }

    #[test]
    fn the_first_fifty_ranks_have_a_prize_and_the_first_ten_a_known_title() {
        // Arrange
        let cfg = load_cfg();

        // Act
        let tier = |rank| ranking_tier(rank, &cfg.dungeons_dailies);

        // Assert
        for rank in 1..=50 {
            let tier = tier(rank).unwrap_or_else(|| panic!("rank {rank} has no prize"));
            assert!(tier.money > 0 && tier.beast_tokens > 0);
            let title = tier.title_id.as_deref();
            assert_eq!(title.is_some(), rank <= 10, "rank {rank}");
            assert!(title.is_none_or(|id| cfg.titles.find(id).is_some()));
        }
        assert!(tier(51).is_none());
        assert!(tier(1).unwrap().money > tier(2).unwrap().money);
    }
}
