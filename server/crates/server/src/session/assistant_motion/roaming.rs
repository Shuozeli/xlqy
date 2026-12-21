use crate::session::Outgoing;
use crate::{
    assistant::{self, Intent},
    session::{
        assistant_cast::{CommandPort, SessionPort},
        assistant_meditation::{self, PoseRequest, ResultState},
    },
};
use std::sync::Arc;
use xlqy3_shared::models::{C2sMsg, EntityState};

use super::ownership::current;

/// `RandomMove` calls `DoRun(m_RandomX/Y)` even when the player is already in
/// NPC_RUN. In that state source `DoRun` only changes its destination: the
/// current path is retained until `OnRun` reaches a non-terminal waypoint.
fn defer_running_destination(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    run_id: u64,
    revision: u64,
    navigation_id: u64,
) -> Option<(u16, u16)> {
    let Some(destination) = world
        .assistant_runtimes
        .get(&player.name)
        .filter(|runtime| runtime.run_id == run_id && runtime.revision == revision)
        .map(|runtime| runtime.remembered_roam_destination())
    else {
        return None;
    };
    let Some(route) = world.assistant_navigations.get_mut(&player.name) else {
        return None;
    };
    if route.run_id != run_id || route.runtime_revision != revision || route.map_id != player.map {
        return None;
    }
    // A disappearing chase target can select RandomMove with a fresh
    // navigation ID while the old run is still active. Transfer ownership,
    // not the path or movement ID, and stop consulting the old target.
    route.navigation_id = navigation_id;
    route.target_entity_id.clear();
    route.fixed_destination = route
        .fixed_destination
        .or_else(|| route.waypoints.last().copied());
    route.desired_range_x = 0;
    route.desired_range_y = 0;
    route.desired_distance = None;
    route.pending_destination = (destination != route.route_destination).then_some(destination);
    Some(destination)
}

async fn reject(port: &SessionPort<'_>, navigation: u64) {
    if let Some(runtime) = port
        .world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&port.player.name)
    {
        runtime.navigation_rejected(navigation);
    }
}

