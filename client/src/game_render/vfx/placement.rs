//! World placement and draw order of active skill stages.
//!
//! Source magic objects are inserted into the same `KmMapDraw::InsertObj`
//! list as actors and scene objects, compared by `KmQuad::Compare` on the
//! image quad placed at the image top-left `(m_X - cx, m_Y - cy)` on the
//! ground point, never at the lifted `Y - m_Z` (KmObj.cpp:49-74,
//! KmMapDraw.cpp:49-67).

use bevy::platform::collections::HashMap;

use xlqy_core::{RemoteMotionPoint, SkillVisualPlacement, SkillVisualPoint};

use crate::{ui, Skills, SourceQuad, Vfx, WorldDrawable, WorldDrawableKind};

/// Typed geometry of one exported skill stage (`w`/`h`, centre point,
/// direction layout and the source image quad). Read once from the build
/// export by `crate::game_render::skill_stage_geometry`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct StageGeometry {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub center_x: Option<f64>,
    pub center_y: Option<f64>,
    pub directions: Option<u64>,
    pub frames_per_direction: Option<u64>,
    /// Offsets from the centre point; `None` unless all four are integers.
    pub quad_offsets: Option<[[i64; 2]; 4]>,
}

/// Source `KmEffect` draw order relative to its owner (`KmObj.cpp:89, 158`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EffectOwnerLayer {
    pub owner: WorldDrawableKind,
    pub behind: bool,
}

/// One visible active stage: its index in `Vfx::machine.active()`, where it
/// is painted, its draw-order quad, and optional owner-attached `KmEffect` layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EffectPlacement {
    pub visual: usize,
    pub placement: SkillVisualPlacement,
    pub direction_dx: i32,
    pub direction_dy: i32,
    pub quad: SourceQuad,
    pub owner_layer: Option<EffectOwnerLayer>,
}

/// Resolve source `m_Owner`/`m_Victim` ids against the rendered actors,
/// returning `(ground_point, m_Z_lift)`.
pub(crate) fn actor_lookup_with_lift<'a>(
    world: &'a ui::WorldSnapshot,
    player: bevy::math::Vec2,
    player_lift: i32,
    positions: &'a [RemoteMotionPoint],
    entity_lifts: &'a [i32],
) -> impl Fn(&str) -> Option<(SkillVisualPoint, i32)> + 'a {
    let player_id = format!("entity/player/{}", world.char.name);
    let clamp = |value: f32| value.clamp(0.0, f32::from(u16::MAX)) as u16;
    move |id| {
        if id == player_id {
            Some((
                SkillVisualPoint {
                    x: clamp(player.x),
                    y: clamp(player.y),
                },
                player_lift,
            ))
        } else {
            let index = world.entities.iter().position(|entity| entity.id == id)?;
            let point = positions.get(index)?;
            let entity = &world.entities[index];
            let jump_lift = entity_lifts.get(index).copied().unwrap_or(0);
            let ground_y = point.y + jump_lift as f32;
            let mounted = matches!(entity.state, 4 | 5)
                || entity.sprite.as_ref().is_some_and(|sprite| {
                    sprite.frame_base.trim_start_matches('/').starts_with("mount/")
                });
            let lift = if jump_lift > 0 {
                jump_lift
            } else if mounted {
                60
            } else {
                0
            };
            Some((
                SkillVisualPoint {
                    x: clamp(point.x),
                    y: clamp(ground_y),
                },
                lift,
            ))
        }
    }
}

/// Resolve source `m_Owner`/`m_Victim` ids against the rendered actors.
#[cfg(test)]
pub(crate) fn actor_lookup<'a>(
    world: &'a ui::WorldSnapshot,
    player: bevy::math::Vec2,
    positions: &'a [RemoteMotionPoint],
) -> impl Fn(&str) -> Option<SkillVisualPoint> + 'a {
    let lookup = actor_lookup_with_lift(world, player, 0, positions, &[]);
    move |id| lookup(id).map(|(point, _)| point)
}

/// Source image quad (`quad_offsets` are stored relative to the centre
/// point, i.e. already shifted by the image top-left) at the ground point.
pub(crate) fn effect_quad(placement: SkillVisualPlacement, stage: &StageGeometry) -> SourceQuad {
    let mut quad = crate::source_quad_at(placement.x, placement.y);
    if let Some(offsets) = stage.quad_offsets {
        for (vertex, [dx, dy]) in quad.iter_mut().zip(offsets) {
            *vertex = [placement.x + dx as i32, placement.y + dy as i32];
        }
    }
    quad
}

