//! The target and what lies at hand.

use std::hash::Hash;

use bevy::prelude::Vec2;
use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::ui;

/// The target and what lies at hand.
pub(super) fn update_target(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let walker = input.walker;
    let hero_pos = input.hero_pos;
    let hx = input.hx;
    let hy = input.hy;
    let viewer_find_hide = walker.control.finding_hidden() || world.control.find_hide_seconds > 0;
    let target_fp = hash_of(|h| {
        viewer_find_hide.hash(h);
        let tid = model.locked_target_id.as_deref().or_else(|| {
            world
                .combat
                .as_ref()
                .map(|c| c.target_id.as_str())
                .filter(|s| !s.is_empty())
        });
        tid.hash(h);
        if let Some(id) = tid {
            if let Some(ent) = world.entities.iter().find(|e| e.id == id) {
                ent.name.hash(h);
                ent.level.hash(h);
                ent.hp.hash(h);
                ent.state.hash(h);
                ent.hidden.hash(h);
                ent.pet_species.hash(h);
                ent.transmog_skin.hash(h);
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.target_fp,
        target_fp,
        "target",
        || {
            project_locked_target(world, model.locked_target_id.as_deref(), viewer_find_hide)
                .unwrap_or(Value::Null)
        },
    );

    let interact_fp = hash_of(|h| {
        (hx / 16).hash(h);
        (hy / 16).hash(h);
        world.entities.len().hash(h);
        // Hash nearby interactive entities within 160px so loot/corpse/NPC buttons stay instant.
        for e in &world.entities {
            if (e.x as i32 - hx).abs() <= 160 && (e.y as i32 - hy).abs() <= 160 {
                e.id.hash(h);
                e.kind.hash(h);
                e.state.hash(h);
                e.resource_delay_seconds.hash(h);
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.interact_fp,
        interact_fp,
        "interact",
        || project_interactions(world, hero_pos),
    );
}

fn project_locked_target(
    world: &ui::WorldSnapshot,
    locked_id: Option<&str>,
    viewer_find_hide: bool,
) -> Option<Value> {
    let id = locked_id.or_else(|| {
        world
            .combat
            .as_ref()
            .map(|c| c.target_id.as_str())
            .filter(|s| !s.is_empty())
    })?;
    let ent = world.entities.iter().find(|e| e.id == id)?;
    if ent.state == 8
        || crate::corpse_peeling::is_dead_enemy(ent)
        || xlqy_core::entity_is_stealthed_from_viewer(world, ent, viewer_find_hide)
    {
        return None;
    }
    let hp_pct = if ent.hp_max > 0 {
        ((ent.hp.max(0) as f64 / ent.hp_max as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    };
    let subline = (ent.kind == "pet")
        .then(|| {
            xlqy_core::v3_ui::pet_transmog_target_subline(&ent.pet_species, &ent.transmog_skin)
        })
        .flatten()
        .unwrap_or_default();
    Some(json!({
        "id": ent.id,
        "name": ent.name,
        "level": ent.level,
        "hp": ent.hp,
        "hpMax": ent.hp_max,
        "hpPct": hp_pct,
        "kind": ent.kind,
        "boss": ent.boss_kind.is_boss(),
        "petSpecies": ent.pet_species,
        "transmogSkin": ent.transmog_skin,
        "subline": subline,
    }))
}

fn project_interactions(world: &ui::WorldSnapshot, hero_pos: Vec2) -> Value {
    let mut talk_list: Vec<(&ui::Entity, f32, &str)> = world
        .entities
        .iter()
        .filter_map(|e| {
            let dx = (e.x as f32 - hero_pos.x).abs();
            let dy = (e.y as f32 - hero_pos.y).abs();
            if dx > 480.0 || dy > 360.0 {
                return None;
            }
            let verb = crate::world_entity_interaction(world, e)?;
            if !matches!(verb, "talk" | "harvest" | "skin" | "open-treasure") {
                return None;
            }
            let dist = Vec2::new(e.x as f32, e.y as f32).distance(hero_pos);
            Some((e, dist, verb))
        })
        .collect();
    talk_list.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));

    let talk_json: Vec<Value> = talk_list
        .into_iter()
        .take(6)
        .map(|(e, _, verb)| {
            let label = match (verb, e.interaction) {
                ("harvest", ui::EntityInteraction::Dig) => "挖掘",
                ("harvest", _) => "采集",
                ("skin", _) => "剥取",
                ("open-treasure", _) => "开启",
                _ => "对话",
            };
            json!({
                "id": e.id,
                "name": e.name,
                "verb": verb,
                "label": label,
            })
        })
        .collect();

    let pickup = world
        .entities
        .iter()
        .filter(|e| {
            let dx = (e.x as f32 - hero_pos.x).abs();
            let dy = (e.y as f32 - hero_pos.y).abs();
            dx <= 420.0 && dy <= 320.0 && crate::entity_interaction(e) == Some("pickup")
        })
        .min_by(|a, b| {
            let da = Vec2::new(a.x as f32, a.y as f32).distance(hero_pos);
            let db = Vec2::new(b.x as f32, b.y as f32).distance(hero_pos);
            da.total_cmp(&db)
        })
        .map(|loot| {
            json!({
                "id": loot.id,
                "name": loot.name,
            })
        });

    json!({
        "talk": talk_json,
        "pickup": pickup,
    })
}
