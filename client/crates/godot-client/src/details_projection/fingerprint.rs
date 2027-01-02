//! Whether a card would look different.

use std::hash::Hash;
use std::hash::Hasher;

use crate::ui;

/// Everything an item hint depends on besides the item itself: the viewer
/// decides which requirements are red and what a potion restores.
pub(crate) fn hash_viewer<H: Hasher>(h: &mut H, world: &ui::WorldSnapshot) {
    let ch = &world.char;
    (ch.level, ch.numen, ch.str_, ch.cel, ch.body, ch.soul).hash(h);
    (ch.life[1], ch.thew[1], ch.mana[1]).hash(h);
    ch.prof.hash(h);
}

pub(crate) fn hash_items<H: Hasher>(h: &mut H, items: &[ui::ItemInstance]) {
    items.len().hash(h);
    for it in items {
        (
            it.i,
            it.discard_guard,
            &it.definition_id,
            &it.name,
            it.qty,
            it.enchant,
            it.wear,
            it.wear_max,
        )
            .hash(h);
        (it.bound, it.quality, it.item_class, it.sale_price).hash(h);
        (
            it.wu_xing,
            it.appearance_flags,
            it.gem_count,
            it.expires_at_day,
        )
            .hash(h);
        (
            &it.pet_name,
            it.pet_level,
            it.pet_exp,
            it.pet_life,
            it.pet_faith,
        )
            .hash(h);
        (
            it.pet_spring_expires_day,
            it.pet_spring_heal,
            it.pet_aptitude,
            it.mount_tier,
        )
            .hash(h);
        (
            &it.v3_innate_affixes,
            &it.v3_enchant_label,
            it.v3_enchant_remaining_secs,
        )
            .hash(h);
        for stack in &it.inlay_stacks {
            stack.text().hash(h);
        }
        for line in &it.refine_lines {
            line.text().hash(h);
        }
    }
}