fn owner_drawable_kind(world: &ui::WorldSnapshot, actor_id: &str) -> Option<WorldDrawableKind> {
    if actor_id == format!("entity/player/{}", world.char.name) {
        Some(WorldDrawableKind::Player)
    } else {
        world
            .entities
            .iter()
            .position(|entity| entity.id == actor_id)
            .map(WorldDrawableKind::Entity)
    }
}

pub(crate) fn effect_placements(
    world: &ui::WorldSnapshot,
    vfx: &Vfx,
    skills: &Skills,
    now_ms: u64,
    actor: impl Fn(&str) -> Option<(SkillVisualPoint, i32)>,
) -> Vec<EffectPlacement> {
    vfx.machine
        .active()
        .iter()
        .enumerate()
        .filter(|(_, visual)| visual.map_id == world.char.map && now_ms >= visual.started_at_ms)
        .map(|(index, visual)| {
            let stage_name = crate::skill_stage_name(visual.stage);
            let stage = &skills.m["presentations"][&visual.skill_id]["stages"][stage_name];
            let placement = visual.placement_with_lift_at(now_ms, &actor);
            let (direction_dx, direction_dy) =
                visual.direction_vector_at(|id| actor(id).map(|(point, _)| point));
            let owner_layer = visual.actor_effect_layer.as_ref().and_then(|layer| {
                owner_drawable_kind(world, &layer.owner_id).map(|owner| EffectOwnerLayer {
                    owner,
                    behind: layer.behind,
                })
            });
            EffectPlacement {
                visual: index,
                placement,
                direction_dx,
                direction_dy,
                quad: effect_quad(placement, &crate::game_render::skill_stage_geometry(stage)),
                owner_layer,
            }
        })
        .collect()
}

/// Insert effects into the shared painter order: `KmEffect` instances with an
/// on-canvas owner sit directly before (`m_Pos == 0`) or directly after
/// (`m_Pos == 1`) that owner (`KmObj.cpp:89, 158`); all other magic objects
/// follow `KmMapDraw::InsertObj` (`KmQuad::Compare`).
pub(crate) fn painter_slots_layered(
    ordered: Vec<WorldDrawable>,
    effects: impl IntoIterator<Item = (SourceQuad, Option<EffectOwnerLayer>)>,
) -> (HashMap<WorldDrawableKind, usize>, Vec<usize>) {
    let mut painted: Vec<(SourceQuad, Option<WorldDrawableKind>, Option<EffectOwnerLayer>, usize)> =
        ordered
            .into_iter()
            .map(|drawable| (drawable.quad, Some(drawable.kind), None, 0))
            .collect();
    let mut effect_count = 0;
    for (index, (quad, owner_layer)) in effects.into_iter().enumerate() {
        let position = owner_layer
            .and_then(|layer| {
                let owner_pos = painted
                    .iter()
                    .position(|(_, kind, _, _)| *kind == Some(layer.owner))?;
                if layer.behind {
                    Some(owner_pos)
                } else {
                    let mut after = owner_pos + 1;
                    while after < painted.len()
                        && painted[after].2.is_some_and(|existing| {
                            existing.owner == layer.owner && !existing.behind
                        })
                    {
                        after += 1;
                    }
                    Some(after)
                }
            })
            .unwrap_or_else(|| {
                painted
                    .iter()
                    .position(|(existing, _, _, _)| crate::source_quad_compare(existing, &quad) == 2)
                    .unwrap_or(painted.len())
            });
        painted.insert(position, (quad, None, owner_layer, index));
        effect_count += 1;
    }
    let mut world = HashMap::new();
    let mut effects = vec![0; effect_count];
    for (slot, (_, kind, _, effect)) in painted.into_iter().enumerate() {
        match kind {
            Some(kind) => {
                world.insert(kind, slot);
            }
            None => effects[effect] = slot,
        }
    }
    (world, effects)
}

#[cfg(test)]
pub(crate) fn painter_slots(
    ordered: Vec<WorldDrawable>,
    effects: impl IntoIterator<Item = SourceQuad>,
) -> (HashMap<WorldDrawableKind, usize>, Vec<usize>) {
    painter_slots_layered(ordered, effects.into_iter().map(|quad| (quad, None)))
}
