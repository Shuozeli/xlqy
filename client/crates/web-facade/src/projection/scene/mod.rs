//! The touch renderer's scene (facade API v2): the hero where the local
//! movement rules put it, visible entities with their sprite sheets and
//! geometry, portals, effect cues and HUD lists; plus the current map's
//! typed frame and obstacle bits. Every decision (positions, facing, sheet
//! keys, mounts) is made here in Rust; the page only draws.

mod entities;
mod equipment;
pub(super) mod hud;
mod map;
mod model;
mod player;
mod sprite;

pub use map::{project_map_grid, project_map_resource};
pub use model::{
    SceneBuffView, SceneEntityView, SceneFxView, SceneInlayRowView, SceneInlayView,
    SceneMapGridView, SceneMapObjectView, SceneMapResourceView, ScenePlayerView, ScenePortalView,
    SceneQuickItemView, SceneRecycleView, SceneRefineView, SceneSkillView, SceneUpgradeView,
    SceneView,
};

use crate::WebClient;

fn clamp_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn clamp_u32(value: i64) -> u32 {
    value.clamp(0, i64::from(u32::MAX)) as u32
}

/// The in-world scene; `None` outside the world.
pub fn project_scene(client: &WebClient) -> Option<SceneView> {
    let world = client.world()?;
    let names = client.display_names();
    Some(SceneView {
        player: player::player(client, world),
        entities: entities::entities(client, world),
        portals: entities::portals(client, world),
        skills: hud::skills(client, world),
        quick_skills: world.quick_skill_ids.to_vec(),
        quick_items: hud::quick_items(client, world),
        buffs: hud::buffs(client, world),
        fx: hud::fx(client),
        craft: super::items::slots(&world.craft, world, names),
        inlay: equipment::inlay(world, names),
        recycle: equipment::recycle(world),
        refine: equipment::refine(world, names),
        upgrade: equipment::upgrade(world, names),
    })
}

#[cfg(test)]
mod tests;
