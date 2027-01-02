//! Walking, attacking, targets, mount and rest.

use bevy::prelude::Vec2;
use xlqy_movement::auto_target;
use xlqy_movement::stick::{should_reaim, stick_destination, StickAim, STICK_DEADZONE};

use super::{
    assistant::{assistant_blocked, assistant_saving, assistant_shown_running},
    Context, MobileCmd,
};
use crate::{map_commands, ui};

pub(super) fn snap_eight_way_direction(raw: Vec2) -> Vec2 {
    // Map thumb angle onto the 8 classic XLQY isometric movement directions:
    // E(1,0), SE(2,1), S(0,1), SW(-2,1), W(-1,0), NW(-2,-1), N(0,-1), NE(2,-1).
    // Using exact 2:1 diagonal slope matches `advance_source_ticks(speed*2, speed)`
    // so diagonal movement glides straight with zero zig-zag!
    let sector = (raw.y.atan2(raw.x) / std::f32::consts::FRAC_PI_4).round() as i32;
    match sector.rem_euclid(8) {
        0 => Vec2::new(1.0, 0.0),
        1 => Vec2::new(2.0, 1.0).normalize(),
        2 => Vec2::new(0.0, 1.0),
        3 => Vec2::new(-2.0, 1.0).normalize(),
        4 => Vec2::new(-1.0, 0.0),
        5 => Vec2::new(-2.0, -1.0).normalize(),
        6 => Vec2::new(0.0, -1.0),
        _ => Vec2::new(2.0, -1.0).normalize(),
    }
}

