//! Single entry point for server-defined (non-source-script) rewards.
//!
//! Every new reward system (通天塔 first clears, weekly chests, rankings,
//! 扫荡) applies its bundle through [`grant_reward`], which also queues the
//! reward ledger rows and applies the weekly 元宝 cap. The caller owns the
//! session's authoritative `PlayerState` and commits it afterwards.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::welfare::RewardGrant;

use crate::items::ItemCatalogue;

/// One reward line. Declared in a versioned dungeon declaration and
/// validated against the item catalogue before the server starts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RewardEntry {
    /// 元神.
    Numen { amount: i32 },
    /// 仙币 (carried gold).
    Gold { amount: u64 },
    /// 仙侣元宝.
    Yuanbao { amount: u64 },
    /// A catalogue item, split into source stacks.
    Item { name: String, count: u32 },
    /// Random single-attribute inlay gem(s) rolled by tier weights.
    RandomInlayGem { count: u32 },
    /// Permanent character title.
    Title { title: String },
}

impl RewardEntry {
    pub fn validate(&self, items: &ItemCatalogue) -> Result<()> {
        match self {
            Self::Numen { amount } if *amount <= 0 => bail!("numen reward must be positive"),
            Self::Gold { amount } | Self::Yuanbao { amount } if *amount == 0 => {
                bail!("currency reward must be positive")
            }
            Self::Item { name, count } => {
                if *count == 0 {
                    bail!("item reward '{name}' has zero count");
                }
                if items.len() > 0 && items.definition(name).is_none() {
                    bail!("item reward '{name}' is not in the item catalogue");
                }
                Ok(())
            }
            Self::RandomInlayGem { count } => {
                if *count == 0 {
                    bail!("random_inlay_gem reward has zero count");
                }
                if items.len() > 0 {
                    for gem in crate::equipment_progression::inlay::all_gem_names() {
                        if items.definition(gem).is_none() {
                            bail!("inlay gem '{gem}' is not in the item catalogue");
                        }
                    }
                }
                Ok(())
            }
            Self::Title { title } if title.trim().is_empty() => bail!("empty title reward"),
            _ => Ok(()),
        }
    }
}

/// Where a reward came from. `kind` and `detail` form the reward ledger
/// source (`<kind>:<detail>`); `day` is the server local calendar day the
/// grant belongs to (it selects the weekly 元宝 cap window).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardSource {
    /// Stable machine key, e.g. `tower.first_clear`.
    pub kind: &'static str,
    /// Human/debug detail, e.g. `week=2915 floor=12`.
    pub detail: String,
    /// `crate::inventory::source_local_day_at` of the grant.
    pub day: i32,
}

