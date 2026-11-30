use crate::{ShopKind, ShopSnap, WindowId};

/// Assistant.cpp loads then Show(); NPC ShopFile() additionally opens equipment.
pub fn catalogue_windows(shop: &ShopSnap) -> &'static [WindowId] {
    if shop.kind == ShopKind::Normal && shop.npc_id.is_empty() {
        &[WindowId::Shop]
    } else {
        &[WindowId::Shop, WindowId::Inventory]
    }
}
