//! What 3.0 gives goes into a bag of its own. The workshop, the 灵兽使者 and
//! the equipment screen work with the ordinary bag, so everything the item
//! catalogue knows moves on into that one while it has room. Equipment
//! (`equip_bag`) stays: an ordinary slot cannot hold it.

use super::*;
use crate::inventory::{add_to_bag, can_merge, AddOutcome};
use crate::items::ItemCatalogue;
use crate::pet_mount::{MOUNT_KIND, PET_KIND};
use xlqy3_shared::models::{Inventory, ItemSlot};
use xlqy3_shared::v3::bag::V3StackItem;

/// Places of the ordinary bag that stay free for loot and purchases.
const KEEP_FREE: usize = 10;

/// An ordinary item made of `quantity` units of a 3.0 stack; `None` when the
/// item catalogue does not know it.
pub(super) fn ordinary_slot(
    catalogue: &ItemCatalogue,
    stack: &V3StackItem,
    quantity: u16,
) -> Option<ItemSlot> {
    let mut slot = catalogue.new_source_slot(&stack.name, quantity).ok()?;
    slot.bound = stack.bound;
    if slot.kind == MOUNT_KIND {
        slot = mount_bosses::made(catalogue, slot, stack.mount_make)?;
        slot.innate_affixes.clone_from(&stack.mount_affixes);
    }
    if slot.kind == PET_KIND {
        let mythic = &v3_config::current().pets_gacha.gacha.mythic_pool;
        slot.item_class = if mythic.contains(&stack.name) { 4 } else { 3 };
        slot.pet_level = slot.pet_level.max(85);
        slot.pet_life = slot.pet_life.max(30_000);
        slot.pet_faith = slot.pet_faith.max(220);
    }
    Some(slot)
}

/// Puts `slot` in the ordinary bag, for a piece or a partner that is put on
/// out of 3.0's own bag. The player may see an empty 百宝囊, so a refusal says
/// which bag is full, and how full.
pub(super) fn into_ordinary_bag(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    slot: ItemSlot,
) -> Result<AddOutcome, String> {
    add_to_bag(inventory, catalogue, slot).map_err(|error| {
        if error.0 != "inventory-full" {
            return pets::refusal(error.0).into();
        }
        let used = inventory.bag.iter().flatten().count();
        let places = inventory.bag.len();
        xlqy3_shared::tr!("普通背包已满（{}/{}），请先腾出一格", used, places)
    })
}

impl V3RuntimeService {
    /// Whether stacks stayed in 3.0's own bag at the last [`Self::hand_over`]
    /// because the ordinary one is full.
    pub(crate) fn left_something_over(&self, name: &str) -> bool {
        self.left_over.get(name).is_some_and(|left| left.0 > 0)
    }

    /// Move the character's stacks into the ordinary bag. What found no room
    /// is tried again only with `again`, or when the stacks have changed.
    /// Returns whether anything moved.
    pub(crate) fn hand_over(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        again: bool,
    ) -> bool {
        self.see(player);
        let Some(rec) = self.players.get_mut(&player.name) else {
            return false;
        };
        let stacks = &mut rec.bag.item_bag;
        let size = |stacks: &[V3StackItem]| {
            let units = stacks.iter().map(|stack| stack.quantity).sum::<u64>();
            (stacks.len(), units)
        };
        if stacks.is_empty() {
            self.left_over.remove(&player.name);
            return false;
        }
        if !again && self.left_over.get(&player.name) == Some(&size(stacks)) {
            return false;
        }
        let bag = &player.inventory.bag;
        let mut free = bag.iter().filter(|slot| slot.is_none()).count();
        free = free.saturating_sub(KEEP_FREE);
        let mut moved = false;
        for stack in stacks.iter_mut() {
            let Some(definition) = catalogue.definition(&stack.name) else {
                continue;
            };
            let limit = u64::from(definition.behavior.stack.limit.max(1));
            while stack.quantity > 0 {
                let units = stack.quantity.min(limit) as u16;
                let Some(slot) = ordinary_slot(catalogue, stack, units) else {
                    break;
                };
                let bag = &player.inventory.bag;
                let joins = bag.iter().flatten().any(|held| can_merge(held, &slot));
                if !joins && free == 0 {
                    break;
                }
                let Ok(added) = add_to_bag(&mut player.inventory, catalogue, slot) else {
                    break;
                };
                if !added.merged {
                    free = free.saturating_sub(1);
                }
                stack.quantity -= u64::from(units);
                moved = true;
            }
        }
        stacks.retain(|stack| stack.quantity > 0);
        self.left_over.insert(player.name.clone(), size(stacks));
        if moved {
            self.unsaved.record(rec);
        }
        moved
    }
}
