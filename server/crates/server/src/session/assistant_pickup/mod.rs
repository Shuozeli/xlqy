use crate::{
    assistant::{self, ActivityKind, Intent},
    world::{SessionVisibility, World},
};
use xlqy3_shared::models::{EntityState, PlayerState, S2cMsg};

#[cfg(test)]
mod seen_tests;
#[cfg(test)]
mod sight_tests;

/// What the player's assistant decides on: only what its connection has.
pub(super) fn observe(
    player: &PlayerState,
    world: &World,
    visibility: &SessionVisibility,
) -> assistant::WorldObservation {
    assistant::observe_world(player, world, Some(visibility))
}

pub(super) fn reject_plan(
    world: &mut World,
    player: &PlayerState,
    visibility: &mut SessionVisibility,
    intent: &Intent,
    error: &str,
) -> Option<S2cMsg> {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        activity,
        target_entity_id,
        ..
    } = intent
    else {
        return None;
    };
    let runtime = world.assistant_runtimes.get_mut(&player.name)?;
    if runtime.run_id != *run_id
        || runtime.revision != *revision
        || runtime.pending_navigation_id != Some(*navigation_id)
    {
        return None;
    }
    let remove_locally = *activity == ActivityKind::Pickup
        && runtime.target.as_ref().is_some_and(|target| {
            target.activity == ActivityKind::Pickup && target.entity_id == *target_entity_id
        })
        && matches!(error, "navigation-unreachable" | "movement-disabled")
        && !matches!(
            player.entity_state,
            EntityState::Run | EntityState::MountedRun
        );
    runtime.navigation_rejected(*navigation_id);
    remove_locally
        .then(|| visibility.suppress_floor_item(&player.map, target_entity_id))
        .flatten()
}
