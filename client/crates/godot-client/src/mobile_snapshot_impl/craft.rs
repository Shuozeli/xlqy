//! Making items, the workshop and recycling.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    text::strip_color_tags,
    Input,
};
use crate::{craft_projection, details_projection::hash_items, ui};

/// Making items, the workshop and recycling.
pub(super) fn update_craft(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let world_rev = input.world_rev;
    let active_sheet = input.active_sheet;
    let world = input.world;
    let model = input.model;
    // Craft (375 recipes — only recomputed when skills, craft selection, or bag items change!)
    let craft_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.live_pts.hash(h);
        model.craft_operation.hash(h);
        model.craft_recipe.hash(h);
        world.craft_recipes.len().hash(h);
        for s in &world.skills {
            s.skill_id.hash(h);
            s.level.hash(h);
        }
        hash_items(h, &world.bag);
        hash_items(h, &world.craft);
        craft_projection::hash_state(model, world, h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.craft_fp,
        craft_fp,
        "craft",
        || craft_projection::project_craft(model, world),
    );

    // Workshop & Recycle
    let workshop_fp = hash_of(|h| {
        world.equipment_upgrade.open.hash(h);
        xlqy_core::equipment_workshop::at_smith(world).hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.workshop_fp,
        workshop_fp,
        "workshop",
        || project_workshop(world),
    );

    let recycle_fp = hash_of(|h| {
        let open = xlqy_core::equipment_recycle::view(&world.equipment_recycle).is_some();
        open.hash(h);
        hash_items(h, &world.bag);
        if open || active_sheet == "craft" {
            world_rev.hash(h);
            ui_rev.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.recycle_fp,
        recycle_fp,
        "recycle",
        || project_recycle(world).unwrap_or(Value::Null),
    );
}

/// 欧冶子's window on the server. The work itself is done on the page of
/// `v3_pages`, which needs no smith.
fn project_workshop(world: &ui::WorldSnapshot) -> Value {
    json!({
        "open": world.equipment_upgrade.open,
        "atSmith": xlqy_core::equipment_workshop::at_smith(world),
    })
}

fn project_recycle(world: &ui::WorldSnapshot) -> Option<Value> {
    let rv = xlqy_core::equipment_recycle::view(&world.equipment_recycle)?;
    Some(json!({
        "classMask": rv.class_mask,
        "counts": rv.counts,
        "decomposeItems": rv.decompose_items,
        "previewItems": rv.preview_items,
        "previewGold": rv.preview_gold,
        "previewNumen": rv.preview_numen,
        "canRecycle": rv.can_recycle,
        "canDecompose": rv.can_decompose,
        "caps": [
            [xlqy_core::tr!("强化宝石"), rv.enhance_today, rv.enhance_cap],
            [xlqy_core::tr!("随机属性宝石"), rv.inlay_today, rv.inlay_cap],
        ],
        "auto": {
            "enabled": rv.auto.enabled,
            "maxLevel": rv.auto.max_level,
            "classMask": rv.auto.class_mask,
        },
        "rewards": xlqy_core::equipment_recycle::class_rewards(),
        "message": strip_color_tags(&rv.message),
    }))
}
