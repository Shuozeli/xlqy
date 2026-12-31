use crate::session::Outgoing;
use crate::{
    assistant::{
        self,
        walks::{PlannedWalk, WalkFor},
        ActivityKind, Intent,
    },
    session::{
        assistant_cast::{CommandPort, SessionPort},
        assistant_pickup,
    },
};
use super::next_movement_id;
use crate::world::World;
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState};

/// `Assistant.cpp` chases a target with `GpSpc->DoRun(Npc->m_X, Npc->m_Y)`:
/// the same ordinary Run the player issues, not a private motion scheduler.
/// The command owns entering Run, cancelling the unfinished normal attack,
/// skill preparation and gathering; `KmNpc::DoRun` never advances a
/// coordinate, so this callback only changes the action.
pub(in crate::session) async fn chase(
    port: &mut SessionPort<'_>,
    intent: &Intent,
    now_ms: u64,
) -> anyhow::Result<()> {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        target_entity_id,
        ..
    } = intent
    else {
        return Ok(());
    };
    if !super::ownership::current(port, *run_id, *revision, *navigation_id).await
        || port.player.dead
    {
        return Ok(());
    }
    // KmNpc::DoRun does not call FindPath or ChangeState again while already
    // in NPC_RUN. It only replaces m_Dest; OnRun applies that destination at
    // the next non-terminal waypoint. Keep the current movement plan until
    // that boundary; each accepted server Run still refreshes rollback origin.
    if matches!(
        port.player.entity_state,
        EntityState::Run | EntityState::MountedRun
    ) {
        let mut world = port.world.lease().await;
        if !super::reaffirm::eligible(port.player, &world) {
            let reason = super::reaffirm::ineligible_reason(port.player);
            super::ignored::note(port.player, &mut world, *navigation_id, reason, now_ms);
            return Ok(());
        }
        let destination = assistant::sight::where_is(&world, port.player, target_entity_id);
        if let (Some(destination), Some(route)) = (
            destination,
            world.assistant_navigations.get_mut(&port.player.name),
        ) {
            if route.run_id == *run_id
                && route.runtime_revision == *revision
                && route.navigation_id == *navigation_id
                && route.map_id == port.player.map
                && route.target_entity_id == *target_entity_id
            {
                route.pending_destination =
                    (destination != route.route_destination).then_some(destination);
                if let Intent::NavigateToEntity {
                    desired_range_x,
                    desired_range_y,
                    desired_distance,
                    ..
                } = intent
                {
                    route.desired_range_x = *desired_range_x;
                    route.desired_range_y = *desired_range_y;
                    route.desired_distance = *desired_distance;
                }
                super::reaffirm::existing_run(
                    port.player,
                    &mut world,
                    *run_id,
                    *revision,
                    *navigation_id,
                    destination,
                    now_ms,
                );
                world.ask_next_walk(port.player);
                return Ok(());
            }
        }
    }
    // Step one: ask a worker for the route.
    let asked = {
        let mut world = port.world.lease().await;
        if !super::source_run::allowed(port.player, world.simulation_clock.now())
            || port.player.on_sale
        {
            Err("movement-disabled")
        } else {
            assistant::resolve_entity_navigation_target(port.player, &world, intent)
                .map(|target| world.plan_walk(port.player, WalkFor::Intent(intent.clone()), target))
        }
    };
    match asked {
        Ok(Some(planned)) => set_out(port, intent, planned, now_ms).await,
        Ok(None) => Ok(()),
        Err(error) => reject(port, intent, error, now_ms).await,
    }
}

