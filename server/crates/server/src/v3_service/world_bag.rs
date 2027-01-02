//! Direct `world.bag` (1,000-slot) + overflow `world.store` (2,000-slot)
//! helpers for XLQY 3.0 drops, crafting, gacha, repair, and login migration.

use rand::Rng;
use xlqy3_shared::models::{Inventory, ItemContainer, ItemSlot};
use xlqy3_shared::v3::bag::{MountMake, V3StackItem};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::economy_cycle::V3ItemStore;
use xlqy3_shared::v3::equipment::V3Affix;

use crate::equipment_progression::classes;
use crate::inventory::{add_to_bag, bind_untradable, can_merge};
use crate::items::ItemCatalogue;
use crate::pet_mount::{MOUNT_KIND, PET_KIND};
use crate::v3_config;

use super::mount_bosses;

/// Maximum stack units per chunk when splitting large `u64` quantities.
pub(crate) const MAX_CHUNK_UNITS: u64 = 10_000;

/// Place `item` directly into `inventory.store` (merging if a compatible stack
/// exists, otherwise using the first empty slot). Returns `Err(item)` if all
/// 2,000 warehouse slots are occupied — never drops an item.
pub(crate) fn add_to_store(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> Result<(), ItemSlot> {
    if catalogue.validate_slot(&item).is_err() {
        return Err(item);
    }
    bind_untradable(&mut item);
    item.item_uid = 0;
    inventory.normalize_source_item_order();

    for index in 0..inventory.store.len() {
        if inventory.store[index]
            .as_ref()
            .is_some_and(|existing| can_merge(existing, &item))
        {
            inventory.store[index]
                .as_mut()
                .expect("checked store stack")
                .quantity += item.quantity;
            return Ok(());
        }
    }
    let Some(empty) = inventory.store.iter().position(Option::is_none) else {
        return Err(item);
    };
    inventory.prepare_source_item_for_insert(&mut item);
    let source_instance_id = item.source_instance_id;
    inventory.store[empty] = Some(item);
    inventory.note_source_item_appended(ItemContainer::Store, source_instance_id);
    Ok(())
}

/// Place `item` into `inventory.bag` (1,000 slots), overflowing into
/// `inventory.store` (2,000 slots) when the bag is full.
/// Returns `Ok(true)` if placed in `bag`, `Ok(false)` if overflowed to `store`,
/// or `Err(item)` only when all 3,000 slots are full (or the catalogue rejects it).
pub(crate) fn add_to_bag_or_store(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> Result<bool, ItemSlot> {
    item.item_uid = 0;
    if add_to_bag(inventory, catalogue, item.clone()).is_ok() {
        return Ok(true);
    }
    add_to_store(inventory, catalogue, item).map(|()| false)
}

/// Split `quantity` units of `name` into `min(stack_limit, 10_000)` chunks and
/// insert into `bag` (overflow `store`). Returns the number of unplaced units
/// (`0` on complete success).
pub fn add_stack_to_bag_or_store(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    name: &str,
    mut quantity: u64,
    bound: bool,
) -> u64 {
    if quantity == 0 {
        return 0;
    }
    let Some(definition) = catalogue.definition(name) else {
        return quantity;
    };
    let chunk_limit = u64::from(definition.behavior.stack.limit.max(1)).min(MAX_CHUNK_UNITS);
    while quantity > 0 {
        let units = quantity.min(chunk_limit) as u16;
        let Ok(mut slot) = catalogue.new_source_slot(name, units) else {
            break;
        };
        slot.bound = bound;
        apply_pet_defaults(&mut slot);
        if add_to_bag_or_store(inventory, catalogue, slot).is_err() {
            break;
        }
        quantity -= u64::from(units);
    }
    quantity
}

/// Apply standard XLQY 3.0 gacha/drop defaults when constructing a pet `ItemSlot`.
pub(crate) fn apply_pet_defaults(slot: &mut ItemSlot) {
    if slot.kind == PET_KIND {
        let mythic = &v3_config::current().pets_gacha.gacha.mythic_pool;
        slot.item_class = if mythic.contains(&slot.name) { 4 } else { 3 };
        slot.pet_level = slot.pet_level.max(85);
        slot.pet_life = slot.pet_life.max(30_000);
        slot.pet_faith = slot.pet_faith.max(220);
    }
}

/// Construct an `ItemSlot` from a legacy `V3StackItem` (preserving `bound`,
/// boss mount make + affixes, and mythic/rare pet defaults).
pub(crate) fn ordinary_slot(
    catalogue: &ItemCatalogue,
    stack: &V3StackItem,
    quantity: u16,
) -> Option<ItemSlot> {
    let mut slot = catalogue.new_source_slot(&stack.name, quantity).ok()?;
    slot.bound = stack.bound;
    slot.item_uid = 0;
    if slot.kind == MOUNT_KIND {
        slot = mount_bosses::made(catalogue, slot, stack.mount_make)?;
        slot.innate_affixes.clone_from(&stack.mount_affixes);
        slot.item_uid = 0;
    }
    apply_pet_defaults(&mut slot);
    Some(slot)
}

/// Construct an `ItemSlot` for a World Boss / Mount Boss mount drop directly.
pub(crate) fn make_boss_mount_slot<R: Rng + ?Sized>(
    catalogue: &ItemCatalogue,
    name: &str,
    tier: EquipTier,
    affixes: Vec<V3Affix>,
    rng: &mut R,
) -> Option<(ItemSlot, MountMake)> {
    let make = MountMake {
        item_class: tier as u8,
        appearance_flags: classes::roll_appearance(tier as i32, rng),
    };
    let slot = catalogue.new_source_slot(name, 1).ok()?;
    let mut slot = mount_bosses::made(catalogue, slot, make)?;
    slot.innate_affixes = affixes;
    slot.item_uid = 0;
    Some((slot, make))
}

/// Count non-expiring units of `name` in `inventory.bag`.
pub fn count_bag_item(inventory: &Inventory, name: &str) -> u64 {
    if name.is_empty() {
        return 0;
    }
    inventory
        .bag
        .iter()
        .flatten()
        .filter(|it| {
            it.name == name
                && it.quantity > 0
                && it.expires_at_day == 0
                && it.expires_at_ms == 0
        })
        .map(|it| u64::from(it.quantity))
        .sum()
}

/// Atomically consume `count` non-expiring units of `name` from `inventory.bag`.
pub(crate) fn consume_bag_item(inventory: &mut Inventory, name: &str, mut count: u64) -> bool {
    if count == 0 {
        return true;
    }
    if count_bag_item(inventory, name) < count {
        return false;
    }
    let mut removed_ids = Vec::new();
    inventory.bag.edit_where(
        |it| {
            it.name == name
                && it.quantity > 0
                && it.expires_at_day == 0
                && it.expires_at_ms == 0
        },
        |cell| {
            if count == 0 {
                return;
            }
            let item = cell.as_mut().expect("matched item");
            let take = u64::from(item.quantity).min(count);
            item.quantity -= take as u16;
            count -= take;
            if item.quantity == 0 {
                if let Some(gone) = cell.take() {
                    removed_ids.push(gone.source_instance_id);
                }
            }
        },
    );
    for id in removed_ids {
        inventory.note_source_item_removed(id);
    }
    true
}

/// `V3ItemStore` adapter operating directly over `(&mut Inventory, &ItemCatalogue)`.
pub(crate) struct WorldBagStore<'a> {
    inventory: &'a mut Inventory,
    catalogue: &'a ItemCatalogue,
}

impl<'a> WorldBagStore<'a> {
    pub(crate) fn new(inventory: &'a mut Inventory, catalogue: &'a ItemCatalogue) -> Self {
        Self {
            inventory,
            catalogue,
        }
    }
}

impl V3ItemStore for WorldBagStore<'_> {
    fn count_item(&self, name: &str) -> u64 {
        count_bag_item(self.inventory, name)
    }

    fn consume_item(&mut self, name: &str, count: u64) -> bool {
        consume_bag_item(self.inventory, name, count)
    }

    fn add_item(&mut self, name: &str, count: u64) -> Result<(), String> {
        let left = add_stack_to_bag_or_store(self.inventory, self.catalogue, name, count, false);
        if left > 0 {
            return Err(xlqy3_shared::tr!("背包与仓库已满，无法存放产出物品，请先清理空位").into());
        }
        Ok(())
    }
}
