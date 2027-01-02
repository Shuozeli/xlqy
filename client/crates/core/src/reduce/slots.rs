//! Item-slot resolution for the reducer: the server action of a
//! cross-container move and the authoritative occupant of a slot.
use super::*;

/// The server action for a cross-container item move (the ones the server
/// supports today; the rest are local-only until wired per feature).
pub(super) fn move_action(from: SlotRef, to: SlotRef, item: &ItemRef) -> Option<ServerAction> {
    use SlotRef::*;
    match (from, to) {
        (Bag(_), Equip(target))
            if item
                .equip_kind
                .is_some_and(|kind| target.accepts_kind(kind)) =>
        {
            Some(ServerAction::act("equip", "", item.server_idx))
        }
        (Equip(_), Bag(_)) => Some(ServerAction::act("unequip", "", item.server_idx)),
        // Combined.cpp OnMouseDown swaps GpEquip's pick item into the box
        // whatever list it came from, so worn equipment goes straight into
        // (and back out of) the 生活技能 box without visiting the bag.
        (Equip(_), LifeSkill(_)) => Some(ServerAction::MoveItem { from, to }),
        (LifeSkill(_), Equip(target))
            if item
                .equip_kind
                .is_some_and(|kind| target.accepts_kind(kind)) =>
        {
            Some(ServerAction::MoveItem { from, to })
        }
        // 背包内换位/交换: move item at bag `f` to bag `t` (server swaps if `t` filled).
        // arg = source index, idx = target index.
        (Bag(f), Bag(t)) => Some(ServerAction::act("movebag", &f.to_string(), t as u64)),
        (Bag(f), LifeSkill(t)) => Some(ServerAction::act("movetocraft", &f.to_string(), t as u64)),
        (LifeSkill(f), Bag(t)) => {
            Some(ServerAction::act("movefromcraft", &f.to_string(), t as u64))
        }
        (LifeSkill(f), LifeSkill(t)) => {
            Some(ServerAction::act("movecraft", &f.to_string(), t as u64))
        }
        (Cursor, Bag(t)) => Some(ServerAction::act("movefromcursor", "", t as u64)),
        (Cursor, LifeSkill(t)) => Some(ServerAction::act("movecursortocraft", "", t as u64)),
        (Bag(_), QuickItem(_))
        | (QuickItem(_), Bag(_))
        | (QuickItem(_), QuickItem(_))
        | (Cursor, QuickItem(_))
        | (QuickItem(_), Cursor) => Some(ServerAction::MoveItem { from, to }),
        (Bag(f), Storage(t)) => Some(ServerAction::MoveItem {
            from: Bag(f),
            to: Storage(t),
        }),
        (Storage(f), Bag(t)) => Some(ServerAction::MoveItem {
            from: Storage(f),
            to: Bag(t),
        }),
        (Storage(f), Storage(t)) => Some(ServerAction::MoveItem {
            from: Storage(f),
            to: Storage(t),
        }),
        (Cursor, Storage(t)) => Some(ServerAction::MoveItem {
            from: Cursor,
            to: Storage(t),
        }),
        (Storage(f), Cursor) => Some(ServerAction::MoveItem {
            from: Storage(f),
            to: Cursor,
        }),
        (Bag(f), Sale(t)) => Some(ServerAction::MoveItem {
            from: Bag(f),
            to: Sale(t),
        }),
        (Sale(f), Bag(t)) => Some(ServerAction::MoveItem {
            from: Sale(f),
            to: Bag(t),
        }),
        (Sale(f), Sale(t)) => Some(ServerAction::MoveItem {
            from: Sale(f),
            to: Sale(t),
        }),
        (Cursor, Sale(t)) => Some(ServerAction::MoveItem {
            from: Cursor,
            to: Sale(t),
        }),
        (Sale(f), Cursor) => Some(ServerAction::MoveItem {
            from: Sale(f),
            to: Cursor,
        }),
        (Bag(f), Trade(t)) => Some(ServerAction::Trade(TradeIntent::AddItem {
            bag_slot: u16::try_from(f).ok()?,
            offer_slot: u8::try_from(t).ok()?,
        })),
        (Trade(f), Bag(_)) => Some(ServerAction::Trade(TradeIntent::RemoveItem {
            offer_slot: u8::try_from(f).ok()?,
        })),
        _ => None,
    }
}

/// Resolve what item currently sits in `slot`, from the authoritative game state
/// snapshot (bag/equip arrays). Lets the state machine pick-up/swap without a UI.
pub fn slot_occupant(w: &WorldSnapshot, slot: SlotRef) -> Option<ItemRef> {
    let project = |it: &ItemInstance, server_idx: i64| -> ItemRef {
        ItemRef {
            id: it.discard_guard,
            name: it.name.clone(),
            icon: w
                .item_defs
                .iter()
                .find(|definition| definition.definition_id == it.definition_id)
                .map(|definition| definition.visual_asset_id.clone())
                .unwrap_or_default(),
            qty: it.qty as u32,
            // The catalogue field is unsigned and cannot represent a
            // non-equipment sentinel.  Trust the per-instance typed flags sent
            // by the server, otherwise every consumable is classified as slot
            // zero equipment and clicking 使用 becomes a silent no-op.
            equip_kind: it.equippable.then_some(it.equip_slot as u8),
            server_idx: server_idx as u64,
            not_usable: !it.usable && !it.equippable,
        }
    };
    let read = |list: &[ItemInstance], idx: i64| -> Option<ItemRef> {
        list.iter()
            .find(|it| it.i == idx)
            .map(|it| project(it, idx))
    };
    match slot {
        SlotRef::Bag(i) => read(&w.bag, i as i64),
        SlotRef::QuickItem(i) => read(&w.quick_items, i as i64),
        SlotRef::Equip(s) => read(&w.equip, s.to_idx() as i64),
        SlotRef::Trade(i) => read(&w.trade.mine.items, i as i64),
        SlotRef::LifeSkill(i) => read(&w.craft, i as i64),
        SlotRef::Storage(i) => read(&w.store, i as i64),
        SlotRef::Sale(i) => read(&w.sale, i as i64),
        // The server cursor is a singleton container. Crafted/picked items may
        // retain a source index which is not zero, but that index does not
        // identify a second cursor slot. The wire command still addresses the
        // one canonical cursor slot as zero.
        SlotRef::Cursor => w.cursor.as_ref().map(|item| project(item, 0)),
    }
}
