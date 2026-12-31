//! The hint of a piece in 3.0's own bag.
use super::{item_tooltip_for_instance, ItemInstance, ItemTooltip, WorldSnapshot};
use crate::v3_ui::UiEquipEntry;

/// `BEST_QUALITY` and `TASK_REWARD_FLAGS` of the server's
/// `v3_service/gear.rs`, which makes the ordinary item when the piece is put
/// on or goes to the stall.
const QUALITY: i64 = 4;
const FLAGS_ABOVE_MORTAL: u32 = 9_999_999;

/// What `piece` is once it is worn. The server names only the piece, its tier,
/// stars and random attributes; what every such piece has (attack, defence,
/// what it asks of its wearer) stands in the item catalogue. `None` when the
/// catalogue does not know the piece.
pub fn v3_piece_tooltip(w: &WorldSnapshot, piece: &UiEquipEntry) -> Option<ItemTooltip> {
    let def = w.item_defs.iter().find(|def| def.name == piece.name)?;
    let tier = i64::from(piece.tier);
    let base_wear = def.stats.durability_max;
    let wear = base_wear + (tier * 5 + QUALITY) * base_wear / 10;
    let sum: i32 = piece.affixes.iter().map(|affix| affix.value).sum();
    let enchant = piece.enchant_label.as_deref().unwrap_or_default();
    let mut tooltip = item_tooltip_for_instance(
        w,
        &ItemInstance {
            definition_id: def.definition_id.clone(),
            name: def.name.clone(),
            qty: 1,
            enchant: i64::from(piece.enhance_stars),
            wear,
            wear_max: wear,
            quality: QUALITY,
            item_class: tier,
            wu_xing: 1 + sum.rem_euclid(5) as u8,
            appearance_flags: if tier > 0 { FLAGS_ABOVE_MORTAL } else { 0 },
            equippable: true,
            equip_slot: def.equip_slot,
            v3_innate_affixes: piece.affixes.iter().map(|affix| affix.innate_line()).collect(),
            v3_enchant_label: enchant.trim_start_matches("24h ").to_owned(),
            v3_enchant_remaining_secs: piece.enchant_remaining_secs,
            ..Default::default()
        },
    )?;
    // A piece in this bag goes to the stall or is recycled; no NPC buys it.
    tooltip.sell_cost = 0;
    Some(tooltip)
}

#[cfg(test)]
#[path = "v3_piece_tooltip_tests.rs"]
mod tests;
