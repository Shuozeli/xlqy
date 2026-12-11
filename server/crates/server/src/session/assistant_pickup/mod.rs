use crate::{
    assistant::{self, ActivityKind, Intent, TargetCapability},
    world::{SessionVisibility, World},
};
use xlqy3_shared::models::{EntityState, PlayerState, S2cMsg};

pub(super) fn observe(
    player: &PlayerState,
    world: &World,
    visibility: &SessionVisibility,
) -> assistant::WorldObservation {
    let mut observed = assistant::observe_world_visible(player, world, visibility);
    let mut floor = std::collections::HashMap::new();
    observed.targets.retain(|target| {
        if target.capability == TargetCapability::PickupItem {
            floor
                .entry(target.entity_id.clone())
                .or_insert_with(|| target.clone());
            false
        } else {
            visibility.source_npc_visible(&player.location.map, &target.entity_id)
        }
    });
    // Reintroduced items append to this connection's list, even if their
    // authoritative world node is older than another visible item.
    observed.targets.extend(
        visibility
            .source_floor_items(&player.location.map)
            .iter()
            .filter_map(|item| floor.remove(&item.id)),
    );
    observed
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
            player.actor.entity_state,
            EntityState::Run | EntityState::MountedRun
        );
    runtime.navigation_rejected(*navigation_id);
    remove_locally
        .then(|| visibility.suppress_floor_item(&player.location.map, target_entity_id))
        .flatten()
}