pub(super) fn resolve_mobile_attack_target<'a>(
    world: &'a ui::WorldSnapshot,
    locked: Option<&str>,
    hero_pos: Vec2,
) -> Option<&'a ui::Entity> {
    if let Some(target) = auto_target(world, locked, hero_pos)
        .entity()
        .filter(|e| crate::world_entity_interaction(world, e) == Some("attack"))
    {
        return Some(target);
    }
    world
        .entities
        .iter()
        .filter(|e| {
            e.state != 8
                && !crate::corpse_peeling::is_dead_enemy(e)
                && xlqy_movement::in_magic_window(e, hero_pos)
                && crate::world_entity_interaction(world, e) == Some("attack")
        })
        .min_by(|a, b| {
            let da = Vec2::new(a.x as f32, a.y as f32).distance(hero_pos);
            let db = Vec2::new(b.x as f32, b.y as f32).distance(hero_pos);
            da.total_cmp(&db)
        })
}

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let walker = &mut *context.walker;
    let grid = context.grid;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    let now_seconds = context.now_seconds;
    match cmd.verb.as_str() {
        "stick" => {
            let norm = Vec2::new(cmd.a as f32 / 1_000.0, cmd.b as f32 / 1_000.0);
            if !world.char.dead && norm.length() >= STICK_DEADZONE && walker.have_pos {
                let dir = snap_eight_way_direction(norm);
                let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
                let turned = state
                    .stick_aim
                    .as_ref()
                    .is_some_and(|prev| prev.direction.dot(dir) < 0.98);
                if turned || should_reaim(state.stick_aim.as_ref(), dir, walker.pos, now_ms) {
                    const EIGHT_WAY_REACH: f32 = 224.0;
                    let dest = if let Some(obstacles) = grid.obstacles.as_ref() {
                        stick_destination(
                            obstacles,
                            walker.pos,
                            dir,
                            EIGHT_WAY_REACH,
                            world.char.mount,
                        )
                    } else {
                        Some((walker.pos + dir * EIGHT_WAY_REACH).max(Vec2::ZERO))
                    };
                    if let Some(dest) = dest {
                        walker.pending = None;
                        walker.pending_target = None;
                        if turned && walker.run_active && walker.server_motion.is_none() {
                            // Instant 0ms 8-way direction change: end the old segment here
                            // instead of deferring 320px until the previous waypoint finishes!
                            crate::movement_sync::stop_for_action(walker);
                        }
                        crate::request_walk_path(walker, dest);
                        state.stick_aim = Some(StickAim {
                            direction: dir,
                            destination: dest,
                            aimed_ms: now_ms,
                        });
                    }
                }
                state.stick_was_active = true;
            }
        }
        "stick_stop" => {
            if state.stick_was_active {
                state.stick_was_active = false;
                state.stick_aim = None;
                if walker.moving || walker.run_active {
                    crate::movement_sync::stop_for_action(walker);
                }
            }
        }
        "walk_to" => {
            if !world.char.dead && cmd.a >= 0 && cmd.b >= 0 {
                ui_events.push(ui::UiEvent::MinimapWalk { x: cmd.a, y: cmd.b });
            }
        }
        "map_goto" | "minimap_size" => ui_events.extend(map_commands::events(&cmd)),
        "attack" => {
            if super::attack_cycle::execute(state, world, model, walker, actions) {
                return None;
            }
            if !world.char.dead {
                let hero_pos = if walker.have_pos {
                    walker.pos
                } else {
                    Vec2::new(world.char.x as f32, world.char.y as f32)
                };
                if let Some(entity) =
                    resolve_mobile_attack_target(world, model.locked_target_id.as_deref(), hero_pos)
                {
                    model.locked_target_id = Some(entity.id.clone());
                    crate::world_scene::publish_combat_object(world, entity, actions);
                    crate::interact_or_request_approach(
                        walker,
                        actions,
                        "attack",
                        &entity.id,
                        Vec2::new(entity.x as f32, entity.y as f32),
                    );
                } else {
                    let aim = hero_pos + walker.facing.normalize_or_zero() * 64.0;
                    crate::movement_sync::stop_for_action(walker);
                    actions.push_typed(xlqy_app::ClientCommand::ForcedAttack {
                        x: aim.x.clamp(0.0, f32::from(u16::MAX)) as u16,
                        y: aim.y.clamp(0.0, f32::from(u16::MAX)) as u16,
                    });
                }
            }
        }
        "cycle_target" => {
            let hero_pos = if walker.have_pos {
                walker.pos
            } else {
                Vec2::new(world.char.x as f32, world.char.y as f32)
            };
            let mut hostiles: Vec<(&ui::Entity, f32)> = world
                .entities
                .iter()
                .filter(|e| {
                    e.state != 8
                        && !crate::corpse_peeling::is_dead_enemy(e)
                        && crate::world_entity_interaction(world, e) == Some("attack")
                })
                .map(|e| {
                    let d = Vec2::new(e.x as f32, e.y as f32).distance(hero_pos);
                    (e, d)
                })
                .filter(|(_, d)| *d <= 640.0)
                .collect();
            hostiles.sort_by(|a, b| a.1.total_cmp(&b.1));
            if !hostiles.is_empty() {
                let cur = model
                    .locked_target_id
                    .as_deref()
                    .and_then(|id| hostiles.iter().position(|(e, _)| e.id == id));
                let next_idx = cur.map_or(0, |idx| (idx + 1) % hostiles.len());
                model.locked_target_id = Some(hostiles[next_idx].0.id.clone());
            }
        }
        "interact" => {
            if !world.char.dead {
                if let Some(ent) = world.entities.iter().find(|e| e.id == cmd.arg) {
                    model.locked_target_id = Some(ent.id.clone());
                    crate::world_click::use_entity(world, ent, walker, actions);
                }
            }
        }
        "jump" => {
            if !world.char.dead && walker.have_pos {
                crate::world_click::jump_ahead(walker, grid);
            }
        }
        "mount" => ui_events.push(ui::UiEvent::Mount),
        "autoplay" => {
            // The source's Ctrl+K: it runs the settings that were applied.
            // Only a start needs the saved settings; a stop never waits.
            if !assistant_shown_running() && (*context.apply_queued || assistant_saving()) {
                state.pending_autoplay_after_save = true;
            } else if let Some(reason) = assistant_blocked() {
                model.chat_notice = Some(reason);
            } else {
                ui_events.push(ui::UiEvent::Autoplay);
            }
        }
        "rest" => ui_events.push(ui::UiEvent::Rest),
        "revive" => ui_events.push(ui::UiEvent::Revive),
        _ => return Some(cmd),
    }
    None
}
