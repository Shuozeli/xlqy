//! The new-character 新手大礼包 (user decision 2026-11-18, an intentional
//! divergence; see docs/new-character-starter-pack.md).
//!
//! The original gives every newcomer a 新手大礼包 from `新人\新人出生.txt`
//! alongside a worn-ready equipment bundle; opening it ran
//! `物品\新手大礼包.txt` (`AddExp(37015056)` plus a 新手卡大礼包). The pack is
//! the original's own starter gift and nothing else grants it, so it is kept
//! as the container and only its contents change:
//!
//! * creation keeps the source script's skills, 尺素仙笺 and the pack, and
//!   drops the script's equipment, 仙器 mount and pet from the bag (they are
//!   replaced by the pack contents); it then grants every profession and 生活
//!   skill ([`skills`]) and fills the default quick bar;
//! * opening the pack runs [`open::open`] instead of the source script and
//!   grants what `starter_pack` in `data/v3/economy.json` says: a plain
//!   level 50 set and the base level 60 mount of the class (two switches), a
//!   pet, the first 飞升丹, 经验丹 and the permanent scrolls, all bound;
//! * existing characters get the same mount once through
//!   [`backfill`] (`xlqy3-server --backfill-starter-mount`), and every owned
//!   雪刃虎 is raised to 11 stars once on save load
//!   ([`crate::pets::services::raise_snowblade_tigers`]).

pub(crate) mod backfill;
pub(crate) mod contents;
pub(crate) mod mount;
pub(crate) mod open;
pub(crate) mod repair_skills;
pub(crate) mod skills;

use anyhow::{ensure, Result};
use xlqy3_shared::models::PlayerState;

use crate::inventory::ItemScriptUse;

/// The original starter gift item that carries the pack.
pub(crate) const PACK_ITEM: &str = "新手大礼包";
/// Bag items the source newcomer script grants that stay at creation.
const KEPT_SOURCE_ITEMS: [&str; 2] = ["尺素仙笺", PACK_ITEM];
/// Source kinds up to and including 宠物 (`ITEM_PET`).
const LAST_EQUIPMENT_KIND: u8 = 8;

/// Whether this item use opens the starter pack instead of its source script.
pub(crate) fn opens(intent: &ItemScriptUse) -> bool {
    intent.selected_item.name == PACK_ITEM
}

/// Drop the source newcomer equipment, mount and pet from a freshly
/// onboarded character's bag, leaving 尺素仙笺 and the pack.
pub(crate) fn replace_source_newcomer_equipment(player: &mut PlayerState) -> Result<usize> {
    let mut removed = 0;
    for slot in &mut player.inventory.bag {
        if slot
            .as_ref()
            .is_some_and(|item| item.kind <= LAST_EQUIPMENT_KIND)
        {
            *slot = None;
            removed += 1;
        }
    }
    player.inventory.normalize_source_item_order();
    let mut kept = player
        .inventory
        .bag
        .iter()
        .flatten()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    kept.sort_unstable();
    let mut expected = KEPT_SOURCE_ITEMS.to_vec();
    expected.sort_unstable();
    ensure!(
        kept == expected,
        "new character bag must hold exactly 尺素仙笺 and 新手大礼包, found {kept:?}"
    );
    Ok(removed)
}

#[cfg(test)]
mod tests;
