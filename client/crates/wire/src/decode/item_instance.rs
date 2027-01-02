//! Owned `ItemInstance`s from live `ItemSlot`s and snapshot `SnapItem`s.
use super::{p, s};
use xlqy_core::world::ItemInstance;

/// Equipment, mounts and pets can be worn; the kinds after them (gems first)
/// cannot.
fn is_wearable(kind: p::ItemKind) -> bool {
    kind <= p::ItemKind::ItemPet
}

pub(super) fn item_instance_from_slot(i: usize, it: p::ItemSlot) -> Option<ItemInstance> {
    let name = s(it.name());
    if name.is_empty() {
        return None;
    }
    Some(ItemInstance {
        discard_guard: it.discard_guard(),
        i: i as i64,
        name,
        qty: it.quantity() as i64,
        enchant: it.enchant() as i64,
        wear: it.wear() as i64,
        wear_max: it.wear_max() as i64,
        bound: it.bound(),
        quality: it.quality() as i64,
        item_class: it.item_class() as i64,
        wu_xing: it.wu_xing().0.saturating_sub(1),
        appearance_flags: it.appearance_flags(),
        gem_count: it.gem_count() as i64,
        pet_name: s(it.pet_name()),
        pet_level: it.pet_level() as i64,
        pet_exp: it.pet_exp(),
        pet_life: it.pet_life() as i64,
        pet_faith: it.pet_faith() as i64,
        sale_price: it.sale_price() as i64,
        equippable: is_wearable(it.kind()),
        equip_slot: it.kind().0 as i64,
        // KmEquip::UseItem acts on food, pet food and task/object items;
        // 符纸-kind (13) items are never used from the bag (ITEM-02).
        usable: it.kind().0 >= 11 && it.kind().0 != 13,
        inlay_stacks: crate::equipment_refine::inlay_stacks(it.inlay_stacks()),
        refine_lines: crate::equipment_refine::refine_lines(it.refine_lines()),
        expires_at_day: it.expires_at_day(),
        pet_spring_expires_day: it.pet_spring_expires_day(),
        pet_spring_heal: i64::from(it.pet_spring_heal()),
        pet_spring_interval_secs: i64::from(it.pet_spring_interval_secs()),
        pet_aptitude: i64::from(it.pet_aptitude()),
        mount_tier: i64::from(it.mount_tier()),
        v3_innate_affixes: it
            .v3_innate_affixes()
            .map(|v| v.iter().map(str::to_owned).collect())
            .unwrap_or_default(),
        v3_enchant_label: s(it.v3_enchant_label()),
        v3_enchant_remaining_secs: it.v3_enchant_remaining_secs(),
        ..Default::default()
    })
}

pub(super) fn item(it: p::SnapItem) -> ItemInstance {
    ItemInstance {
        discard_guard: it.discard_guard(),
        i: it.i() as i64,
        definition_id: s(it.definition_id()),
        name: s(it.name()),
        icon: s(it.icon()),
        qty: it.qty() as i64,
        enchant: it.enchant() as i64,
        wear: it.wear() as i64,
        wear_max: it.wear_max() as i64,
        bound: it.bound(),
        quality: it.quality() as i64,
        item_class: it.item_class() as i64,
        wu_xing: it.wu_xing().0.saturating_sub(1),
        appearance_flags: it.appearance_flags(),
        gem_count: it.gem_count() as i64,
        pet_name: s(it.pet_name()),
        pet_level: it.pet_level() as i64,
        pet_exp: it.pet_exp(),
        pet_life: it.pet_life() as i64,
        pet_faith: it.pet_faith() as i64,
        sale_price: it.sale_price() as i64,
        equippable: it.equippable(),
        equip_slot: it.equip_slot() as i64,
        usable: it.usable(),
        inlay_stacks: crate::equipment_refine::inlay_stacks(it.inlay_stacks()),
        refine_lines: crate::equipment_refine::refine_lines(it.refine_lines()),
        expires_at_day: it.expires_at_day(),
        pet_spring_expires_day: it.pet_spring_expires_day(),
        pet_spring_heal: i64::from(it.pet_spring_heal()),
        pet_spring_interval_secs: i64::from(it.pet_spring_interval_secs()),
        pet_aptitude: i64::from(it.pet_aptitude()),
        mount_tier: i64::from(it.mount_tier()),
        v3_innate_affixes: it
            .v3_innate_affixes()
            .map(|v| v.iter().map(str::to_owned).collect())
            .unwrap_or_default(),
        v3_enchant_label: s(it.v3_enchant_label()),
        v3_enchant_remaining_secs: it.v3_enchant_remaining_secs(),
    }
}

/// What a chat line shows.
pub(crate) fn shown_item(line: p::S2cChat<'_>) -> Option<ItemInstance> {
    item_instance_from_slot(0, line.shown()?)
}
