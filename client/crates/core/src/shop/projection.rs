use crate::{
    ItemKind, ItemTooltip, ItemView, ShopCurrency, ShopItemService, ShopKind, ShopResult, UiModel,
    WorldSnapshot,
};

#[derive(Clone, PartialEq, Debug)]
pub struct ShopServiceContext {
    pub service: ShopItemService,
    pub shop_id: String,
    pub npc_id: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ShopEntryView {
    pub item_id: String,
    pub item_name: String,
    pub item: ItemView,
    pub item_kind: ItemKind,
    /// `KmShop::OnMouseMove` stores the hovered shelf item as `m_HintItem` and
    /// `Draw` paints `DrawHint`. None when the identity is missing or ambiguous,
    /// exactly like the icon: never borrow another definition's attributes.
    pub tooltip: Option<ItemTooltip>,
    pub unit_price: u64,
    pub currency: ShopCurrency,
    pub stock: i32,
    pub available: bool,
    pub hud_x: i32,
    pub hud_y: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ShopCarriedBagItem {
    pub bag_slot: u16,
    pub quantity: u16,
    pub item_name: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ShopView {
    pub shop_id: String,
    pub kind: ShopKind,
    pub npc_id: String,
    pub npc_name: String,
    pub items: Vec<ShopEntryView>,
    pub carried_bag_item: Option<ShopCarriedBagItem>,
    /// Whether any item is on the cursor (`GpEquip->GetPickItem()`), whatever
    /// list it was picked from.
    pub carrying_item: bool,
    pub service: Option<ShopItemService>,
    pub last_result: Option<ShopResult>,
    /// The character's 元宝 (`GpSpc->m_ItemGold`), drawn by the 藏珍阁 as
    /// `m_GoldNum` and refreshed by every inventory frame and shop result.
    pub item_gold: u64,
}

pub fn project_shop(model: &UiModel, world: &WorldSnapshot) -> Option<ShopView> {
    // Shop::Show does not load a catalogue: before the first selection it
    // displays the original empty panel. This is a view, not a fake server list.
    let empty = crate::ShopSnap {
        kind: ShopKind::Normal,
        ..Default::default()
    };
    let shop = world
        .shop
        .as_ref()
        .or_else(|| model.is_open(crate::WindowId::Shop).then_some(&empty))?;
    let items = shop
        .items
        .iter()
        .map(|entry| {
            let definition =
                crate::item_catalogue::definition_by_id(&world.item_defs, &entry.item_id);
            let item_kind = definition.map_or(ItemKind::Unknown, |definition| definition.kind);
            // The 藏珍阁 hint shows the delivered item (SHOP-08), an NPC
            // shelf the bare catalogue item.
            let mut tooltip = if entry.currency == ShopCurrency::ItemGold {
                crate::cash_shelf_tooltip(world, entry)
            } else {
                crate::item_definition_tooltip(world, &entry.item_id)
            };
            if let Some(tip) = tooltip.as_mut() {
                tip.shop_price = entry.unit_price;
                tip.shop_currency = entry.currency;
            }
            ShopEntryView {
                item_id: entry.item_id.clone(),
                item_name: entry.item_name.clone(),
                item: ItemView {
                    name: entry.item_name.clone(),
                    icon: definition
                        .map(|definition| definition.visual_asset_id.clone())
                        .unwrap_or_default(),
                    qty: i64::from(entry.configured_quantity.max(1)),
                    enchant: 0,
                    item_class: 0,
                    gold_affix_count: 0,
                    has_v3_enchant: false,
                    equip_kind: None,
                    equippable: false,
                    usable: false,
                },
                item_kind,
                tooltip,
                unit_price: entry.unit_price,
                currency: entry.currency,
                stock: entry.stock,
                available: entry.available && definition.is_some(),
                hud_x: entry.hud_x,
                hud_y: entry.hud_y,
            }
        })
        .collect();
    let carried_bag_item = model.carried.as_ref().and_then(|carried| {
        let crate::SlotRef::Bag(slot) = carried.source else {
            return None;
        };
        Some(ShopCarriedBagItem {
            bag_slot: u16::try_from(slot).ok()?,
            quantity: u16::try_from(carried.item.qty).ok()?,
            item_name: carried.item.name.clone(),
        })
    });
    Some(ShopView {
        shop_id: shop.shop_id.clone(),
        kind: shop.kind,
        npc_id: shop.npc_id.clone(),
        npc_name: shop.npc_name.clone(),
        items,
        carried_bag_item,
        carrying_item: model.carried.is_some(),
        service: model.shop_service,
        last_result: shop.last_result.clone(),
        // XLQY 3.0 classic 藏珍阁 settles strictly in single currency 「钱」 (never 元宝).
        item_gold: if crate::v3_ui::V3FeatureVisibility::default().show_yuanbao {
            u64::try_from(world.item_gold).unwrap_or(0)
        } else {
            u64::try_from(world.char.gold.max(0)).unwrap_or(0)
        },
    })
}

pub fn active_shop_service(model: &UiModel, world: &WorldSnapshot) -> Option<ShopServiceContext> {
    let service = model.shop_service?;
    let shop = world.shop.as_ref();
    if shop.is_none() && !model.is_open(crate::WindowId::Shop) {
        return None;
    }
    Some(ShopServiceContext {
        service,
        shop_id: shop.map(|shop| shop.shop_id.clone()).unwrap_or_default(),
        npc_id: shop.map(|shop| shop.npc_id.clone()).unwrap_or_default(),
    })
}

pub const fn uses_quantity_prompt(kind: ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Material
            | ItemKind::Food
            | ItemKind::PetFood
            | ItemKind::Charm
            | ItemKind::Task
            | ItemKind::Obj
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_material_boundary_uses_quantity_input() {
        assert!(!uses_quantity_prompt(ItemKind::Gem));
        assert!(uses_quantity_prompt(ItemKind::Material));
        assert!(uses_quantity_prompt(ItemKind::Obj));
    }
}
