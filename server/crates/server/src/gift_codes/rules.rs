//! What the players of 2.0 get (`data/operations/old_player_gifts.json`).
//! Never served to clients.

use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

use super::past::Past;
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

const FORMAT: &str = "xlqy-old-player-gifts";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GiftRules {
    pub(crate) format: String,
    pub(crate) version: u32,
    /// Codes of one batch are made once, and an account uses one of them.
    pub batch: String,
    /// Who played less, and has nothing else to show, gets no code.
    pub min_online_hours: u32,
    /// 2.0 gave this to every new character: it was not earned.
    pub free_money_per_character: u64,
    /// The 3.0 title every gift comes with.
    pub title_id: String,
    pub everyone: Base,
    pub personal: Personal,
}

/// What every gift holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Base {
    pub gold: u64,
    pub items: Vec<BaseItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BaseItem {
    pub name: String,
    pub count: u32,
}

/// What each part of somebody's past adds.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Personal {
    pub online_hours: Line,
    pub tower_floor: Line,
    pub enhance_stars: Line,
    pub pet_aptitude: Line,
    /// Money that was earned, in 万.
    pub saved_wan: Line,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Line {
    /// More than this counts as this.
    pub max: u32,
    #[serde(default)]
    pub gold_each: u64,
    #[serde(default)]
    pub items: Vec<LineItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LineItem {
    pub name: String,
    /// One for so many.
    pub every: u32,
}

impl GiftRules {
    /// Read and check the rules; the rules of 3.0 are loaded already.
    pub(crate) fn load(data: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let rules = crate::world_tables_fbs::goals_gifts::decode_old_player_gifts(&bytes)
            .with_context(|| format!("decode {}", path.display()))?;
        Self::validate(rules, items).with_context(|| format!("check {}", path.display()))
    }

    fn validate(rules: Self, items: &ItemCatalogue) -> Result<Self> {
        ensure!(
            rules.format == FORMAT && rules.version == VERSION,
            "unknown format"
        );
        ensure!(!rules.batch.trim().is_empty(), "the batch has no name");
        let titles = &crate::v3_config::current().titles.titles;
        ensure!(
            titles.iter().any(|title| title.id == rules.title_id),
            "unknown title '{}'",
            rules.title_id
        );
        let lines = rules.lines(&Past::default()).map(|(_, line)| line);
        ensure!(
            lines.iter().all(|line| line.max > 0
                && (line.gold_each > 0 || !line.items.is_empty())
                && line.items.iter().all(|item| item.every > 0)),
            "a line gives nothing"
        );
        // The richest gift there can be holds every item of the rules.
        let most = Past {
            online_hours: u32::MAX,
            tower_floor: u32::MAX,
            enhance_stars: u32::MAX,
            pet_aptitude: u32::MAX,
            saved_wan: u32::MAX,
        };
        for reward in rules.gift(&most) {
            reward.validate(items)?;
        }
        ensure!(
            !rules.gift(&Past::default()).is_empty(),
            "a gift can be empty"
        );
        Ok(rules)
    }

    fn lines(&self, past: &Past) -> [(u32, &Line); 5] {
        let lines = &self.personal;
        [
            (past.online_hours, &lines.online_hours),
            (past.tower_floor, &lines.tower_floor),
            (past.enhance_stars, &lines.enhance_stars),
            (past.pet_aptitude, &lines.pet_aptitude),
            (past.saved_wan, &lines.saved_wan),
        ]
    }

    /// Whether somebody with this past gets a code.
    pub(crate) fn deserves(&self, past: &Past) -> bool {
        past.online_hours >= self.min_online_hours
            || past.tower_floor > 0
            || past.enhance_stars > 0
            || past.pet_aptitude > 0
    }

    /// The gift for this past.
    pub(crate) fn gift(&self, past: &Past) -> Vec<RewardEntry> {
        let mut gold = self.everyone.gold;
        let mut items: Vec<(&str, u32)> = Vec::new();
        let mut add = |name, count| match items.iter_mut().find(|(known, _)| *known == name) {
            Some((_, total)) => *total += count,
            None => items.push((name, count)),
        };
        for item in &self.everyone.items {
            add(&item.name, item.count);
        }
        for (amount, line) in self.lines(past) {
            let amount = amount.min(line.max);
            gold = gold.saturating_add(line.gold_each.saturating_mul(u64::from(amount)));
            for item in &line.items {
                add(&item.name, amount.checked_div(item.every).unwrap_or(0));
            }
        }
        let gold = (gold > 0).then_some(RewardEntry::Gold { amount: gold });
        let items = items.into_iter().filter(|(_, count)| *count > 0);
        let items = items.map(|(name, count)| RewardEntry::Item {
            name: name.to_owned(),
            count,
        });
        gold.into_iter().chain(items).collect()
    }
}

#[cfg(test)]
impl GiftRules {
    pub(super) fn parse(bytes: &[u8], items: &ItemCatalogue) -> Result<Self> {
        let rules: Self = serde_json::from_slice(bytes)?;
        Self::validate(rules, items)
    }
}
