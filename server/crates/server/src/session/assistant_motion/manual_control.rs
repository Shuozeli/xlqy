use crate::{assistant, world::World};
use xlqy3_shared::models::{MotionStopReason, PlayerState, S2cMsg};

/// The source server's position while this Web actor is between Assistant
/// waypoints. An inactive or stale route cannot supply movement authority.
pub(in crate::session) fn owned_checkpoint_origin(
    player: &PlayerState,
    world: &World,
) -> Option<(u16, u16)> {
    let route = world.assistant_navigations.get(&player.name)?;
    let normal_owner = world
        .assistant_runtimes
        .get(&player.name)
        .is_some_and(|runtime| {
            runtime.phase != assistant::Phase::Idle
                && route.run_id == runtime.run_id
                && route.runtime_revision == runtime.revision
        });
    // Button5Click advances the Assistant status revision, but an existing
    // NPC_RUN path keeps its transport revision and remains exchange-owned.
    let exchange_owner = world
        .assistant_exchanges
        .get(&player.name)
        .is_some_and(|exchange| {
            route.run_id == exchange.run_id
                && route.runtime_revision == exchange.revision
                && exchange.pending_navigation_id == Some(route.navigation_id)
        });
    (route.map_id == player.map && (normal_owner || exchange_owner))
        .then_some(route.last_accepted_checkpoint)
}

pub(in crate::session) fn accept_client_checkpoint(
    player: &PlayerState,
    world: &mut World,
    checkpoint: (u16, u16),
) {
    if owned_checkpoint_origin(player, world).is_some() {
        if let Some(route) = world.assistant_navigations.get_mut(&player.name) {
            route.last_accepted_checkpoint = checkpoint;
        }
    }
}

/// A ground click while the source client is already in NPC_RUN changes
/// m_DestX/Y, not m_Path. Keep the current movement ID and waypoints until
/// OnRun reaches a nonterminal waypoint and consumes this destination.
pub(in crate::session) fn defer_client_run(
    player: &PlayerState,
    world: &mut World,
    destination: (u16, u16),
) -> Option<(u16, u16)> {
    owned_checkpoint_origin(player, world)?;
    let Some(route) = world.assistant_navigations.get_mut(&player.name) else {
        return None;
    };
    // The source's latest DoRun is no longer a chase-range decision. Preserve
    // the old path endpoint for its retained nodes, then apply the raw click
    // destination only at the next source waypoint boundary.
    route.target_entity_id.clear();
    route.fixed_destination = route
        .fixed_destination
        .or_else(|| route.waypoints.last().copied());
    route.desired_range_x = 0;
    route.desired_range_y = 0;
    route.desired_distance = None;
    route.pending_destination = (destination != route.route_destination).then_some(destination);
    let origin = route.last_accepted_checkpoint;
    world.ask_next_walk(player);
    Some(origin)
}

/// DoStand ends the physical route but not Assistant.m_Running. The motion
/// stop is versioned so peers discard the old typed plan before PlayerStand.
pub(in crate::session) fn retire_client_stand(
    player: &mut PlayerState,
    world: &mut World,
    now_ms: u64,
) -> Option<S2cMsg> {
    let route = world.assistant_navigations.remove(&player.name)?;
    crate::movement::retain_stopped_route_checkpoint(
        player,
        &route.map_id,
        route.last_accepted_checkpoint,
    );
    if let Some(runtime) = world.assistant_runtimes.get_mut(&player.name) {
        if runtime.run_id == route.run_id && runtime.revision == route.runtime_revision {
            runtime.navigation_stopped(route.navigation_id);
        }
    }
    let stopped =
        assistant::motion_stopped(&route, player, now_ms, MotionStopReason::ActorStateChanged);
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(stopped.clone());
    }
    world.publish_same_map_team_event(player, &stopped);
    Some(stopped)
}
