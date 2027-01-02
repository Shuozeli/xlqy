use super::*;

/// The task snapshot with the world's data, read under a short lock that is
/// released before the snapshot is built.
pub(super) async fn task_snapshot(player: &PlayerState, world: &SharedWorld) -> S2cMsg {
    let data = world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data)).await;
    crate::task_state::snapshot(player, &data)
}

/// Keep at most one task snapshot in a command's transactional response.
///
/// Some command handlers emit a snapshot themselves, while the authenticated
/// wrapper may discover additional objective progress after the handler
/// returns. Replacing any earlier snapshot with the final state prevents a
/// stale/duplicate frame from escaping after the durable save commits, while
/// preserving all non-task response ordering.
pub(super) fn coalesce_buffered_task_snapshot(
    response: &mut Out,
    player: &PlayerState,
    data: &crate::world::GameData,
    task_state_changed: bool,
) -> Result<()> {
    let mut coalesced = Out::new();
    let mut contained_snapshot = false;
    for outgoing in response.take() {
        coalesce_outgoing(outgoing, &mut coalesced, &mut contained_snapshot)?;
    }
    if contained_snapshot || task_state_changed {
        coalesced.push(Outgoing::Message(crate::task_state::snapshot(player, data)));
    }
    *response = coalesced;
    Ok(())
}

/// Move `outgoing` into `coalesced` without its task snapshots. Batches are
/// flattened: the whole buffered response leaves as one batch anyway.
pub(super) fn coalesce_outgoing(
    outgoing: Outgoing,
    coalesced: &mut Out,
    contained_snapshot: &mut bool,
) -> Result<()> {
    match outgoing {
        Outgoing::Message(S2cMsg::TaskSnapshot { .. }) => *contained_snapshot = true,
        Outgoing::Message(message) => coalesced.push(Outgoing::Message(message)),
        Outgoing::MapEvent(event) => coalesced.push(Outgoing::MapEvent(event)),
        Outgoing::V3State(state) => coalesced.push(Outgoing::V3State(state)),
        Outgoing::Batch(parts) => {
            for part in parts {
                coalesce_outgoing(part, coalesced, contained_snapshot)?;
            }
        }
        Outgoing::Encoded(bytes) => {
            let mut cursor = 0usize;
            while cursor < bytes.len() {
                anyhow::ensure!(
                    bytes.len() - cursor >= 4,
                    "buffered response ended inside a FlatBuffers size prefix"
                );
                let body_len = u32::from_le_bytes(
                    bytes[cursor..cursor + 4]
                        .try_into()
                        .expect("four-byte length slice"),
                ) as usize;
                let end = cursor
                    .checked_add(4)
                    .and_then(|value| value.checked_add(body_len))
                    .ok_or_else(|| anyhow::anyhow!("buffered response frame length overflow"))?;
                anyhow::ensure!(
                    end <= bytes.len(),
                    "buffered response ended inside a FlatBuffers frame"
                );
                let frame = &bytes[cursor..end];
                // World snapshots/catalogues/heartbeats are deliberately
                // outside the legacy `S2cMsg` model. They still share this
                // buffered response, so preserve them without asking the
                // task-snapshot coalescer to decode a message family it does
                // not own.
                if is_world_snapshot_frame(frame)
                    || !matches!(decode_s2c(frame)?, S2cMsg::TaskSnapshot { .. })
                {
                    coalesced.push(Outgoing::Encoded(frame.to_vec()));
                } else {
                    *contained_snapshot = true;
                }
                cursor = end;
            }
        }
    }
    Ok(())
}


pub(crate) fn write_s2c_messages(writer: &mut Out, messages: &[S2cMsg]) -> Result<()> {
    for message in messages {
        writer.push(Outgoing::Message(message.clone()));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) async fn prepare_private_session_messages(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            prepare_private_session_messages_in(player, job_world, message)
        })
    })
    .await
}