impl RewardSource {
    /// The ledger source code of this grant.
    pub fn ledger_source(&self) -> String {
        if self.detail.is_empty() {
            self.kind.to_owned()
        } else {
            format!("{}:{}", self.kind, self.detail)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrantOutcome {
    pub inventory_changed: bool,
    pub currency_changed: bool,
    pub new_titles: Vec<String>,
    /// What was actually granted (元宝 after the weekly cap), as queued for
    /// the reward ledger.
    pub granted: RewardGrant,
    /// 元宝 withheld by the weekly cap.
    pub yuanbao_capped: u64,
}

impl GrantOutcome {
    /// Short Chinese text of what was actually granted, for system chat.
    pub fn describe(&self) -> String {
        let mut text = crate::rewards::describe_grant(&self.granted);
        for title in &self.new_titles {
            text.push_str(&xlqy3_shared::tr!(fmt "、称号「{title}」"));
        }
        if self.yuanbao_capped > 0 {
            text.push_str(&xlqy3_shared::tr!(
                "（本周元宝已达上限，{}元宝未发放）",
                self.yuanbao_capped
            ));
        }
        text
    }
}

/// Apply `rewards` to `player` atomically: on any error the player is left
/// unchanged. A full bag behaves like every other source grant (the item goes
/// to the cursor/pending pickup queue), so nothing is lost.
///
/// Every grant is queued on the character for the reward ledger
/// (`PlayerState::welfare.pending_grants`, written after the owning session
/// commits). 元宝 shares the rewards core's weekly cap
/// ([`crate::rewards::WEEK_ITEM_GOLD_CAP`]): the excess is withheld and the
/// ledger row records only what was granted. A new title adds its own row
/// `<kind>.title:<title>`.
pub fn grant_reward(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    source: &RewardSource,
    rewards: &[RewardEntry],
) -> Result<GrantOutcome> {
    let mut next = player.clone();
    crate::rewards::roll(&mut next.welfare, source.day);
    let mut outcome = GrantOutcome {
        granted: RewardGrant {
            source: source.ledger_source(),
            day: source.day,
            ..RewardGrant::default()
        },
        ..GrantOutcome::default()
    };
    let mut ledgered = false;
    for reward in rewards {
        match reward {
            RewardEntry::Numen { amount } => {
                next.progress.numen = next.progress.numen.saturating_add(*amount);
                outcome.granted.numen += i64::from(*amount);
                outcome.currency_changed = true;
                ledgered = true;
            }
            RewardEntry::Gold { amount } => {
                let credited = crate::gold::credit_gold(&mut next.wallet.gold, *amount);
                outcome.granted.gold += i64::try_from(credited).unwrap_or(i64::MAX);
                outcome.currency_changed = true;
                ledgered = true;
            }
            RewardEntry::Yuanbao { amount } => {
                let asked = u32::try_from(*amount).unwrap_or(u32::MAX);
                let granted = crate::rewards::grant_item_gold(&mut next, asked);
                outcome.granted.item_gold += i64::from(granted);
                outcome.yuanbao_capped += amount - u64::from(granted);
                outcome.currency_changed |= granted > 0;
                ledgered = true;
            }
            RewardEntry::Item { name, count } => {
                let definition = items
                    .definition(name)
                    .with_context(|| format!("unknown reward item '{name}'"))?;
                let limit = u32::from(definition.behavior.stack.limit.max(1));
                let mut remaining = *count;
                while remaining > 0 {
                    let quantity = remaining.min(limit);
                    let slot = items.new_source_slot(name, quantity as u16)?;
                    crate::inventory::receive_source_item(&mut next.inventory, items, slot)
                        .map_err(|error| anyhow::anyhow!("reward item rejected: {error:?}"))?;
                    remaining -= quantity;
                }
                outcome.granted.items.push((name.clone(), *count));
                outcome.inventory_changed = true;
                ledgered = true;
            }
            RewardEntry::RandomInlayGem { count } => {
                let mut rng = rand::thread_rng();
                let mut rolled: std::collections::BTreeMap<&'static str, u32> =
                    std::collections::BTreeMap::new();
                for _ in 0..*count {
                    let gem =
                        crate::equipment_progression::inlay::roll_default_random_gem(&mut rng);
                    *rolled.entry(gem).or_insert(0) += 1;
                }
                for (gem, gem_count) in rolled {
                    let definition = items
                        .definition(gem)
                        .with_context(|| format!("unknown inlay gem '{gem}'"))?;
                    let limit = u32::from(definition.behavior.stack.limit.max(1));
                    let mut remaining = gem_count;
                    while remaining > 0 {
                        let quantity = remaining.min(limit);
                        let slot = items.new_source_slot(gem, quantity as u16)?;
                        crate::inventory::receive_source_item(&mut next.inventory, items, slot)
                            .map_err(|error| anyhow::anyhow!("reward item rejected: {error:?}"))?;
                        remaining -= quantity;
                    }
                    outcome.granted.items.push((gem.to_string(), gem_count));
                }
                outcome.inventory_changed = true;
                ledgered = true;
            }
            RewardEntry::Title { title } => {
                if !next.tower.titles.iter().any(|existing| existing == title) {
                    next.tower.titles.push(title.clone());
                    outcome.new_titles.push(title.clone());
                }
            }
        }
    }
    if ledgered {
        next.welfare.pending_grants.push(outcome.granted.clone());
    }
    for title in &outcome.new_titles {
        next.welfare.pending_grants.push(RewardGrant {
            source: format!("{}.title:{title}", source.kind),
            day: source.day,
            ..RewardGrant::default()
        });
    }
    tracing::info!(
        character = %player.name,
        source = source.kind,
        detail = %source.detail,
        rewards = ?rewards,
        yuanbao_capped = outcome.yuanbao_capped,
        "granted server reward"
    );
    *player = next;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-19 (a Thursday).
    const DAY: i32 = 20_776;

    #[test]
    fn currency_rewards_apply_and_titles_are_not_duplicated() {
        // Arrange
        let mut player = PlayerState::default();
        player.tower.titles.push("通天塔·十层".into());
        let (numen, gold, yuanbao) = (
            player.progress.numen,
            player.wallet.gold,
            player.wallet.item_gold,
        );
        let rewards = [
            RewardEntry::Numen { amount: 100 },
            RewardEntry::Gold { amount: 2_000 },
            RewardEntry::Yuanbao { amount: 3 },
            RewardEntry::Title {
                title: "通天塔·十层".into(),
            },
        ];
        let source = RewardSource {
            kind: "test",
            detail: String::new(),
            day: DAY,
        };

        // Act
        let outcome =
            grant_reward(&mut player, &ItemCatalogue::default(), &source, &rewards).unwrap();

        // Assert
        assert_eq!(player.progress.numen - numen, 100);
        assert_eq!(player.wallet.gold - gold, 2_000);
        assert_eq!(player.wallet.item_gold - yuanbao, 3);
        assert_eq!(player.tower.titles, ["通天塔·十层"]);
        assert!(outcome.new_titles.is_empty());
    }

    #[test]
    fn a_gold_reward_stops_at_max_gold_and_records_only_the_credit() {
        // Arrange
        let mut player = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: crate::shop::SOURCE_MAX_GOLD - 50,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let rewards = [RewardEntry::Gold { amount: 2_000 }];
        let source = RewardSource {
            kind: "test",
            detail: String::new(),
            day: DAY,
        };

        // Act
        let outcome =
            grant_reward(&mut player, &ItemCatalogue::default(), &source, &rewards).unwrap();

        // Assert
        assert_eq!(player.wallet.gold, crate::shop::SOURCE_MAX_GOLD);
        assert_eq!(outcome.granted.gold, 50);
    }

    #[test]
    fn unknown_item_leaves_the_player_unchanged() {
        // Arrange
        let mut player = PlayerState::default();
        let gold = player.wallet.gold;
        let rewards = [
            RewardEntry::Gold { amount: 5 },
            RewardEntry::Item {
                name: "不存在的道具".into(),
                count: 1,
            },
        ];
        let source = RewardSource {
            kind: "test",
            detail: String::new(),
            day: DAY,
        };

        // Act
        let result = grant_reward(&mut player, &ItemCatalogue::default(), &source, &rewards);

        // Assert
        assert!(result.is_err());
        assert_eq!(player.wallet.gold, gold);
    }

    #[test]
    fn yuanbao_respects_the_weekly_cap_and_the_ledger_records_the_grant() {
        // Arrange
        let mut player = PlayerState::default();
        player.welfare.day = DAY;
        player.welfare.week = crate::rewards::week_of(DAY);
        player.welfare.week_item_gold = crate::rewards::WEEK_ITEM_GOLD_CAP - 10;
        let yuanbao = player.wallet.item_gold;
        let rewards = [
            RewardEntry::Yuanbao { amount: 30 },
            RewardEntry::Numen { amount: 7 },
            RewardEntry::Title {
                title: "通天塔·十层".into(),
            },
        ];
        let source = RewardSource {
            kind: "tower.all_time_first",
            detail: "floor=10".into(),
            day: DAY,
        };

        // Act
        let outcome =
            grant_reward(&mut player, &ItemCatalogue::default(), &source, &rewards).unwrap();

        // Assert
        assert_eq!(player.wallet.item_gold - yuanbao, 10);
        assert_eq!(outcome.yuanbao_capped, 20);
        assert_eq!(
            player.welfare.week_item_gold,
            crate::rewards::WEEK_ITEM_GOLD_CAP
        );
        let rows: Vec<_> = player
            .welfare
            .pending_grants
            .iter()
            .map(|grant| (grant.source.as_str(), grant.item_gold, grant.numen))
            .collect();
        assert_eq!(
            rows,
            [
                ("tower.all_time_first:floor=10", 10, 7),
                ("tower.all_time_first.title:通天塔·十层", 0, 0),
            ]
        );
    }
}
