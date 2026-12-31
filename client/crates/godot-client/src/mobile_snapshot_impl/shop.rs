//! The shop and the storage.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    bag::project_item,
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{
    bag_shop_commands, details_projection as details,
    details_projection::{hash_items, hash_viewer},
    prompt_projection, ui,
};

/// The shop and the storage.
pub(super) fn update_shop(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let shop_fp = hash_of(|h| {
        if let Some(sh) = world.shop.as_ref() {
            sh.shop_id.hash(h);
            hash_viewer(h, world);
            sh.npc_name.hash(h);
            for entry in &sh.items {
                (&entry.item_id, entry.unit_price, entry.available).hash(h);
            }
            sh.last_result.as_ref().map(|r| &r.reason).hash(h);
            world.char.gold.hash(h);
            world.item_gold.hash(h);
        } else {
            0usize.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.shop_fp,
        shop_fp,
        "shop",
        || project_shop(world).unwrap_or(Value::Null),
    );

    // Storage
    let storage_fp = hash_of(|h| {
        model.is_open(ui::WindowId::Storage).hash(h);
        world.store_gold.hash(h);
        world.char.gold.hash(h);
        hash_viewer(h, world);
        hash_items(h, &world.store);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.storage_fp,
        storage_fp,
        "storage",
        || project_storage(model, world),
    );
}

fn project_shop(world: &ui::WorldSnapshot) -> Option<Value> {
    let shop = world.shop.as_ref()?;
    let items: Vec<Value> = shop
        .items
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let def = world
                .item_defs
                .iter()
                .find(|d| d.definition_id == entry.item_id || d.name == entry.item_name);
            let icon = def.map(|d| d.visual_asset_id.as_str()).unwrap_or("");
            let mut tooltip = if entry.currency == ui::ShopCurrency::ItemGold {
                ui::cash_shelf_tooltip(world, entry)
            } else {
                ui::item_definition_tooltip(world, &entry.item_id)
            };
            if let Some(tooltip) = tooltip.as_mut() {
                tooltip.shop_price = entry.unit_price;
                tooltip.shop_currency = entry.currency;
            }
            let kind_str = format!("{:?}", def.map(|d| d.kind).unwrap_or(ui::ItemKind::Unknown));
            json!({
                "idx": idx,
                "id": entry.item_id,
                "name": entry.item_name,
                "icon": icon,
                "itemKind": kind_str,
                "hint": tooltip.as_ref().map(details::item_hint),
                "price": entry.unit_price,
                "currency": prompt_projection::currency_name(entry.currency),
                "available": entry.available && def.is_some(),
                "qty": entry.configured_quantity.max(1),
            })
        })
        .collect();
    Some(json!({
        "shopId": shop.shop_id,
        "kind": format!("{:?}", shop.kind),
        "npcId": shop.npc_id,
        "npcName": if shop.npc_name.is_empty() { "藏珍阁 / 商铺" } else { shop.npc_name.as_str() },
        "items": items,
        "notice": shop.last_result.as_ref().map(|r| &r.reason),
    }))
}

fn project_storage(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let mut items: Vec<&ui::ItemInstance> = world
        .store
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    items.sort_by_key(|it| it.i);
    json!({
        "open": model.is_open(ui::WindowId::Storage),
        "storeGold": world.store_gold,
        "capacity": bag_shop_commands::STORAGE_SLOT_COUNT,
        "items": items.into_iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
    })
}
