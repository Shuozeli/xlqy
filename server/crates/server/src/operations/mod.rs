//! Operations tools (design §3.8, batch 4).
//!
//! * [`calendar`]: the versioned event calendar (enable flags, date ranges,
//!   multipliers) consulted by the minute-script dispatcher
//!   (`world/source_activity_minute/events.rs`).
//! * GM commands (`session::operations`, GM accounts only): reward ledger
//!   query, ledger revocation, grants to every online character and timed
//!   event start/stop.
//! * [`revoke`]: take back what one ledger row granted, as far as the
//!   character still holds it, and record a reversal row.

pub(crate) mod calendar;

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::welfare::RewardGrant;

use crate::reward_grant::RewardEntry;
use crate::rewards::ledger::RewardLedgerEntry;

/// Ledger source prefix of a reversal row: `revoke:<ledger id>`. Its amounts
/// are negative (what was taken back); its items list what was removed.
pub(crate) const REVOKE_PREFIX: &str = "revoke:";
/// Ledger kind of a GM grant to every online character.
pub(crate) const SOURCE_GRANT_ALL: &str = "gm.grant_all";

/// A GM start/stop of one minute-script event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventOverride {
    /// Replaying the event's window since `at_ms`.
    Started { at_ms: u64 },
    /// Suppressed until `until_ms`.
    Stopped { until_ms: u64 },
}

/// Delivered to a character's own session through the remote event channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationsSessionEvent {
    /// Take back one ledger row.
    Revoke {
        entry: RewardLedgerEntry,
        by: String,
    },
    /// A GM grant to every online character.
    Grant {
        detail: String,
        rewards: Vec<RewardEntry>,
        by: String,
    },
}

/// Why a row cannot be revoked.
pub(crate) fn revocable(entry: &RewardLedgerEntry) -> Result<(), &'static str> {
    if entry.source.starts_with(REVOKE_PREFIX) {
        return Err("这是一条撤销记录，不能再撤销");
    }
    if entry.gold < 0 || entry.numen < 0 || entry.item_gold < 0 {
        return Err("这是一条消耗记录，不能撤销");
    }
    let title = title_of(entry);
    if entry.gold == 0
        && entry.numen == 0
        && entry.item_gold == 0
        && entry.items.is_empty()
        && title.is_none()
    {
        return Err("这条记录没有可撤销的内容");
    }
    Ok(())
}

/// The title a `<kind>.title:<title>` / `…weekly_title:… <title>` row granted.
fn title_of(entry: &RewardLedgerEntry) -> Option<&str> {
    if let Some((_, title)) = entry.source.split_once(".title:") {
        return Some(title);
    }
    entry
        .source
        .contains("weekly_title:")
        .then(|| entry.source.rsplit(' ').next())
        .flatten()
}

/// What a revocation took back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Revoked {
    pub(crate) reversal: RewardGrant,
    /// Amounts the character no longer held (not taken back).
    pub(crate) shortfall: Vec<String>,
    pub(crate) title_removed: Option<String>,
}

impl Revoked {
    pub(crate) fn describe(&self) -> String {
        let mut parts = Vec::new();
        for (name, quantity) in &self.reversal.items {
            parts.push(format!("{name}×{quantity}"));
        }
        if self.reversal.gold < 0 {
            parts.push(xlqy3_shared::tr!("仙币×{}", -self.reversal.gold));
        }
        if self.reversal.numen < 0 {
            parts.push(xlqy3_shared::tr!("元神×{}", -self.reversal.numen));
        }
        if self.reversal.item_gold < 0 {
            parts.push(xlqy3_shared::tr!("元宝×{}", -self.reversal.item_gold));
        }
        if let Some(title) = &self.title_removed {
            parts.push(xlqy3_shared::tr!(fmt "称号「{title}」"));
        }
        let mut text = if parts.is_empty() {
            xlqy3_shared::tr!("无").to_owned()
        } else {
            parts.join("、")
        };
        if !self.shortfall.is_empty() {
            text.push_str(&xlqy3_shared::tr!(
                "（已不足、未收回：{}）",
                self.shortfall.join("、")
            ));
        }
        text
    }
}

