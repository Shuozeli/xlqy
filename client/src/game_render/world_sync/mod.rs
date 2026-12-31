//! Per-frame projection of the typed world into Bevy world visuals.
//!
//! The authoritative snapshot is read in place under its lock (never cloned
//! per frame); remote motion projection adjusts only the pose fields it
//! owns and restores them afterwards. Scene objects come from a persistent
//! spatial index, so only the on-screen neighbourhood is ordered and drawn.

mod scene_index;
#[cfg(test)]
mod scene_index_tests;
mod unseen;
#[cfg(test)]
mod unseen_tests;

pub use scene_index::SceneObjectIndex;
pub(crate) use scene_index::{object_bounds, WorldRect};
pub(super) use unseen::track_unseen_world;

use bevy::prelude::*;

use super::{actors, input, map, selection_highlight, vfx, WorldVisualRegistry};
use crate::{movement_sync::WorldView, MapGrid, WorldDrawable, WorldDrawableKind};

/// The view rectangle a scene object must intersect to join painter order
/// (`KmObj::Draw` inserts only objects passing `IsInCanvas`); 画面缩放 widens
/// it to the zoomed view.
fn canvas(view: WorldView, camera: Vec2) -> WorldRect {
    view.rect(camera)
}

fn in_canvas(view: WorldRect, rect: WorldRect) -> bool {
    rect.0 < view.2 && rect.2 > view.0 && rect.1 < view.3 && rect.3 > view.1
}

/// Scene objects in painter order input: on-canvas, ascending map index.
pub(crate) fn canvas_scene_objects(
    grid: &MapGrid,
    index: &SceneObjectIndex,
    (camera, view): (Vec2, WorldView),
) -> Vec<usize> {
    let view = canvas(view, camera);
    index
        .scene_near(view)
        .into_iter()
        .filter(|&object| {
            grid.obj_scene
                .get(object)
                .is_some_and(|object| in_canvas(view, object_bounds(object)))
        })
        .collect()
}

/// Remote-motion pose fields `RemotePresentation::project` may rewrite.
type Pose = (i64, u8, i64);

fn authoritative_poses(entities: &[crate::ui::Entity]) -> Vec<Pose> {
    entities
        .iter()
        .map(|entity| (entity.direction, entity.appearance_action, entity.state))
        .collect()
}