/// Apply source assistant automation and reconcile a private session packet.
///
/// Every playable transport drains the same private-message channel. Keeping
/// the automation here prevents WebSocket, HTTP/3, QUIC, and gRPC sessions
/// from silently bypassing source features such as assistant auto-team.
pub(crate) fn prepare_private_session_messages_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    let mut messages =
        assistant_team::auto_accept_in(player, world, &message).unwrap_or_else(|| vec![message]);
    for message in &messages {
        apply_private_session_message_to_player(player, message);
    }
    if let Some(update) = restore_staged_offers_after_trade_end_in(player, world, &messages) {
        messages.push(update);
    }
    messages
}

/// A trade that ends other than by completion (`取消`, decline, partner
/// disconnect) reaches both players as a queued terminal `TradeState`. Return
/// their staged `m_TradeItem` offers to the bag right then, instead of on the
/// owner's next command: an idle player would otherwise keep seeing a bag
/// without the offered items until they happened to act.
pub(super) fn restore_staged_offers_after_trade_end_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    messages: &[S2cMsg],
) -> Option<S2cMsg> {
    let trade_ended = messages
        .iter()
        .any(|message| matches!(message, S2cMsg::TradeState { active: false, .. }));
    if !trade_ended || player.inventory.trade.iter().all(Option::is_none) {
        return None;
    }
    let moved = world_job::run_in(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            crate::direct_trade::restore_staged_offers_when_idle(
                player,
                &w.data.items,
                &w.direct_trades,
            )
        })
    });
    (moved > 0).then(|| inventory_update(player))
}

#[cfg(test)]
pub(crate) async fn prepare_private_session_messages_with_visibility(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    visibility: &mut SessionVisibility,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            prepare_private_session_messages_with_visibility_in(
                player, job_world, visibility, message,
            )
        })
    })
    .await
}

/// Retain private team introductions across the next whole-map near-list
/// snapshot on every playable transport.
pub(crate) fn prepare_private_session_messages_with_visibility_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    visibility: &mut SessionVisibility,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    let messages = prepare_private_session_messages_in(player, world, message);
    reconcile_private_session_messages_with_visibility_in(player, world, visibility, messages)
}

/// Also used by immediate team-accept replies: these introductions can race
/// with a teammate's map event just like queued private packets can.
pub(crate) fn reconcile_private_session_messages_with_visibility_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    visibility: &mut SessionVisibility,
    messages: Vec<S2cMsg>,
) -> Vec<S2cMsg> {
    let mut reconciled = Vec::with_capacity(messages.len());
    for message in messages {
        let authoritative = crate::world::player_lifecycle_snapshot_for_event_in(
            world,
            &message,
            &player.name,
            true,
        );
        if let Some(message) = visibility.reconcile_private_player_lifecycle(
            message,
            authoritative.as_ref(),
            player.x,
            player.y,
        ) {
            visibility.observe_private_event(&message);
            reconciled.push(message);
        }
    }
    reconciled
}

/// Reconcile a private source team packet into the connection-owned player.
///
/// Team packets are scoped to roster sessions, unlike map combat events, so
/// every transport calls this before forwarding a `session_message` packet.
pub(crate) fn apply_private_session_message_to_player(
    player: &mut PlayerState,
    event: &S2cMsg,
) -> bool {
    match event {
        S2cMsg::TeamUpdate {
            leader, members, ..
        } => {
            let was = player.party_leader.clone();
            let is_member = members.iter().any(|member| member.name == player.name);
            player.party_leader = if is_member && leader != &player.name {
                leader.clone()
            } else {
                String::new()
            };
            player.party_leader != was
        }
        S2cMsg::GuildInfo { name, members, .. } => {
            let was = (player.guild_name.clone(), player.guild_place.clone());
            let own_rank = members
                .iter()
                .find(|member| member.name == player.name)
                .map(|member| member.rank.clone());
            if let Some(rank) = own_rank {
                player.guild_name.clone_from(name);
                player.guild_place = rank;
            } else {
                player.guild_name.clear();
                player.guild_place.clear();
            }
            (player.guild_name.clone(), player.guild_place.clone()) != was
        }
        S2cMsg::FriendList { friends } => {
            let next = friends
                .iter()
                .map(|friend| friend.name.clone())
                .collect::<Vec<_>>();
            if player.friends == next {
                false
            } else {
                player.friends = next.into();
                true
            }
        }
        _ => false,
    }
}

