//! Items, worn equipment and the bag.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{
    details_projection as details,
    details_projection::{hash_items, hash_viewer},
    ui,
};

/// Worn equipment and the bag.
pub(super) fn update_bag(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let equip_fp = hash_of(|h| {
        hash_viewer(h, world);
        hash_items(h, &world.equip);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.equip_fp,
        equip_fp,
        "equip",
        || Value::Array(project_equip(world)),
    );

    let bag_fp = hash_of(|h| {
        hash_viewer(h, world);
        world.char.gold.hash(h);
        world.item_gold.hash(h);
        world.item_locked.hash(h);
        hash_items(h, &world.bag);
        // The comparison card is against the worn item.
        hash_items(h, &world.equip);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.bag_fp,
        bag_fp,
        "bag",
        || project_bag(world),
    );
}

pub(crate) fn project_item(world: &ui::WorldSnapshot, item: &ui::ItemInstance) -> Value {
    project_item_ext(world, item, false)
}

fn project_item_ext(
    world: &ui::WorldSnapshot,
    item: &ui::ItemInstance,
    with_compare: bool,
) -> Value {
    let def = xlqy_core::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id);
    let icon = def
        .filter(|d| !d.visual_asset_id.is_empty())
        .map(|d| d.visual_asset_id.as_str())
        .unwrap_or(item.icon.as_str());
    let tooltip = ui::item_instance_tooltip(world, item);
    let category = if item.equippable {
        "equip"
    } else if item.usable {
        "usable"
    } else {
        match def.map(|d| d.kind).unwrap_or(ui::ItemKind::Unknown) {
            ui::ItemKind::Task => "task",
            ui::ItemKind::Gem | ui::ItemKind::Material => "material",
            _ => "other",
        }
    };

    json!({
        "slot": item.i,
        "guard": item.discard_guard.to_string(),
        "id": item.definition_id,
        "name": item.name,
        "icon": icon,
        "qty": item.qty,
        "enchant": item.enchant,
        "quality": item.quality,
        "itemClass": item.item_class,
        "light": crate::item_light::of_item(world, item),
        "category": category,
        "equippable": item.equippable,
        "equipSlot": item.equip_slot,
        "usable": item.usable,
        "bound": item.bound,
        "wear": item.wear,
        "wearMax": item.wear_max,
        "petName": item.pet_name,
        "petLevel": item.pet_level,
        "petLife": item.pet_life,
        "salePrice": item.sale_price,
        "sellPrice": tooltip.as_ref().map_or(0, xlqy_core::item_hint::sell_price),
        "reqMet": tooltip.as_ref().is_none_or(|t| t.req_met),
        "hint": tooltip.as_ref().map(details::item_hint),
        "compare": if with_compare {
            details::equip_comparison(world, item, tooltip.as_ref())
        } else {
            Value::Null
        },
    })
}

fn project_equip(world: &ui::WorldSnapshot) -> Vec<Value> {
    details::equip_slots(&world.equip, |item| project_item(world, item))
}

fn project_bag(world: &ui::WorldSnapshot) -> Value {
    let mut items: Vec<&ui::ItemInstance> = world
        .bag
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    items.sort_by_key(|it| it.i);
    let cursor = world
        .cursor
        .as_ref()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| project_item(world, it));
    json!({
        "capacity": ui::BAG_SLOT_COUNT,
        "locked": world.item_locked,
        "cursor": cursor,
        "items": items.into_iter().map(|it| project_item_ext(world, it, true)).collect::<Vec<_>>(),
    })
}
