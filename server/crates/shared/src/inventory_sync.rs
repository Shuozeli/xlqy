//! One ordered inventory stream per login. A full frame resets revision to
//! zero. The server never advances the baseline for a suppressed update.
use crate::{
    encode::{build_item_slot, encode_s2c},
    models::{Inventory, ItemContainer, ItemSlot, S2cMsg},
    proto::wrapper::xlqy3::proto as p,
};
use flatbuffers::FlatBufferBuilder;

pub fn requested(frame: &[u8]) -> bool {
    let Ok(w) = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame) else {
        return false;
    };
    w.msg_as_c2s_login()
        .map(|m| m.inventory_deltas())
        .or_else(|| w.msg_as_c2s_resume().map(|m| m.inventory_deltas()))
        .or_else(|| w.msg_as_c2s_register().map(|m| m.inventory_deltas()))
        .unwrap_or(false)
}

#[derive(Default)]
pub struct InventoryLink {
    enabled: bool,
    last: Option<Box<S2cMsg>>,
    revision: u32,
}
impl InventoryLink {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
        self.revision = 0;
    }
    /// Called at the ordered outbox boundary, after a transaction commits.
    pub fn send(&mut self, msg: S2cMsg, background: bool) -> Option<Vec<u8>> {
        let bytes = match self.last.as_deref() {
            Some(last) => {
                match encode_update(last, &msg, self.revision, background, self.enabled) {
                    Update::Quiet => return None,
                    Update::Delta(bytes) => {
                        self.revision += 1;
                        bytes
                    }
                    Update::Full => {
                        self.revision = 0;
                        encode_s2c(&msg)
                    }
                }
            }
            None => encode_s2c(&msg),
        };
        if let Some(last) = &mut self.last {
            **last = msg;
        } else {
            self.last = Some(Box::new(msg));
        }
        Some(bytes)
    }
}
enum Update {
    Quiet,
    Full,
    Delta(Vec<u8>),
}
const MAX_CHANGES: usize = 128;
type Change<'a> = (ItemContainer, u16, Option<&'a ItemSlot>);
fn changes<'a>(old: &Inventory, new: &'a Inventory) -> Option<Vec<Change<'a>>> {
    use ItemContainer::*;
    let mut result = Vec::new();
    for (kind, a, b) in [
        (Bag, &old.bag, &new.bag),
        (Store, &old.store, &new.store),
        (Quick, &old.quick, &new.quick),
        (Equip, &old.equip, &new.equip),
        (Craft, &old.craft, &new.craft),
        (Sale, &old.sale, &new.sale),
        (Trade, &old.trade, &new.trade),
    ] {
        if a.is_same(b) {
            continue;
        }
        if a.len() != b.len() {
            return None;
        }
        for i in b.changed_indices(a) {
            if result.len() == MAX_CHANGES {
                return None;
            }
            result.push((kind, i as u16, b[i].as_ref()));
        }
    }
    if old.cursor != new.cursor {
        if result.len() == MAX_CHANGES {
            return None;
        }
        result.push((Cursor, 0, new.cursor.as_ref()));
    }
    Some(result)
}

