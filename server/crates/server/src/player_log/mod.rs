//! 日志 hooks: append typed entries to the player's durable event log.
//!
//! Entries are appended inside the same transaction as the event (kill
//! reward, pickup, shop, trade, 强化), so a rolled-back transaction rolls its
//! entries back too and a committed one persists them with the player save.
//! State that many paths change (level, pet level, death, quests, gold, 挂机,
//! other item receipts) is diffed once per loop iteration by [`watch`]. The
//! online session pushes committed entries and answers page requests through
//! `session::loop_hooks`.

mod requests;
mod store;
mod watch;

pub(crate) use requests::LogRequestLimiter;
pub(crate) use store::{sibling_event_log_path, CharacterLog, EventLogStore};
pub(crate) use watch::PlayerLogWatch;

use std::time::{SystemTime, UNIX_EPOCH};

use xlqy3_shared::models::{PlayerState, SourceItemReceipt};
use xlqy3_shared::player_log::PlayerLogEntry;

#[cfg(test)]
mod tests;

pub(crate) fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Append one entry stamped with the wall clock.
pub(crate) fn record(player: &mut PlayerState, entry: PlayerLogEntry) {
    player.event_log.push(entry, now_unix_ms());
}

// Hook helpers build the entry in their own frame: the callers are some of
// the largest async state machines of the server, and a by-value entry
// temporary there would grow every poll frame (debug test stacks are 2 MB).

#[inline(never)]
pub(crate) fn kill(player: &mut PlayerState, monster: &str, map: &str, exp: i64) {
    record(player, PlayerLogEntry::kill(monster, map, exp));
}

/// A floor item picked up; its item receipt is covered by this entry.
#[inline(never)]
pub(crate) fn pickup(player: &mut PlayerState, item: &str, quantity: u16) {
    record(
        player,
        PlayerLogEntry::pickup(item, "", u64::from(quantity)),
    );
    absorb_receipts(player);
}

/// The player died to `killer` ([`KILLER_MONSTER`] or [`KILLER_PLAYER`]);
/// the per-iteration watch then skips its generic 死亡 entry.
///
/// [`KILLER_MONSTER`]: xlqy3_shared::player_log::KILLER_MONSTER
/// [`KILLER_PLAYER`]: xlqy3_shared::player_log::KILLER_PLAYER
#[inline(never)]
pub(crate) fn killed_by(player: &mut PlayerState, killer: &str, killer_kind: i32) {
    let entry = PlayerLogEntry::died_by(&player.map, killer, killer_kind);
    record(player, entry);
}

/// Items a quest/NPC script took from the bag or quick bar (`TakeItem`).
#[inline(never)]
pub(crate) fn handed_over(player: &mut PlayerState, item: &str, quantity: u16) {
    if quantity == 0 {
        return;
    }
    record(
        player,
        PlayerLogEntry::item_handed_over(item, "", u64::from(quantity)),
    );
}

/// A 强化 attempt with its star change.
#[inline(never)]
pub(crate) fn upgrade(
    player: &mut PlayerState,
    item: &str,
    succeeded: bool,
    stars: (u8, u8),
    gold: u64,
) {
    record(
        player,
        PlayerLogEntry::upgrade(item, succeeded, stars.0, stars.1, gold),
    );
}

/// 欧冶子: the item became the next tier `(old, new, new template)`.
#[inline(never)]
pub(crate) fn tier_up(
    player: &mut PlayerState,
    names: (&str, &str, &str),
    tiers: (u8, u8),
    gold: u64,
) {
    record(
        player,
        PlayerLogEntry::tier_up(names.0, names.1, names.2, tiers, gold),
    );
}

/// An explicit hook logged the receipts the event just created (a pickup or
/// a shop purchase): keep the generic receipt scan from logging them again.
pub(crate) fn absorb_receipts(player: &mut PlayerState) {
    let newest = player
        .inventory
        .source_item_receipts
        .iter()
        .map(|receipt| receipt.id)
        .max()
        .unwrap_or(0);
    player.event_log.advance_receipt_watermark(newest);
}

/// Log committed item receipts not logged yet as 获得 (quest and NPC
/// rewards, crafting, grants). Ids are process-unique and increasing.
pub(crate) fn log_receipts(player: &mut PlayerState, receipts: &[SourceItemReceipt]) {
    let watermark = player.event_log.receipt_watermark();
    let mut fresh: Vec<_> = receipts
        .iter()
        .filter(|receipt| receipt.id > watermark)
        .collect();
    fresh.sort_by_key(|receipt| receipt.id);
    let now = now_unix_ms();
    for receipt in &fresh {
        player.event_log.push(
            PlayerLogEntry::item_gained(&receipt.name, receipt.quantity),
            now,
        );
    }
    if let Some(last) = fresh.last() {
        player.event_log.advance_receipt_watermark(last.id);
    }
}

/// The receipts still queued on the owner copy.
pub(crate) fn log_pending_receipts(player: &mut PlayerState) {
    let receipts = std::mem::take(&mut player.inventory.source_item_receipts);
    log_receipts(player, &receipts);
    player.inventory.source_item_receipts = receipts;
}
