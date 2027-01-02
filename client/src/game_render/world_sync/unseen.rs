//! The world projection's bookkeeping while the window is minimised and no
//! visual is built (`runtime::window_idle`): the same event queues are
//! drained and the same clocks advance, so a restored window shows the
//! present, not a replay of what happened meanwhile.

use bevy::prelude::*;

use super::{authoritative_poses, restore_poses};
use crate::game_render::{hurt_numbers::HurtNumbers, WorldVisualRegistry};
use crate::runtime::inbox;

/// Stands in for `sync_world_visuals` when nothing is drawn.
pub(in crate::game_render) fn track_unseen_world(
    mut motions: ResMut<crate::RemoteMotions>,
    timeline: Res<crate::clock::RenderTimeline>,
    mut combat: ResMut<HurtNumbers>,
    mut registry: ResMut<WorldVisualRegistry>,
) {
    // One-shot actor clips and damage numbers nobody sees.
    inbox::COMBAT_OUTCOME_INBOX.lock().unwrap().clear();
    inbox::REMOTE_CAST_ACTION_INBOX.lock().unwrap().clear();
    inbox::take_npc_deaths();
    inbox::take_critical_hits();
    combat.0.forget_observed();
    let mut guard = inbox::FBS_WORLD.lock().unwrap();
    let Some(world) = guard.as_mut().filter(|world| !world.char.name.is_empty()) else {
        return;
    };
    let seconds = timeline.now_seconds();
    let now_ms = (seconds * 1_000.0).round().max(0.0) as u64;
    // Samples every remote track and drops those of actors that left.
    let poses = authoritative_poses(&world.entities);
    motions
        .0
        .project(&world.char.map, &mut world.entities, now_ms);
    restore_poses(&mut world.entities, poses);
    registry.track_unseen_actors(world, seconds, now_ms);
}