fn encode_update(
    last: &S2cMsg,
    msg: &S2cMsg,
    revision: u32,
    background: bool,
    enabled: bool,
) -> Update {
    let S2cMsg::Inventory {
        inv: before,
        gold: g,
        store_gold: s,
        item_gold: i,
        cloth_appearance: c,
        weapon_appearance: w,
        cloth_class_override: cc,
        weapon_class_override: wc,
        aura_tint: at,
    } = last
    else {
        return Update::Full;
    };
    let S2cMsg::Inventory {
        inv,
        gold,
        store_gold,
        item_gold,
        cloth_appearance,
        weapon_appearance,
        cloth_class_override,
        weapon_class_override,
        aura_tint,
    } = msg
    else {
        return Update::Full;
    };
    let Some(diff) = changes(before, inv) else {
        return Update::Full;
    };
    if background
        && diff.is_empty()
        && (g, s, i, c, w, cc, wc, at)
            == (
                gold,
                store_gold,
                item_gold,
                cloth_appearance,
                weapon_appearance,
                cloth_class_override,
                weapon_class_override,
                aura_tint,
            )
    {
        return Update::Quiet;
    }
    if !enabled || revision >= 255 {
        return Update::Full;
    }
    let mut b = FlatBufferBuilder::with_capacity(512);
    let mut offsets = Vec::with_capacity(diff.len());
    for (container, slot, value) in diff {
        let item = value.map(|item| build_item_slot(&mut b, item));
        offsets.push(p::InventoryChange::create(
            &mut b,
            &p::InventoryChangeArgs {
                container: p::ItemContainer(container as u8),
                slot,
                item,
            },
        ));
    }
    let changes = b.create_vector(&offsets);
    let update = p::S2cInventory::create(
        &mut b,
        &p::S2cInventoryArgs {
            inventory: None,
            changes: Some(changes),
            revision: revision + 1,
            gold: *gold,
            store_gold: *store_gold,
            item_gold: *item_gold,
            cloth_appearance: *cloth_appearance,
            weapon_appearance: *weapon_appearance,
            cloth_class_override: *cloth_class_override,
            weapon_class_override: *weapon_class_override,
            aura_tint: *aura_tint,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cInventory,
            msg: Some(update.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    Update::Delta(b.finished_data().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn message(inv: &Inventory) -> S2cMsg {
        S2cMsg::Inventory {
            inv: inv.clone(),
            gold: 9,
            store_gold: 3,
            item_gold: 2,
            cloth_appearance: 1,
            weapon_appearance: 5,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
        }
    }
    fn frame(bytes: &[u8]) -> p::S2cInventory<'_> {
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)
            .unwrap()
            .msg_as_s2c_inventory()
            .unwrap()
    }
    #[test]
    fn ordered_patches_cover_moves_removal_currency_and_rebase() {
        let mut inv = Inventory::default();
        inv.bag[999] = Some(ItemSlot {
            name: "药草".into(),
            quantity: 4,
            ..Default::default()
        });
        let mut link = InventoryLink::new(true);
        let initial = link.send(message(&inv), false).unwrap();
        assert!(frame(&initial).inventory().is_some());
        assert!(link.send(message(&inv), true).is_none());
        inv.store[1999] = inv.bag[999].take();
        let moved = link.send(message(&inv), true).unwrap();
        let patch = frame(&moved);
        assert_eq!(patch.revision(), 1);
        assert!(patch.inventory().is_none());
        let changes = patch.changes().unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes.get(0).slot(), 999);
        assert!(changes.get(0).item().is_none());
        assert_eq!(changes.get(1).container(), p::ItemContainer::Store);
        assert_eq!(changes.get(1).slot(), 1999);
        assert_eq!(changes.get(1).item().unwrap().quantity(), 4);
        assert!(crate::encode::decode_s2c(&moved).is_err());
        let mut currency = message(&inv);
        if let S2cMsg::Inventory { gold, .. } = &mut currency {
            *gold = 99;
        }
        let update = link.send(currency, true).unwrap();
        assert_eq!(frame(&update).changes().unwrap().len(), 0);
        assert_eq!(frame(&update).gold(), 99);
        assert_eq!(frame(&update).revision(), 2);
        link.reset();
        assert!(frame(&link.send(message(&inv), false).unwrap())
            .inventory()
            .is_some());
        for n in 1..=255 {
            assert_eq!(
                frame(&link.send(message(&inv), false).unwrap()).revision(),
                n
            );
        }
        assert!(frame(&link.send(message(&inv), false).unwrap())
            .inventory()
            .is_some());
        inv.bag.fill(inv.store[1999].clone());
        assert!(frame(&link.send(message(&inv), false).unwrap())
            .inventory()
            .is_some());
        let mut legacy = InventoryLink::new(false);
        legacy.send(message(&inv), false).unwrap();
        inv.bag[128] = None;
        assert!(frame(&legacy.send(message(&inv), false).unwrap())
            .inventory()
            .is_some());
    }
}
