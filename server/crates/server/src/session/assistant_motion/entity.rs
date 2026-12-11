use crate::session::Outgoing;
use crate::{
    assistant::{self, Intent, NavigationExecution},
    session::{
        assistant_cast::{CommandPort, SessionPort},
        assistant_pickup,
    },
    world::{SessionVisibility, World},
};
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState, S2cMsg};

/// All assistant DoRun branches share the source state/effect gate. Planning
/// a valid path is not permission to move while rooted, faint, or jumping.
fn plan(
    player: &PlayerState,
    world: &World,
    visibility: &SessionVisibility,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    if !super::source_run::allowed(player, world.simulation_clock.now()) || player.vending.on_sale {
        return Err("movement-disabled");
    }
    let occupied = assistant::source_visible_npc_occupancy(player, world, visibility);
    assistant::plan_navigation_with_occupancy(player, world, intent, movement_id, now_ms, &occupied)
}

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
        || port.player.actor.dead
    {
        return Ok(());
    }
    // KmNpc::DoRun does not call FindPath or ChangeState again while already
    // in NPC_RUN. It only replaces m_Dest; OnRun applies that destination at
    // the next non-terminal waypoint. Keep the current movement plan until
    // that boundary; each accepted server Run still refreshes rollback origin.
    if matches!(
        port.player.actor.entity_state,
        EntityState::Run | EntityState::MountedRun
    ) {
        let mut world = port.world.lease().await;
        if !super::reaffirm::eligible(port.player, &world) {
            return Ok(());
        }
        let destination = world.maps.get(&port.player.location.map).and_then(|map| {
            map.find_npc(target_entity_id)
                .map(|target| (target.x, target.y))
                .or_else(|| {
                    map.floor_items
                        .iter()
                        .find(|item| item.id == *target_entity_id)
                        .map(|item| (item.x, item.y))
                })
        });
        if let (Some(destination), Some(route)) = (
            destination,
            world.assistant_navigations.get_mut(&port.player.name),
        ) {
            if route.run_id == *run_id
                && route.runtime_revision == *revision
                && route.navigation_id == *navigation_id
                && route.map_id == port.player.location.map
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
                return Ok(());
            }
        }
    }
    let planned = {
        let mut world = port.world.lease().await;
        world.next_assistant_movement_id =
            world.next_assistant_movement_id.saturating_add(1).max(1);
        let movement_id = world.next_assistant_movement_id;
        plan(
            port.player,
            &world,
            port.visibility,
            intent,
            movement_id,
            now_ms,
        )
    };
    let (execution, motion_plan) = match planned {
        Ok(planned) => planned,
        Err(error) => return reject(port, intent, error).await,
    };
    // `FindPath` failure returns before `ChangeState(NPC_RUN)`. Only a route
    // that reached the target is allowed to cancel the current action.
    let Some(&(dest_x, dest_y)) = execution.waypoints.last() else {
        return reject(port, intent, "navigation-unreachable").await;
    };
    CommandPort::execute(
        port,
        C2sMsg::Run {
            x: port.player.location.x,
            y: port.player.location.y,
            dest_x,
            dest_y,
            speed: crate::movement::authoritative_speed(port.player),
        },
    )
    .await?;
    let accepted = !port.player.actor.dead
        && port.player.motion.move_running
        && matches!(
            port.player.actor.entity_state,
            EntityState::Run | EntityState::MountedRun
        )
        && port.player.cast.pending_skill_cast.is_none()
        && port.player.pending.pending_resource_action.is_none()
        && port.player.attack.basic_attack_phase == crate::session::BASIC_ATTACK_IDLE;
    if !accepted || !super::ownership::current(port, *run_id, *revision, *navigation_id).await {
        return reject(port, intent, "movement-disabled").await;
    }
    {
        let mut world = port.world.lease().await;
        world
            .assistant_navigations
            .insert(port.player.name.clone(), execution);
        if let Some(map) = world.maps.get(&port.player.location.map) {
            map.broadcast(motion_plan.clone());
        }
        world.publish_same_map_team_event(port.player, &motion_plan);
    }
    port.response.push(Outgoing::Message(motion_plan));
    Ok(())
}

/// A refused chase keeps the existing per-connection handling: the run is told
/// its navigation failed, and an unreachable drop is hidden for this
/// connection only, never deleted from the shared map.
async fn reject(port: &mut SessionPort<'_>, intent: &Intent, error: &str) -> anyhow::Result<()> {
    if let Intent::NavigateToEntity {
        navigation_id,
        target_entity_id,
        ..
    } = intent
    {
        tracing::warn!(
            player = %port.player.name,
            target = %target_entity_id,
            navigation_id,
            error,
            "assistant navigation plan rejected"
        );
    }
    let hidden = {
        let mut world = port.world.lease().await;
        assistant_pickup::reject_plan(&mut world, port.player, port.visibility, intent, error)
    };
    if let Some(message) = hidden {
        port.response.push(Outgoing::Message(message));
    }
    Ok(())
}
