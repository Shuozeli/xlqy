use super::super::{hydrate_item_definition_ids, item_instance_from_slot, p};
use xlqy_core::world::{ItemInstance, WorldSnapshot};

pub struct InventoryPatch {
    revision: u32,
    cells: Vec<(u8, i64, Option<ItemInstance>)>,
}

pub(in crate::decode) fn decode(frame: p::S2cInventory<'_>) -> Result<Option<InventoryPatch>, ()> {
    let revision = frame.revision();
    let Some(changes) = frame.changes() else {
        let inv = frame.inventory().ok_or(())?;
        if revision != 0
            || inv.bag().is_some_and(|v| v.len() > 1000)
            || inv.store().is_some_and(|v| v.len() > 2000)
            || inv.equip().is_some_and(|v| v.len() > 10)
            || inv.quick().is_some_and(|v| v.len() > 5)
            || inv.craft().is_some_and(|v| v.len() > 32)
            || inv.sale().is_some_and(|v| v.len() > 64)
            || inv.trade().is_some_and(|v| v.len() > 24)
        {
            return Err(());
        }
        return Ok(None);
    };
    if frame.inventory().is_some() || !(1..=255).contains(&revision) || changes.len() > 128 {
        return Err(());
    }
    let mut seen = std::collections::HashSet::with_capacity(changes.len());
    let mut cells = Vec::with_capacity(changes.len());
    for change in changes {
        let kind = change.container();
        let capacity = match kind {
            p::ItemContainer::Bag => 1000,
            p::ItemContainer::Quick => 5,
            p::ItemContainer::Equip => 10,
            p::ItemContainer::Craft => 32,
            p::ItemContainer::Cursor => 1,
            p::ItemContainer::Sale => 64,
            p::ItemContainer::Store => 2000,
            p::ItemContainer::Trade => 24,
            _ => return Err(()),
        };
        let index = change.slot();
        if index >= capacity || !seen.insert((kind.0, index)) {
            return Err(());
        }
        let item = match change.item() {
            None => None,
            Some(item) if item.quantity() > 0 => {
                Some(item_instance_from_slot(index.into(), item).ok_or(())?)
            }
            _ => return Err(()),
        };
        cells.push((kind.0, index.into(), item));
    }
    Ok(Some(InventoryPatch { revision, cells }))
}

pub(in crate::decode) fn fault(world: &mut WorldSnapshot) -> bool {
    if world.inventory_revision == Some(u32::MAX) {
        return false;
    }
    world.inventory_revision = Some(u32::MAX);
    xlqy_core::action_feedback::push_system_line(
        world,
        xlqy_core::tr!("物品同步中断，请重新连接以刷新背包和仓库。").into(),
    );
    true
}

impl InventoryPatch {
    pub(in crate::decode) fn apply(&self, world: &mut WorldSnapshot) -> bool {
        if world.inventory_revision != Some(self.revision - 1) {
            return false;
        }
        for (kind, index, item) in &self.cells {
            let mut item = item.clone();
            if let Some(v) = &mut item {
                hydrate_item_definition_ids(std::slice::from_mut(v), &world.item_defs);
            }
            let slots = match p::ItemContainer(*kind) {
                p::ItemContainer::Bag => &mut world.bag,
                p::ItemContainer::Store => &mut world.store,
                p::ItemContainer::Equip => &mut world.equip,
                p::ItemContainer::Quick => &mut world.quick_items,
                p::ItemContainer::Craft => &mut world.craft,
                p::ItemContainer::Sale => &mut world.sale,
                p::ItemContainer::Cursor => {
                    world.cursor = item;
                    continue;
                }
                // Trade has its own authoritative TradeSnap, as for a full inventory.
                p::ItemContainer::Trade => continue,
                _ => unreachable!("validated container"),
            };
            match (slots.binary_search_by_key(index, |v| v.i), item) {
                (Ok(i), Some(v)) => slots[i] = v,
                (Ok(i), None) => {
                    slots.remove(i);
                }
                (Err(i), Some(v)) => slots.insert(i, v),
                (Err(_), None) => {}
            }
        }
        world.inventory_revision = Some(self.revision);
        true
    }
}