/// Step two: the route is planned, or could not be.
pub(super) async fn set_out(
    port: &mut SessionPort<'_>,
    intent: &Intent,
    planned: PlannedWalk,
    now_ms: u64,
) -> anyhow::Result<()> {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        ..
    } = intent
    else {
        return Ok(());
    };
    if !super::ownership::current(port, *run_id, *revision, *navigation_id).await
        || port.player.dead
    {
        return Ok(());
    }
    let Some(path) = super::usable_route(port, &planned, *navigation_id, now_ms).await else {
        return Ok(());
    };
    let built = {
        let mut world = port.world.lease().await;
        if !super::source_run::allowed(port.player, world.simulation_clock.now())
            || port.player.on_sale
        {
            Err("movement-disabled")
        } else {
            // The target may have walked on meanwhile. The next callback
            // changes the destination of the run, as for any moving target.
            assistant::resolve_entity_navigation_target(port.player, &world, intent).and_then(
                |_| {
                    let movement_id = next_movement_id(&mut world);
                    assistant::build_entity_navigation(
                        port.player,
                        path,
                        intent,
                        movement_id,
                        now_ms,
                        planned.question.to,
                    )
                },
            )
        }
    };
    let (execution, motion_plan) = match built {
        Ok(built) => built,
        Err(error) => return reject(port, intent, error, now_ms).await,
    };
    // `FindPath` failure returns before `ChangeState(NPC_RUN)`. Only a route
    // that reached the target is allowed to cancel the current action.
    let Some(&(dest_x, dest_y)) = execution.waypoints.last() else {
        return reject(port, intent, "navigation-unreachable", now_ms).await;
    };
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
    if !accepted || !super::ownership::current(port, *run_id, *revision, *navigation_id).await {
        return reject(port, intent, "movement-disabled", now_ms).await;
    }
    {
        let mut world = port.world.lease().await;
        world
            .assistant_navigations
            .insert(port.player.name.clone(), execution);
        if let Some(map) = world.maps.get(&port.player.map) {
            map.broadcast(motion_plan.clone());
        }
        world.publish_same_map_team_event(port.player, &motion_plan);
    }
    port.response.push(Outgoing::Message(motion_plan));
    Ok(())
}

/// The hero is as near to his monster as the shortest weapon needs and has no
/// attack ready this second: he waits where he is. This is the ordinary wait
/// between two attacks, not an unreachable monster, so it counts as an attempt
/// but is no warning.
fn waits_beside_target(player: &PlayerState, world: &World, intent: &Intent, error: &str) -> bool {
    let Intent::NavigateToEntity {
        activity: ActivityKind::Combat,
        target_entity_id,
        ..
    } = intent
    else {
        return false;
    };
    error == "navigation-unreachable"
        && world
            .maps
            .get(&player.map)
            .and_then(|map| map.find_npc(target_entity_id))
            .is_some_and(|npc| player.x.abs_diff(npc.x) <= 128 && player.y.abs_diff(npc.y) <= 64)
}

/// Lets a hero without a usable skill swing from where he stands.
fn mark_stuck_beside(player: &PlayerState, world: &mut World, intent: &Intent) {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        target_entity_id,
        ..
    } = intent
    else {
        return;
    };
    let Some(target) = world
        .maps
        .get(&player.map)
        .and_then(|map| map.find_npc(target_entity_id))
        .map(|npc| (npc.x, npc.y))
    else {
        return;
    };
    if let Some(runtime) = world.assistant_runtimes.get_mut(&player.name) {
        if runtime.run_id == *run_id && runtime.revision == *revision {
            runtime.stuck_beside(
                *navigation_id,
                target_entity_id,
                (player.x, player.y),
                target,
            );
        }
    }
}

/// A refused chase keeps the existing per-connection handling: the run is told
/// its navigation failed, and an unreachable drop is hidden for this
/// connection only, never deleted from the shared map. A target without a way
/// to it is left alone for a while after a few tries.
async fn reject(
    port: &mut SessionPort<'_>,
    intent: &Intent,
    error: &str,
    now_ms: u64,
) -> anyhow::Result<()> {
    let beside = waits_beside_target(port.player, &port.world.open(), intent, error);
    if let Intent::NavigateToEntity {
        navigation_id,
        target_entity_id,
        ..
    } = intent
    {
        if beside {
            tracing::debug!(
                player = %port.player.name,
                target = %target_entity_id,
                "assistant waits beside its target"
            );
        } else {
            tracing::warn!(
                player = %port.player.name,
                target = %target_entity_id,
                navigation_id,
                error,
                "assistant navigation plan rejected"
            );
        }
    }
    let hidden = {
        let mut world = port.world.lease().await;
        if beside {
            mark_stuck_beside(port.player, &mut world, intent);
        } else if error == "navigation-unreachable" {
            if let Some(runtime) = world.assistant_runtimes.get_mut(&port.player.name) {
                runtime.remember_unreachable(intent, (port.player.x, port.player.y), now_ms);
            }
        }
        assistant_pickup::reject_plan(&mut world, port.player, port.visibility, intent, error)
    };
    if let Some(message) = hidden {
        port.response.push(Outgoing::Message(message));
    }
    Ok(())
}