pub(in crate::session) async fn roam(
    port: &mut SessionPort<'_>,
    intent: &Intent,
    now_ms: u64,
) -> anyhow::Result<()> {
    let Intent::NavigateToRoam {
        run_id,
        revision,
        navigation_id,
        allow_auto_mount,
    } = intent
    else {
        return Ok(());
    };
    if !current(port, *run_id, *revision, *navigation_id).await || port.player.dead {
        return Ok(());
    }
    let already_running = matches!(
        port.player.entity_state,
        EntityState::Run | EntityState::MountedRun
    );
    if already_running {
        let mut world = port.world.lease().await;
        if !super::reaffirm::eligible(port.player, &world) {
            // Source DoRun returns before changing the current Run/path when
            // rooted, fainted, jumping, dead, or in the release-Magic state.
            // Rejected server runs (including sale or invalid speed) must not
            // mutate this retained server route either.
            return Ok(());
        }
        if let Some(raw_destination) =
            defer_running_destination(port.player, &mut world, *run_id, *revision, *navigation_id)
        {
            super::reaffirm::existing_run(
                port.player,
                &mut world,
                *run_id,
                *revision,
                *navigation_id,
                raw_destination,
                now_ms,
            );
            return Ok(());
        }
        // The source client's pre-existing path is not available when this
        // server did not own the Run. Accept RecvSpcRun's server-side effects
        // for a known sampled destination, but never invent a fresh FindPath
        // or a peer motion event with unknown waypoints/movement ID.
        let owner_run = super::reaffirm::unowned_run(
            port.player,
            &mut world,
            *run_id,
            *revision,
            *navigation_id,
        );
        // Release this request so a new roam can start after the client stops.
        if let Some(runtime) = world.assistant_runtimes.get_mut(&port.player.name) {
            runtime.navigation_stopped(*navigation_id);
        }
        drop(world);
        if let Some(owner_run) = owner_run {
            port.response.push(Outgoing::Message(owner_run));
        }
        return Ok(());
    }
    if !already_running
        && *allow_auto_mount
        && port.player.assistant_profile.config.auto_mount
        && !port.player.is_mounted()
        && port.player.mount_id > 0
        && port.player.has_mount_equipped()
    {
        // AutoMount only runs in RandomMove's fresh-destination branch.
        if port.player.entity_state != EntityState::Stand {
            let result = assistant_meditation::execute(port, PoseRequest::Stand).await?;
            if matches!(
                result,
                ResultState::Confirmed | ResultState::AlreadySatisfied
            ) {
                super::retire(port, *run_id, *revision, now_ms).await?;
            }
        }
        if !current(port, *run_id, *revision, *navigation_id).await || port.player.dead {
            return Ok(());
        }
        // A rejected mount does not cancel RandomMove: the source still calls
        // DoRun and ordinary movement uses the resulting real on-foot speed.
        CommandPort::execute(port, C2sMsg::SetMount { mounted: true }).await?;
    }
    if !current(port, *run_id, *revision, *navigation_id).await || port.player.dead {
        return Ok(());
    }
    // Sample destination + occupancy under a brief world lease, then drop the
    // lease before running BFS pathfinding so roaming never holds the world lock.
    let plan_inputs = {
        let mut world = port.world.lease().await;
        world.next_assistant_movement_id =
            world.next_assistant_movement_id.saturating_add(1).max(1);
        let movement_id = world.next_assistant_movement_id;
        let now = world.simulation_clock.now();
        let occupancy =
            assistant::source_visible_npc_occupancy(port.player, &world, port.visibility);
        assistant::sample_roam_navigation_destination(port.player, &mut world, intent).map(
            |destination| (Arc::clone(&world.data), movement_id, destination, occupancy, now),
        )
    };
    let (planned, now) = match plan_inputs {
        Ok((data, movement_id, destination, occupancy, now)) => (
            assistant::build_roam_navigation_with_passability(
                port.player,
                &data.passability,
                intent,
                movement_id,
                now_ms,
                destination,
                &occupancy,
            ),
            now,
        ),
        Err(error) => {
            let _ = error;
            reject(port, *navigation_id).await;
            return Ok(());
        }
    };
    let (execution, plan) = match planned {
        Ok(plan) => plan,
        Err(_) => {
            reject(port, *navigation_id).await;
            return Ok(());
        }
    };
    if !super::source_run::allowed(port.player, now) || port.player.on_sale {
        reject(port, *navigation_id).await;
        return Ok(());
    }
    let (dest_x, dest_y) = execution.fixed_destination.expect("roam endpoint");
    // This ordinary command owns cancellation of attack, skill preparation,
    // and gathering. The navigation scheduler must not merely flip pose later.
    CommandPort::execute(
        port,
        C2sMsg::Run {
            x: port.player.x,
            y: port.player.y,
            dest_x,
            dest_y,
            speed: crate::movement::authoritative_speed(port.player),
        },
    )
    .await?;
    let accepted = !port.player.dead
        && port.player.move_running
        && matches!(
            port.player.entity_state,
            EntityState::Run | EntityState::MountedRun
        )
        && port.player.pending_skill_cast.is_none()
        && port.player.pending_resource_action.is_none()
        && port.player.basic_attack_phase == crate::session::BASIC_ATTACK_IDLE;
    if !accepted || !current(port, *run_id, *revision, *navigation_id).await {
        reject(port, *navigation_id).await;
        return Ok(());
    }
    {
        let mut world = port.world.lease().await;
        world
            .assistant_navigations
            .insert(port.player.name.clone(), execution);
        if let Some(map) = world.maps.get(&port.player.map) {
            // Source RecvSpcRun broadcasts to nearby players. The owner gets
            // the same typed route directly below; map visibility excludes
            // that owner to avoid a duplicate motion-plan application.
            map.broadcast(plan.clone());
        }
        world.publish_same_map_team_event(port.player, &plan);
    }
    port.response.push(Outgoing::Message(plan));
    Ok(())
}

#[cfg(test)]
mod manual_run_tests;
#[cfg(test)]
mod run_tests;
