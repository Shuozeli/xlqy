//! Per-frame local owner movement in whole 40 ms source ticks: the ECS
//! system around `xlqy_movement::walk_step`.

use bevy::prelude::*;

use super::transport::{send, StoreWorld};
use super::{MapGrid, Walker};
use crate::runtime::inbox::FBS_WORLD;
use crate::{clock::RenderTimeline, movement_sync, Actions};

pub(crate) fn walk_system(
    timeline: Res<RenderTimeline>,
    mut walker: ResMut<Walker>,
    mut actions: ResMut<Actions>,
    grid: Res<MapGrid>,
) {
    // Alt+click: DoJump, then OnJump owns the hero until it lands.
    let (now, delta) = (timeline.now_seconds(), timeline.delta_seconds());
    // One source game tick clock for the hero and the MoveMap camera.
    super::route_ticks::advance_clock(&mut walker, delta);
    if super::jump::step(&mut walker, &grid, now, delta) {
        return;
    }
    if walker.pending.is_none() {
        walker.pending_unrouted = false;
    }
    // Source AI DoRun(m_Object) after the server refused a basic-attack
    // repeat that an open route can still approach.
    if let Some((target_id, target)) = super::attack_chase::refused_repeat_chase(&mut walker) {
        super::interact_or_request_approach(
            &mut walker,
            &mut actions,
            "attack",
            &target_id,
            target,
        );
    }
    // A corpse or resource that vanished (or was taken) while we walk to it
    // drops the pending action; the walk itself continues like source DoRun
    // after DeleteSpcObj clears m_Object.
    if let Some((action, argument, _)) = walker.pending.as_ref() {
        let valid = FBS_WORLD.lock().unwrap().as_ref().is_none_or(|world| {
            // UI actions can create a placeholder before the first placement.
            // Only a selected character's snapshot can establish target loss.
            world.char.name.is_empty()
                || crate::entity_interaction::pending_entity_action_valid(world, action, argument)
        });
        if !valid {
            walker.pending = None;
            walker.pending_target = None;
        }
    }
    let frame = xlqy_movement::StepFrame {
        now_ms: timeline.now.as_millis().try_into().unwrap_or(u64::MAX),
        delta_seconds: delta,
        speed: movement_sync::current_run_speed(),
    };
    let mut out = Vec::new();
    xlqy_movement::walk_step(&mut walker, frame, &*grid, &StoreWorld, &mut out);
    send(out, |action, argument, index| actions.push(action, argument, index));
    if walker.route_unreachable {
        let mut world = FBS_WORLD.lock().unwrap();
        report_unreachable_route(&mut walker, frame.now_ms, world.as_mut());
    }
}

/// Source `DoRun` stands silently when `FindPath` finds no way through the
/// map's walls. The chat says why instead, at most once
/// per `xlqy_movement::UNREACHABLE_NOTICE_MS` (the rule the touch client
/// shares). Returns whether a line was pushed.
pub(crate) fn report_unreachable_route(
    walker: &mut xlqy_movement::Walker,
    now_ms: u64,
    world: Option<&mut xlqy_core::WorldSnapshot>,
) -> bool {
    if !xlqy_movement::take_route_unreachable(walker, now_ms) {
        return false;
    }
    let Some(world) = world else {
        return false;
    };
    xlqy_core::action_feedback::push_line_of(
        world,
        xlqy_core::SystemLineKind::Refusal,
        xlqy_core::tr!("无法到达目标位置").to_owned(),
    );
    true
}