/// Put back the poses the projection adjusted.
fn restore_poses(entities: &mut [crate::ui::Entity], poses: Vec<Pose>) {
    for (entity, (direction, appearance_action, state)) in entities.iter_mut().zip(poses) {
        entity.direction = direction;
        entity.appearance_action = appearance_action;
        entity.state = state;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_world_visuals(
    mut commands: Commands,
    assets: Res<AssetServer>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    walker: Res<crate::Walker>,
    grid: Res<MapGrid>,
    mut motions: ResMut<crate::RemoteMotions>,
    timeline: Res<crate::clock::RenderTimeline>,
    (vfx, click_marker, mut map_animation, mut scene_index): (
        Res<crate::Vfx>,
        Res<vfx::ClickMarker>,
        ResMut<map::MapObjectAnimation>,
        ResMut<SceneObjectIndex>,
    ),
    skills: Res<crate::Skills>,
    mut preparation: ResMut<crate::preparation_lifecycle::CastPreparation>,
    overlay_debug: Res<crate::ActorOverlayDebug>,
    mut combat: ResMut<crate::Combat>,
    (ui_model, screen_runtime, mut titles): (
        Res<crate::ui::UiRes>,
        Res<super::selection_highlight::SelectionSource>,
        ResMut<crate::overhead_titles::OverheadTitles>,
    ),
    vending_sign_hover: Res<input::VendingSignHover>,
    (mut registry, mut halo_shader, mut halo_materials): (
        ResMut<WorldVisualRegistry>,
        Option<ResMut<vfx::halo_shader::VfxHaloShaderState>>,
        Option<ResMut<Assets<vfx::halo_shader::VfxHaloMaterial>>>,
    ),
    skin: Res<crate::game_ui::skin::UiSkin>,
) {
    registry.begin();
    let Ok(window) = windows.single() else { return };
    let mut guard = crate::FBS_WORLD.lock().unwrap();
    let Some(world) = guard.as_mut().filter(|world| !world.char.name.is_empty()) else {
        drop(guard);
        crate::runtime::asset_loading::set_viewport_map_ready(false);
        registry.finish(&mut commands);
        return;
    };
    scene_index.refresh(&grid);
    // World sprites are placed at `(world - camera) * scale`: the zoom folds in.
    let plane_scale = crate::game_ui::root::logical_scale(window.width(), window.height());
    let scale = walker.view.world_scale(plane_scale);
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let poses = authoritative_poses(&world.entities);
    let positions = motions
        .0
        .project(&world.char.map, &mut world.entities, now_ms);
    let entity_lifts = world
        .entities
        .iter()
        .map(|entity| motions.0.jump_lift(&entity.id, now_ms))
        .collect::<Vec<_>>();
    let render_pos = walker.display_pos();
    let render_camera = walker.display_camera();
    let mut drawables = canvas_scene_objects(&grid, &scene_index, (render_camera, walker.view))
        .into_iter()
        .map(|index| {
            let object = &grid.obj_scene[index];
            WorldDrawable {
                quad: crate::scene_object_quad(object)
                    .unwrap_or_else(|| crate::source_quad_at(object.x, object.y)),
                kind: WorldDrawableKind::Object(index),
            }
        })
        .collect::<Vec<_>>();
    // Actors and portals use the source's +/-160x120 rectangle.
    // Jumping actors sort on their ground point (`m_Y`), not their lifted
    // draw point (`m_Y - m_Z`, KmObj.cpp:49-74).
    let view = canvas(walker.view, render_camera);
    let actor_rect = |x: f32, y: f32| (x - 160.0, y - 120.0, x + 160.0, y + 120.0);
    drawables.extend(
        positions
            .iter()
            .zip(entity_lifts.iter())
            .enumerate()
            .filter(|(_, (point, &lift))| {
                in_canvas(view, actor_rect(point.x, point.y + lift as f32))
            })
            .map(|(index, (point, &lift))| WorldDrawable {
                quad: crate::source_quad_at(point.x as i32, (point.y + lift as f32) as i32),
                kind: WorldDrawableKind::Entity(index),
            }),
    );
    drawables.extend(
        world
            .portals
            .iter()
            .enumerate()
            .filter(|(_, portal)| in_canvas(view, actor_rect(portal.x as f32, portal.y as f32)))
            .map(|(index, portal)| WorldDrawable {
                quad: crate::source_quad_at(portal.x as i32, portal.y as i32),
                kind: WorldDrawableKind::Portal(index),
            }),
    );
    drawables.push(WorldDrawable {
        quad: crate::source_quad_at(render_pos.x as i32, render_pos.y as i32),
        kind: WorldDrawableKind::Player,
    });
    let ordered = crate::source_painter_order(drawables);
    let player_mounted = world.char.mount
        || world.char.sprite.as_ref().is_some_and(|sprite| {
            sprite.frame_base.trim_start_matches('/').starts_with("mount/")
        });
    let player_lift = walker
        .jump
        .map_or(if player_mounted { 60 } else { 0 }, |jump| jump.flight.z());
    // Source magic objects share KmMapDraw's actor/scene order.
    let effect_placements = vfx::effect_placements(
        world,
        &vfx,
        &skills,
        now_ms,
        vfx::actor_lookup_with_lift(world, render_pos, player_lift, &positions, &entity_lifts),
    );
    let (order, effect_slots) = vfx::painter_slots_layered(
        ordered,
        effect_placements
            .iter()
            .map(|effect| (effect.quad, effect.owner_layer)),
    );
    let depth = |kind| order.get(&kind).copied().unwrap_or_default() as f32 * 0.01;
    // Off-canvas objects keep depth 0, as before: only ordered kinds move.
    let mut scene_depths = vec![0.0; grid.obj_scene.len()];
    for (kind, _) in order.iter() {
        if let WorldDrawableKind::Object(index) = *kind {
            if let Some(slot) = scene_depths.get_mut(index) {
                *slot = depth(*kind);
            }
        }
    }
    let entity_depths = (0..world.entities.len())
        .map(|index| depth(WorldDrawableKind::Entity(index)))
        .collect::<Vec<_>>();
    let portal_depths = (0..world.portals.len())
        .map(|index| depth(WorldDrawableKind::Portal(index)))
        .collect::<Vec<_>>();
    let player_depth = depth(WorldDrawableKind::Player);
    map::spawn(
        &mut commands,
        &assets,
        &grid,
        (render_camera, scale, walker.view),
        &scene_depths,
        &scene_index,
        &mut registry,
        &mut map_animation,
    );
    let map_frame_pending = !world.char.map.is_empty()
        && grid.loaded_for != world.char.map
        && crate::package_assets::map_file(&world.char.map).is_some();
    if grid.loaded_for != world.char.map {
        crate::runtime::asset_loading::set_viewport_map_ready(false);
    }
    map::warm_portal_destinations(&grid.loaded_for, walker.pos, &world.portals);
    if !map_frame_pending {
        actors::spawn(
            &mut commands,
            &assets,
            world,
            &walker,
            &positions,
            &entity_lifts,
            screen_runtime.selected_object.as_deref(),
            scale,
            timeline.now_seconds(),
            now_ms,
            &mut preparation,
            &entity_depths,
            &portal_depths,
            player_depth,
            &overlay_debug,
            &mut combat,
            &ui_model.0.system_options,
            ui_model.0.assistant.config.show_life,
            &vending_sign_hover,
            &mut registry,
            &skin.font,
        );
        std::mem::swap(&mut titles.anchors, &mut registry.overhead_titles);
    }
    let target_ring_point = vfx::click_marker::locked_target_ground_position(
        world,
        &positions,
        &entity_lifts,
        ui_model.0.locked_target_id.as_deref(),
    );
    restore_poses(&mut world.entities, poses);
    drop(guard);
    selection_highlight::queue(&mut commands);
    vfx::spawn_active(
        &mut commands,
        &assets,
        &vfx,
        &skills,
        render_camera,
        scale,
        now_ms,
        &effect_placements,
        &effect_slots,
        &mut registry,
        halo_shader.as_deref_mut(),
        halo_materials.as_deref_mut(),
    );
    vfx::click_marker::draw_target_ring(
        &mut commands,
        &assets,
        target_ring_point,
        render_camera,
        scale,
        now_ms,
        &mut registry,
    );
    vfx::click_marker::draw(
        &mut commands,
        &assets,
        &click_marker,
        render_camera,
        scale,
        now_ms,
        &mut registry,
    );
    registry.finish(&mut commands);
}