/// Whether [`apply_authoritative_event_to_player_with_stats`] can change
/// `player` at all. Most map events are about somebody else, and applying one
/// copies the whole character.
pub(crate) fn authoritative_event_concerns_player(player: &PlayerState, event: &S2cMsg) -> bool {
    match event {
        S2cMsg::TeamUpdate { .. } | S2cMsg::NpcDespawned { .. } => true,
        S2cMsg::ActionResult {
            actor_id,
            target_id,
            ..
        } => {
            let local_id = crate::world::player_entity_id(&player.name);
            player.dead || actor_id == &local_id || target_id == &local_id
        }
        _ => false,
    }
}

/// Apply map-wide authoritative outcomes to the connection-local player copy.
///
/// NPC hits now arrive through the private transactional session channel. This
/// compatibility hook only reconciles an older/public authoritative packet
/// when the local life value still differs; replaying the session's own map
/// broadcast is therefore idempotent and cannot add dander twice.
pub(crate) fn apply_authoritative_event_to_player_with_stats(
    player: &mut PlayerState,
    event: &S2cMsg,
    stats: crate::effects::EffectivePlayerStats,
) -> bool {
    if matches!(event, S2cMsg::TeamUpdate { .. }) {
        return apply_private_session_message_to_player(player, event);
    }
    if let S2cMsg::NpcDespawned { id } = event {
        return clear_npc_target_references(player, |target| target == id);
    }
    let previous_resources = (player.life, player.thew, player.mana, player.dander);
    let previous_mount = player.mount_active;
    let previous_effects = player.effects.clone();
    let local_id = crate::world::player_entity_id(&player.name);
    let S2cMsg::ActionResult {
        kind,
        result,
        actor_id,
        target_id,
        target_life,
        damage,
        ..
    } = event
    else {
        return false;
    };

    if target_id == &local_id
        && matches!(kind, ActionKind::BasicAttack | ActionKind::Skill)
        && matches!(result, ActionResultKind::Hit | ActionResultKind::Killed)
        && player.life != (*target_life).clamp(0, stats.life_max)
    {
        crate::effects::apply_damage_to_player_with_maxima(
            player,
            *damage,
            stats.life_max,
            stats.dander_max,
        );
        // Preserve the authoritative life packet even if a stale connection
        // copy had already diverged before receiving this world event.
        player.life = (*target_life).clamp(0, stats.life_max);
    }
    if actor_id == &local_id
        && *kind == ActionKind::Death
        && *result == ActionResultKind::Killed
        && !player.dead
    {
        player.life = 0;
        player.dead = true;
    }
    if player.dead {
        player.mount_active = false;
        movement::reset_run(player);
        clear_basic_attack(player);
        player.combat_object.clear();
        cancel_pending_skill_cast(player);
    }
    (player.life, player.thew, player.mana, player.dander) != previous_resources
        || player.mount_active != previous_mount
        || player.effects != previous_effects
}

/// [`restore_authenticated_player`] on the world itself (inside a world job).
pub(super) fn restore_authenticated_player_in(
    player: &mut PlayerState,
    before: &PlayerState,
    world: &mut crate::world::World,
) {
    *player = before.clone();
    if world.online.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
}


pub(super) async fn handle_assistant_command(
    msg: xlqy3_shared::models::C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<Out> {
    let owner_pose = assistant_meditation::OwnerPose::for_command(&msg);
    let cause = causes::of_message(&msg);
    let before = world.lease().await.because_for(&player.name, cause);
    let mut response = Out::new();
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::Assistant(msg),
        account,
        revision,
        player,
        world,
        storage_url,
        &mut response,
        map_rx,
        visibility,
    ))
    .await?;
    world
        .lease()
        .await
        .because_no_more_for(&player.name, before);
    if let Some(message) = owner_pose.and_then(|pose| pose.confirmed(player)) {
        response.push(Outgoing::Message(message));
    }
    Ok(response)
}

pub(super) fn assistant_action_was_accepted(response: &Out, action_id: u64) -> bool {
    outgoing::game_messages(response)
        .into_iter()
        .any(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    result,
                    client_action_id,
                    ..
                } if (client_action_id == action_id || client_action_id == 0)
                    && result != ActionResultKind::Rejected
            )
        })
}