/// Remove up to `quantity` of `name` from the bag; returns what was removed.
fn take_items(player: &mut PlayerState, name: &str, quantity: u32) -> u32 {
    let mut left = quantity;
    for slot in player.inventory.bag.iter_mut() {
        if left == 0 {
            break;
        }
        let Some(item) = slot.as_mut() else {
            continue;
        };
        if item.name != name {
            continue;
        }
        let take = left.min(u32::from(item.quantity));
        item.quantity -= take as u16;
        left -= take;
        if item.quantity == 0 {
            *slot = None;
        }
    }
    quantity - left
}

/// Take back what `entry` granted from `player` (as far as it is still
/// held) and queue the reversal ledger row `revoke:<id>` on the character.
/// Call [`revocable`] first.
pub(crate) fn revoke(player: &mut PlayerState, entry: &RewardLedgerEntry, day: i32) -> Revoked {
    let mut reversal = RewardGrant {
        source: format!("{REVOKE_PREFIX}{}", entry.id),
        day,
        ..RewardGrant::default()
    };
    let mut shortfall = Vec::new();
    if entry.gold > 0 {
        let take = (entry.gold as u64).min(player.wallet.gold);
        player.wallet.gold -= take;
        reversal.gold = -(take as i64);
        if (take as i64) < entry.gold {
            shortfall.push(xlqy3_shared::tr!("仙币×{}", entry.gold - take as i64));
        }
    }
    if entry.numen > 0 {
        let held = i64::from(player.progress.numen.max(0));
        let take = entry.numen.min(held);
        player.progress.numen -= take as i32;
        reversal.numen = -take;
        if take < entry.numen {
            shortfall.push(xlqy3_shared::tr!("元神×{}", entry.numen - take));
        }
    }
    if entry.item_gold > 0 {
        let take = (entry.item_gold as u64).min(player.wallet.item_gold);
        player.wallet.item_gold -= take;
        reversal.item_gold = -(take as i64);
        // The weekly 元宝 cap counted the grant; give the room back.
        if crate::rewards::week_of(entry.day) == player.welfare.week {
            player.welfare.week_item_gold =
                player.welfare.week_item_gold.saturating_sub(take as u32);
        }
        if (take as i64) < entry.item_gold {
            shortfall.push(xlqy3_shared::tr!("元宝×{}", entry.item_gold - take as i64));
        }
    }
    for (name, quantity) in &entry.items {
        let taken = take_items(player, name, *quantity);
        if taken > 0 {
            reversal.items.push((name.clone(), taken));
        }
        if taken < *quantity {
            shortfall.push(format!("{name}×{}", quantity - taken));
        }
    }
    let title_removed = title_of(entry).and_then(|title| {
        let before = player.tower.titles.len();
        player.tower.titles.retain(|held| held != title);
        (player.tower.titles.len() < before).then(|| title.to_owned())
    });
    player.welfare.pending_grants.push(reversal.clone());
    Revoked {
        reversal,
        shortfall,
        title_removed,
    }
}

/// Parse `元神|铜钱|元宝 <数量>` or `物品 <名字> <数量>` into one reward.
pub(crate) fn parse_grant(args: &[&str]) -> Result<RewardEntry, String> {
    let number = |text: &str| -> Result<u64, String> {
        text.parse::<u64>()
            .ok()
            .filter(|value| *value > 0)
            .ok_or_else(|| xlqy3_shared::tr!(fmt "数量「{text}」无效"))
    };
    match args {
        [xlqy3_shared::tr!("元神"), amount] => Ok(RewardEntry::Numen {
            amount: i32::try_from(number(amount)?)
                .map_err(|_| xlqy3_shared::tr!("元神数量过大").to_owned())?,
        }),
        [xlqy3_shared::tr!("铜钱"), amount] => Ok(RewardEntry::Gold {
            amount: number(amount)?,
        }),
        [xlqy3_shared::tr!("元宝"), amount] => Ok(RewardEntry::Yuanbao {
            amount: number(amount)?,
        }),
        [xlqy3_shared::tr!("物品"), name, count] => Ok(RewardEntry::Item {
            name: (*name).to_owned(),
            count: u32::try_from(number(count)?)
                .map_err(|_| xlqy3_shared::tr!("物品数量过大").to_owned())?,
        }),
        _ => Err(
            "用法：/运营 全服奖励 元神|铜钱|元宝 <数量>，或 /运营 全服奖励 物品 <名字> <数量>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests;
