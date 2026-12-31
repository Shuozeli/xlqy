use crate::{assistant::Phase, world::World};
use xlqy3_shared::models::{ActorRunReaffirmed, EntityState, MovePoint, PlayerState, S2cMsg};

/// Check the complete server-side RecvSpcRun acceptance gate before changing
/// the retained route. Callers must not defer a destination for a rejected Run.
pub(in crate::session) fn eligible(player: &PlayerState, world: &World) -> bool {
    let speed = crate::movement::authoritative_speed(player);
    player.move_running
        && matches!(
            player.entity_state,
            EntityState::Run | EntityState::MountedRun
        )
        && super::source_run::allowed(player, world.simulation_clock.now())
        && !player.on_sale
        && speed > 0
        && speed <= crate::movement::SOURCE_MAX_SPEED
}

/// Why [`eligible`] says no to a character in the Run state, for the log.
pub(super) fn ineligible_reason(player: &PlayerState) -> &'static str {
    if !player.move_running {
        "run-state-without-a-run"
    } else if player.on_sale {
        "on-sale"
    } else {
        "stunned-rooted-or-no-speed"
    }
}

/// The source server applies these effects to every accepted RecvSpcRun,
/// regardless of whether the assistant owns the client's current path.
fn accepted_run_effects(
    player: &mut PlayerState,
    world: &mut World,
    last_accepted_checkpoint: (u16, u16),
) {
    // The rollback origin is the server's last accepted Pos, not this Web
    // actor's rendered between-packet position or the retained path start.
    player.move_run_start_x = last_accepted_checkpoint.0;
    player.move_run_start_y = last_accepted_checkpoint.1;
    player.pending_item_use = None;
    if let Some(online) = world.online.get_mut(&player.name) {
        online.move_run_start_x = last_accepted_checkpoint.0;
        online.move_run_start_y = last_accepted_checkpoint.1;
        online.pending_item_use = None;
    }
}

/// Accept RandomMove's same-Run DoRun when the Run began outside assistant
/// navigation. Its pre-existing waypoints are unknown here, so this must not
/// create a motion plan or claim a movement ID for a peer reaffirm event.
pub(super) fn unowned_run(
    player: &mut PlayerState,
    world: &mut World,
    run_id: u64,
    revision: u64,
    navigation_id: u64,
) -> Option<S2cMsg> {
    let known_destination = world
        .assistant_runtimes
        .get(&player.name)
        .filter(|runtime| {
            runtime.phase != Phase::Idle
                && runtime.run_id == run_id
                && runtime.revision == revision
                && runtime.pending_navigation_id == Some(navigation_id)
        })
        .map(|runtime| runtime.remembered_roam_destination())
        // The Web runtime starts at (0, 0). The original client leaves these
        // fields uninitialized before the first sample, so there is no known
        // raw DoRun destination to affirm in that state.
        .filter(|destination| *destination != (0, 0));
    if known_destination.is_none()
        || world.assistant_navigations.contains_key(&player.name)
        || !eligible(player, world)
    {
        return None;
    }
    let current_server_position = (player.x, player.y);
    accepted_run_effects(player, world, current_server_position);
    Some(publish_legacy_player_run(
        world,
        player,
        (player.x, player.y),
        known_destination.expect("checked above"),
    ))
}

/// Source `BroadCastMap` plus `SendMsgToSpcTeam` for an accepted Run whose
/// path is owned by the source client. This packet keeps the raw Run origin
/// and destination; neither this server nor a peer may invent its waypoints
/// or a synthetic ActorMotionPlan movement ID.
pub(in crate::session) fn publish_legacy_player_run(
    world: &World,
    player: &PlayerState,
    raw_position: (u16, u16),
    raw_destination: (u16, u16),
) -> S2cMsg {
    let message = S2cMsg::PlayerRun {
        id: crate::world::player_entity_id(&player.name),
        x: raw_position.0,
        y: raw_position.1,
        dest_x: raw_destination.0,
        dest_y: raw_destination.1,
        speed: crate::movement::authoritative_speed(player),
    };
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(message.clone());
    }
    // Distant same-map teammates receive the source's team relay as well.
    // Nearby teammates may receive both packets; the remote client treats
    // the second as a repeated Run and retains the first path.
    world.publish_same_map_team_event(player, &message);
    message
}

/// Finish one accepted source DoRun while NPC_RUN is already active. This is
/// RecvSpcRun's packet-level side effect, not a new FindPath or motion plan.
pub(in crate::session) fn existing_run(
    player: &mut PlayerState,
    world: &mut World,
    run_id: u64,
    revision: u64,
    navigation_id: u64,
    raw_destination: (u16, u16),
    now_ms: u64,
) -> bool {
    if !eligible(player, world) {
        return false;
    }
    let speed = crate::movement::authoritative_speed(player);
    let Some(route) = world.assistant_navigations.get_mut(&player.name) else {
        return false;
    };
    if route.run_id != run_id
        || route.runtime_revision != revision
        || route.navigation_id != navigation_id
        || route.map_id != player.map
    {
        return false;
    }
    route.reaffirm_seq = route.reaffirm_seq.saturating_add(1).max(1);
    let last_accepted_checkpoint = route.last_accepted_checkpoint;
    let event = S2cMsg::ActorRunReaffirmed {
        reaffirmed: ActorRunReaffirmed {
            movement_id: route.movement_id,
            reaffirm_seq: route.reaffirm_seq,
            actor_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            server_time_ms: now_ms,
            position: MovePoint {
                x: player.x,
                y: player.y,
            },
            destination: MovePoint {
                x: raw_destination.0,
                y: raw_destination.1,
            },
            speed: u16::from(speed),
            run_id,
            assistant_runtime_revision: revision,
        },
    };

    accepted_run_effects(player, world, last_accepted_checkpoint);

    // Source RecvSpcRun excludes the sender from BroadCastMap because the
    // Windows owner already runs its local NPC path at live m_Speed. The Web
    // owner's retained typed track instead needs the same speed boundary as
    // peers; deliver it once on the authenticated session channel. The map
    // filter and team loop below still exclude this actor, so neither route
    // duplicates the owner's event.
    world.mailboxes.messages.post(&player.name, event.clone());

    // BroadCastMap excludes the actor and limits delivery to nearby visible
    // players at each recipient's visibility filter.
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(event.clone());
    }
    // Source SendMsgToSpcTeam additionally relays to all *same-map* teammates,
    // including distant members. A nearby teammate receives both packets;
    // the client uses reaffirm_seq to apply that duplicate only once.
    world.publish_same_map_team_event(player, &event);
    true
}
