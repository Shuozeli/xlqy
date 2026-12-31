//! The minimap.

use crate::view_json::with;
use std::hash::Hash;

use bevy::prelude::Vec2;
use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, Delta},
    Input,
};
use crate::{map_commands, ui, MapGrid};

/// The minimap.
pub(super) fn update_minimap(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let now_ms = input.now_ms;
    let world = input.world;
    let model = input.model;
    let grid = input.grid;
    let loc = input.loc;
    let hero_pos = input.hero_pos;
    let hx = input.hx;
    let hy = input.hy;
    // Minimap: cache static NPCs/portals per map+quest count, throttle radar dots to 4 Hz.
    let minimap_static_fp = hash_of(|h| {
        world.char.map.hash(h);
        grid.loaded_for.hash(h);
        grid.npc_placements.len().hash(h);
        world.portals.len().hash(h);
        world.quests.len().hash(h);
    });
    let places_changed =
        cache.minimap_static_fp != minimap_static_fp || !cache.full.contains_key("minimap");
    if places_changed || now_ms.saturating_sub(cache.minimap_dots_ms) >= 250 {
        cache.minimap_static_fp = minimap_static_fp;
        cache.minimap_dots_ms = now_ms;
        let dots = build_minimap_dots(world, hero_pos);
        if dots != cache.minimap_dots {
            cache.minimap_dots = dots;
            cache.minimap_dots_seq = cache.minimap_dots_seq.wrapping_add(1);
        }
    }

    let minimap_fp = hash_of(|h| {
        cache.minimap_static_fp.hash(h);
        cache.minimap_dots_seq.hash(h);
        (hx / 4).hash(h);
        (hy / 4).hash(h);
        loc.search.map(|(x, y)| (x as i32, y as i32)).hash(h);
        model.minimap_state.hash(h);
    });
    if cache.minimap_fp != minimap_fp {
        cache.minimap_fp = minimap_fp;
        // What moves. The places (杭州城: 346 NPCs, 20 KB) go out once per map:
        // the UI keeps the ones it has when a delta leaves them out.
        let mut minimap = json!({
            "heroX": hero_pos.x,
            "heroY": hero_pos.y,
            "dest": loc.search.map(|(x, y)| json!([x, y])),
            "dots": cache.minimap_dots,
            "state": model.minimap_state,
        });
        if places_changed {
            let portals: Vec<Value> = world
                .portals
                .iter()
                .map(|p| json!({ "x": p.x, "y": p.y, "to": p.to }))
                .collect();
            let picture = if grid.loaded_for == world.char.map {
                grid.img.as_str()
            } else {
                ""
            };
            minimap = with(
                minimap,
                json!({
                    "map": world.char.map,
                    "imgUri": picture,
                    "worldW": grid.world_w,
                    "worldH": grid.world_h,
                    "npcs": build_minimap_npcs(world, grid),
                    "portals": portals,
                    "worldMap": map_commands::world_map(&world.char.map),
                }),
            );
            cache.full.insert("minimap".into(), minimap.clone());
        } else if let (Some(Value::Object(full)), Value::Object(moved)) =
            (cache.full.get_mut("minimap"), &minimap)
        {
            full.extend(
                moved
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        }
        delta.insert("minimap".into(), minimap);
    }
}

fn build_minimap_dots(world: &ui::WorldSnapshot, hero_pos: Vec2) -> Vec<Value> {
    world
        .entities
        .iter()
        .filter(|e| {
            if e.state == 8 || crate::corpse_peeling::is_dead_enemy(e) {
                return false;
            }
            if e.kind == "player" && world.team.members.iter().any(|m| m.name == e.name) {
                return true;
            }
            (e.x as f32 - hero_pos.x).abs() <= 640.0 && (e.y as f32 - hero_pos.y).abs() <= 640.0
        })
        .take(64)
        .filter_map(|e| {
            let kind = if e.kind == "player" {
                if world.team.members.iter().any(|m| m.name == e.name) {
                    "teammate"
                } else if !e.hidden {
                    "player"
                } else {
                    return None;
                }
            } else {
                match e.interaction {
                    ui::EntityInteraction::Talk => "npc",
                    ui::EntityInteraction::PassiveAttack => "passive",
                    ui::EntityInteraction::ActiveAttack => {
                        if e.boss_kind.is_boss() {
                            "boss"
                        } else {
                            "monster"
                        }
                    }
                    _ => return None,
                }
            };
            Some(json!({ "x": e.x, "y": e.y, "kind": kind }))
        })
        .collect()
}

/// The map search list: the source `KmSearchNpc::ShowSearch` rows shared with
/// the desktop (friendly NPCs only, one row per name). Every placement
/// (monsters, repeats) was 452 rows in 杭州城 and froze the sheet for ~15 s.
pub(crate) fn build_minimap_npcs(world: &ui::WorldSnapshot, grid: &MapGrid) -> Vec<Value> {
    xlqy_core::project_npc_search(&ui::UiModel::default(), &grid.npc_placements)
        .rows
        .into_iter()
        .map(|row| {
            let has_task =
                crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &row.name).is_some();
            json!({ "name": row.name, "x": row.x, "y": row.y, "hasTask": has_task })
        })
        .collect()
}
