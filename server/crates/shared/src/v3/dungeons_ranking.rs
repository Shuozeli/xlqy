//! XLQY 3.0 Dungeons (通天塔 / 灵兽谷 / 御风台), weekly Sunday 24:00 通天塔
//! Ranking mail settlement, and richer-钱 material-sink dailies/weeklies.

use serde::{Deserialize, Serialize};

use super::bag::V3InfiniteBag;
use super::config::{DungeonsDailiesConfig, QuestV3Def};
use super::currency::{credit_money, format_money_zh};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerRankingEntry {
    pub player_name: String,
    pub profession: String,
    pub highest_floor: u32,
    pub clear_time_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerSettlementMail {
    pub recipient: String,
    pub rank: u32,
    pub beast_tokens: u32,
    pub divine_shards: u32,
    pub enhance_gems: u32,
    pub money: u64,
    pub title: Option<String>,
    pub subject: String,
    pub body: String,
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

/// Build weekly Sunday 24:00 settlement mails for all ranked 通天塔 players
/// using config-driven tiers from `data/v3/dungeons_dailies.json`.
pub fn settle_weekly_tower_ranking(
    mut entries: Vec<TowerRankingEntry>,
    cfg: &DungeonsDailiesConfig,
) -> Vec<TowerSettlementMail> {
    sort_tower_ranking(&mut entries);
    let tiers = &cfg.sky_tower.weekly_ranking.tiers;
    let mut mails = Vec::new();
    for (idx, entry) in entries.into_iter().enumerate() {
        let rank = (idx as u32) + 1;
        let Some(tier) = tiers
            .iter()
            .find(|t| rank >= t.min_rank && rank <= t.max_rank)
        else {
            continue;
        };
        let title_note = tier
            .title
            .as_ref()
            .map(|t| format!("、周榜称号「{t}」"))
            .unwrap_or_default();
        let shard_note = if tier.divine_shards > 0 {
            crate::tr!("、神器碎片 ×{}", tier.divine_shards)
        } else {
            String::new()
        };
        let body = crate::tr!(
            "恭喜你在本周通天塔排行榜中名列第 {} 名（最高 {} 层）！奖励：天兽令 ×{}{}、强化宝石 ×{}、{} 钱{}。",
            rank,
            entry.highest_floor,
            tier.beast_tokens,
            shard_note,
            tier.enhance_gems,
            format_money_zh(tier.money),
            title_note
        );
        mails.push(TowerSettlementMail {
            recipient: entry.player_name,
            rank,
            beast_tokens: tier.beast_tokens,
            divine_shards: tier.divine_shards,
            enhance_gems: tier.enhance_gems,
            money: tier.money,
            title: tier.title.clone(),
            subject: format!("通天塔周榜第{rank}名结算奖励"),
            body,
        });
    }
    mails
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TowerFloorReward {
    pub money: u64,
    pub upgrade_gems: u32,
    pub enhance_gems: u32,
    pub divine_shards: u32,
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
            out.divine_shards = m.divine_shards;
            out.beast_tokens = m.beast_tokens;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestClaimReceipt {
    pub quest_id: String,
    pub money_gained: u64,
    pub upgrade_gems: u32,
    pub beast_tokens: u32,
    pub enhance_gems: u32,
}

/// Complete a 3.0 daily or weekly quest (consuming 华东 materials if required
/// and granting richer 「钱」 + upgrade gems + `天兽令` + `强化宝石`).
pub fn claim_v3_quest(
    quest: &QuestV3Def,
    bag: &mut V3InfiniteBag,
    player_money: &mut u64,
    max_money: u64,
) -> Result<QuestClaimReceipt, String> {
    if let Some(ref item_name) = quest.submit_item {
        if quest.submit_count > 0 && !bag.consume_item(item_name, quest.submit_count as u64) {
            return Err(format!(
                "材料不足：完成「{}」需要「{}」×{}",
                quest.label, item_name, quest.submit_count
            ));
        }
    }
    let money_gained = credit_money(player_money, quest.reward_money, max_money);
    if quest.reward_upgrade_gems > 0 {
        bag.add_item("升级宝石", 0, quest.reward_upgrade_gems as u64, false, 0, 0, vec![]);
    }
    if quest.reward_beast_tokens > 0 {
        bag.add_item("天兽令", 0, quest.reward_beast_tokens as u64, false, 0, 0, vec![]);
    }
    if quest.reward_enhance_gems > 0 {
        bag.add_item("强化宝石", 0, quest.reward_enhance_gems as u64, false, 0, 0, vec![]);
    }
    Ok(QuestClaimReceipt {
        quest_id: quest.id.clone(),
        money_gained,
        upgrade_gems: quest.reward_upgrade_gems,
        beast_tokens: quest.reward_beast_tokens,
        enhance_gems: quest.reward_enhance_gems,
    })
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
    fn weekly_tower_ranking_sorts_by_floor_then_time_and_builds_mails() {
        let cfg = load_cfg();
        let entries = vec![
            TowerRankingEntry { player_name: "乙".into(), profession: "道".into(), highest_floor: 30, clear_time_ms: 95_000 },
            TowerRankingEntry { player_name: "甲".into(), profession: "释".into(), highest_floor: 30, clear_time_ms: 82_000 },
            TowerRankingEntry { player_name: "丙".into(), profession: "儒".into(), highest_floor: 26, clear_time_ms: 60_000 },
        ];
        let mails = settle_weekly_tower_ranking(entries, &cfg.dungeons_dailies);
        assert_eq!(mails.len(), 3);
        assert_eq!(mails[0].recipient, "甲");
        assert_eq!(mails[0].rank, 1);
        assert_eq!(mails[0].beast_tokens, 5);
        assert_eq!(mails[0].divine_shards, 0);
        assert_eq!(mails[0].enhance_gems, 12);
        assert_eq!(mails[0].money, 1_800_000);
        assert!(!mails[0].body.contains("神器碎片"));
        assert_eq!(mails[0].title.as_deref(), Some("通天至尊"));
        assert_eq!(mails[1].recipient, "乙");
        assert_eq!(mails[1].rank, 2);
        assert_eq!(mails[2].recipient, "丙");
        assert_eq!(mails[2].rank, 3);
    }

    #[test]
    fn daily_material_sink_consumes_east_materials_and_grants_richer_money() {
        let cfg = load_cfg();
        let mut bag = V3InfiniteBag::default();
        let mut money = 100_000_u64;
        let q = &cfg.dungeons_dailies.dailies[0];
        assert!(claim_v3_quest(q, &mut bag, &mut money, DEFAULT_MAX_MONEY).is_err());

        bag.add_item("一级矿藏", 0, 25, false, 0, 0, vec![]);
        let r = claim_v3_quest(q, &mut bag, &mut money, DEFAULT_MAX_MONEY).expect("daily ok");
        assert_eq!(r.money_gained, 150_000);
        assert_eq!(money, 250_000);
        assert_eq!(bag.count_item("一级矿藏"), 5);
        assert_eq!(bag.count_item("天兽令"), 1);
        assert_eq!(bag.count_item("升级宝石"), 8);
    }
}
