//! Onboarding of a freshly constructed character, run once by the explicit
//! CreateChar path before the first save. Reconnect, migration and task
//! scripts never call it, so existing characters keep their own state.
use super::apply_source_newcomer_onboarding;
use crate::world::World;
use anyhow::Result;
use xlqy3_shared::models::PlayerState;

pub(crate) fn onboard(world: &World, player: &mut PlayerState) -> Result<()> {
    apply_source_newcomer_onboarding(world, player)?;
    // User decision 2026-11-18: the source equipment bundle is replaced by
    // the contents of the 新手大礼包 (crate::starter_pack). The character
    // stays the source level-1 白名; it learns every profession and 生活
    // skill, at rank 0 where its level is below the skill's rank-one gate.
    crate::starter_pack::replace_source_newcomer_equipment(player)?;
    player.inventory.source_item_receipts.clear();
    crate::starter_pack::skills::grant_all(player, &world.data.skills)?;
    // User decision 2026-11-19: every new character starts with 100万仙币 and
    // 10万元宝 (the source newcomer starts with none).
    player.gold = player.gold.max(crate::starter_pack::contents::START_GOLD);
    player.item_gold = player
        .item_gold
        .max(crate::starter_pack::contents::START_ITEM_GOLD);
    world.data.mounts.synchronize_player(player);
    // Remake divergence (docs/default-quick-bar.md): pre-fill F1–F10 from the
    // versioned declaration once every skill grant has been staged.
    world
        .data
        .skills
        .default_quick_bar
        .fill_new_character(player, &world.data.skills)?;
    Ok(())
}

#[cfg(test)]
pub(in crate::session) mod ascension_tests;
#[cfg(test)]
mod tests;
