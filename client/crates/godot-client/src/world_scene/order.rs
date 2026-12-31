//! What stands in front of what.

use glam::Vec2;
use xlqy_core::SkillVisualPoint;

use super::{effect::ActiveVfxDraw, scene_object::scene_object_rect, Frame, MARGIN};
use crate::{
    map_view::ViewGeometry,
    ui,
    world_overlays::{
        effect_quad, layer_effects_into_order, scene_object_quad, source_painter_order,
        source_quad_at, CorpsePresentation, DrawableKind, EffectOwnerLayer, OrderedItem,
        SourceQuad, WorldDrawable,
    },
};

/// Everything that stands in the world, in the order of `KmMapDraw::InsertObj`
/// (`KmQuad::Compare`), with the effects layered in.
pub(super) fn painter_order(frame: &mut Frame) -> (Vec<OrderedItem>, Vec<ActiveVfxDraw>) {
    let world = frame.world;
    let model = frame.model;
    let walker = frame.walker;
    let grid = frame.grid;
    let remote_positions = frame.remote_positions;
    let remote_poses = frame.remote_poses;
    let remote_lifts = frame.remote_lifts;
    let now_ms = frame.now_ms;
    let ViewGeometry {
        half_w,
        half_h,
        cam,
        ..
    } = frame.view;
    let hero_pos = frame.hero_pos;
    let render_state = &mut *frame.render_state;
    let remote_corpse_fade = &mut frame.remote_corpse_fade;
    let remote_phase_ms = &mut frame.remote_phase_ms;
    let view_min_x = cam.x - half_w - MARGIN;
    let view_max_x = cam.x + half_w + MARGIN;
    let view_min_y = cam.y - half_h - MARGIN;
    let view_max_y = cam.y + half_h + MARGIN;
    let local_actor_id = format!("entity/player/{}", world.char.name);
    let hide_nearby_players = model.system_options[ui::SystemOption::HideNearbyPlayers.index()];
    let mut drawables: Vec<WorldDrawable> = Vec::with_capacity(128);
    for (idx, obj) in grid.obj_scene.iter().enumerate() {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        drawables.push(WorldDrawable {
            quad: scene_object_quad(obj).unwrap_or_else(|| source_quad_at(obj.x, obj.y)),
            kind: DrawableKind::SceneObj(idx),
        });
    }

    // Pre-evaluate remote state clock & corpse fade for every entity so off-screen
    // transitions remain smooth and `CorpsePresentation::Removed` skips drawing.
    for (idx, ent) in world.entities.iter().enumerate() {
        let (_, _, st) = remote_poses.get(idx).copied().unwrap_or((
            ent.direction,
            ent.appearance_action,
            ent.state,
        ));
        let phase = render_state.state_clock.phase_ms(&ent.id, st, now_ms);
        let fade = render_state.corpse_fade.observe(
            &ent.id,
            st,
            ent.sprite.as_ref().is_some_and(|s| s.corpse_fades),
            now_ms,
        );
        remote_phase_ms.push(phase);
        remote_corpse_fade.push(fade);

        if fade == CorpsePresentation::Removed {
            continue;
        }
        if ent.kind == "player" && hide_nearby_players {
            continue;
        }
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        if pos.x < view_min_x || pos.x > view_max_x || pos.y < view_min_y || pos.y > view_max_y {
            continue;
        }
        let ground_y = pos.y as i32 + remote_lifts.get(idx).copied().unwrap_or(0);
        drawables.push(WorldDrawable {
            quad: source_quad_at(pos.x as i32, ground_y),
            kind: DrawableKind::RemoteActor(idx),
        });
    }

    for (idx, portal) in world.portals.iter().enumerate() {
        if (portal.x as f32) >= view_min_x
            && (portal.x as f32) <= view_max_x
            && (portal.y as f32) >= view_min_y
            && (portal.y as f32) <= view_max_y
        {
            drawables.push(WorldDrawable {
                quad: source_quad_at(portal.x as i32, portal.y as i32),
                kind: DrawableKind::Portal(idx),
            });
        }
    }
    drawables.push(WorldDrawable {
        quad: source_quad_at(hero_pos.x as i32, hero_pos.y as i32),
        kind: DrawableKind::LocalPlayer,
    });

    let ordered_world = source_painter_order(drawables);

    // Compute active VFX placements & interleave via `layer_effects_into_order`
    let local_mounted_flag = world.char.mount
        || world
            .char
            .sprite
            .as_ref()
            .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/"));
    let local_vfx_lift = walker
        .jump
        .as_ref()
        .map_or(if local_mounted_flag { 60 } else { 0 }, |j| j.flight.z());

    let actor_lookup = |id: &str| -> Option<(SkillVisualPoint, i32)> {
        let clamp = |v: f32| v.clamp(0.0, f32::from(u16::MAX)) as u16;
        if id == local_actor_id {
            Some((
                SkillVisualPoint {
                    x: clamp(hero_pos.x),
                    y: clamp(hero_pos.y),
                },
                local_vfx_lift,
            ))
        } else {
            let idx = world.entities.iter().position(|e| e.id == id)?;
            let pos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| {
                    Vec2::new(world.entities[idx].x as f32, world.entities[idx].y as f32)
                });
            let ent = &world.entities[idx];
            let (_, _, st) = remote_poses.get(idx).copied().unwrap_or((
                ent.direction,
                ent.appearance_action,
                ent.state,
            ));
            let j_lift = remote_lifts.get(idx).copied().unwrap_or(0);
            let ground_y = pos.y + j_lift as f32;
            let mounted = matches!(st, 4 | 5)
                || ent
                    .sprite
                    .as_ref()
                    .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/"));
            let lift = if j_lift > 0 {
                j_lift
            } else if mounted {
                60
            } else {
                0
            };
            Some((
                SkillVisualPoint {
                    x: clamp(pos.x),
                    y: clamp(ground_y),
                },
                lift,
            ))
        }
    };

    let mut active_vfx_draws: Vec<ActiveVfxDraw> = Vec::new();
    let mut vfx_order_inputs: Vec<(SourceQuad, Option<EffectOwnerLayer>)> = Vec::new();
    for (v_idx, visual) in render_state.vfx_machine.active().iter().enumerate() {
        if visual.map_id != world.char.map || now_ms < visual.started_at_ms {
            continue;
        }
        let placement = visual.placement_with_lift_at(now_ms, &actor_lookup);
        let fx = placement.x as f32;
        let fy = placement.y as f32;
        if fx < view_min_x || fx > view_max_x || fy < view_min_y || fy > view_max_y {
            continue;
        }
        let (direction_dx, direction_dy) =
            visual.direction_vector_at(|id| actor_lookup(id).map(|(pt, _)| pt));
        let owner_layer = visual.actor_effect_layer.as_ref().and_then(|layer| {
            let owner = if layer.owner_id == local_actor_id {
                Some(DrawableKind::LocalPlayer)
            } else {
                world
                    .entities
                    .iter()
                    .position(|e| e.id == layer.owner_id)
                    .map(DrawableKind::RemoteActor)
            }?;
            Some(EffectOwnerLayer {
                owner,
                behind: layer.behind,
            })
        });
        vfx_order_inputs.push((
            effect_quad(placement, render_state.stage_art(visual)),
            owner_layer,
        ));
        active_vfx_draws.push(ActiveVfxDraw {
            visual_idx: v_idx,
            placement,
            direction_dx,
            direction_dy,
        });
    }
    (
        layer_effects_into_order(ordered_world, vfx_order_inputs),
        active_vfx_draws,
    )
}
