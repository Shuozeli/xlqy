//! Hints for shop shelf items, which no player owns yet.
//!
//! A shelf `KmItem` keeps `m_SellCost = FALSE`, so `DrawHintPos` draws its
//! 买入价格 line instead of the 卖出价格 an owned item shows; both shelves
//! otherwise run the same `DrawHintPos` as a bag item, so they build an
//! instance and reuse the single hint path.
use super::{item_tooltip_for_instance, ItemInstance, ItemTooltip, ShopEntry, WorldSnapshot};

/// NPC-shop shelf: `KmShop::ShopFile` loads the list with
/// `m_ItemList.Load(FileName)`, so its `KmItem`s carry full wear
/// (`KmItem::Load`, KmItem.cpp:56: 耐久度 N/N) and no enchant, binding or gems.
pub fn item_definition_tooltip(w: &WorldSnapshot, definition_id: &str) -> Option<ItemTooltip> {
    let def = crate::item_catalogue::definition_by_id(&w.item_defs, definition_id)?;
    shelf_tooltip(
        w,
        ItemInstance {
            definition_id: def.definition_id.clone(),
            name: def.name.clone(),
            icon: def.visual_asset_id.clone(),
            qty: 1,
            equippable: def.equip_slot >= 0,
            equip_slot: def.equip_slot,
            wear: def.stats.durability_max,
            wear_max: def.stats.durability_max,
            ..Default::default()
        },
    )
}

/// 藏珍阁 shelf: `KmItemShop::LoadItem` (C/ItemShop.cpp:155-181) writes the
/// `ShopItem.txt` 类别/品质/数量/五行/认主/属性/有效期 into each shelf item,
/// so the hint shows the item actually sold, not the bare template.
pub fn cash_shelf_tooltip(w: &WorldSnapshot, entry: &ShopEntry) -> Option<ItemTooltip> {
    let def = crate::item_catalogue::definition_by_id(&w.item_defs, &entry.item_id)?;
    shelf_tooltip(
        w,
        ItemInstance {
            definition_id: def.definition_id.clone(),
            name: def.name.clone(),
            icon: def.visual_asset_id.clone(),
            qty: i64::from(entry.configured_quantity),
            equippable: def.equip_slot >= 0,
            equip_slot: def.equip_slot,
            wear: def.stats.durability_max,
            wear_max: def.stats.durability_max,
            item_class: entry.item_class,
            quality: entry.quality,
            wu_xing: entry.wu_xing,
            bound: entry.bound,
            appearance_flags: entry.appearance_flags,
            expires_at_day: entry.expires_at_day,
            ..Default::default()
        },
    )
}

fn shelf_tooltip(w: &WorldSnapshot, instance: ItemInstance) -> Option<ItemTooltip> {
    let mut tooltip = item_tooltip_for_instance(w, &instance)?;
    // m_SellCost = FALSE: the caller supplies the 买入价格 (`shop_price`).
    tooltip.sell_cost = 0;
    Some(tooltip)
}
