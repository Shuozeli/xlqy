use super::*;

pub(crate) async fn register_online_player(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
) -> Result<String> {
    world_job::on_world(world, |job_world| {
        register_online_player_in(&mut *job_world, account, player)
    })
    .await
}

/// [`register_online_player`] on the world itself (inside a world job).
pub(crate) fn register_online_player_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
) -> Result<String> {
    anyhow::ensure!(!account.trim().is_empty(), "online session has no account");
    anyhow::ensure!(
        !player.name.trim().is_empty(),
        "online session has no character"
    );
    let token = uuid::Uuid::new_v4().to_string();
    match world.owners.claim(
        &player.name,
        account,
        token.clone(),
        crate::world::ActiveCharacterSession::default(),
    ) {
        Ok(()) => {}
        Err(engine_session::online::Busy::Character) => anyhow::bail!("角色已经在线"),
        Err(engine_session::online::Busy::Account) => anyhow::bail!("您要登录的帐号已经在线"),
    }
    world.mailboxes.open_all(&player.name);
    let mut client_variables = player
        .task_vars
        .iter()
        .map(|(name, value)| (name.clone(), i64::from(*value)))
        .collect::<HashMap<_, _>>();
    for (name, value) in &player.task_state.source_kill_counts {
        client_variables.insert(name.clone(), i64::from(*value));
    }
    world
        .client_script_variables
        .insert(player.name.clone(), client_variables);
    world.online.insert(player.name.clone(), player.clone());
    world.assistant_runtimes.insert(
        player.name.clone(),
        lifecycle::restored_assistant_runtime(player),
    );
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(S2cMsg::NpcSpawned {
            npc: crate::world::player_view(player, &world.data),
        });
    }
    world.publish_distant_team_actor_event(
        player,
        &S2cMsg::NpcSpawned {
            npc: crate::world::player_view(player, &world.data),
        },
    );
    world.set_guild_member_presence(player, true);
    world.publish_friend_status(&player.name);
    social_notices::publish_partner_presence(&world, player, true);
    world.register_npc_detection_player(&player.name, player.online_time_secs);
    world.sync_owned_pet(player);
    crate::world::team_projection::member_comes_back(&mut *world, player);
    Ok(token)
}

pub(crate) async fn take_npc_hit_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::NpcAggroHit>> {
    world_job::on_world(world, |job_world| {
        take_npc_hit_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_npc_hit_receiver`] on the world itself (inside a world job).
pub(crate) fn take_npc_hit_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::NpcAggroHit>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(owns_session, "NPC hit receiver session owner mismatch");
    world
        .mailboxes
        .npc_hits
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("NPC hit receiver already taken"))
}

pub(crate) async fn take_combat_reward_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>> {
    world_job::on_world(world, |job_world| {
        take_combat_reward_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_combat_reward_receiver`] on the world itself (inside a world job).
pub(crate) fn take_combat_reward_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(
        owns_session,
        "combat reward receiver session owner mismatch"
    );
    world
        .mailboxes
        .combat
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("combat reward receiver already taken"))
}
pub(crate) async fn take_gold_update_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::GoldUpdateSessionEvent>> {
    world_job::on_world(world, |job_world| {
        take_gold_update_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_gold_update_receiver`] on the world itself (inside a world job).
pub(crate) fn take_gold_update_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::GoldUpdateSessionEvent>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(owns_session, "gold update receiver session owner mismatch");
    world
        .mailboxes
        .gold_updates
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("gold update receiver already taken"))
}

pub(crate) async fn take_remote_recall_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>> {
    world_job::on_world(world, |job_world| {
        take_remote_recall_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_remote_recall_receiver`] on the world itself (inside a world job).
pub(crate) fn take_remote_recall_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(
        owns_session,
        "remote recall receiver session owner mismatch"
    );
    world
        .mailboxes
        .remote_recall
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("remote recall receiver already taken"))
}

pub(crate) async fn take_friend_list_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::FriendListSessionEvent>> {
    world_job::on_world(world, |job_world| {
        take_friend_list_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_friend_list_receiver`] on the world itself (inside a world job).
pub(crate) fn take_friend_list_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::FriendListSessionEvent>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(owns_session, "friend list receiver session owner mismatch");
    world
        .mailboxes
        .friend_list
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("friend list receiver already taken"))
}

pub(crate) async fn take_later_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::LaterStep>> {
    world_job::on_world(world, |job_world| {
        take_later_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_later_receiver`] on the world itself (inside a world job).
pub(crate) fn take_later_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<crate::world::LaterStep>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(
        owns_session,
        "storage result receiver session owner mismatch"
    );
    world
        .mailboxes
        .later
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("storage result receiver already taken"))
}

pub(crate) async fn take_session_message_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<S2cMsg>> {
    world_job::on_world(world, |job_world| {
        take_session_message_receiver_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`take_session_message_receiver`] on the world itself (inside a world job).
pub(crate) fn take_session_message_receiver_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::Receiver<S2cMsg>> {
    let owns_session = world.owners.owns(&player.name, account, token);
    anyhow::ensure!(owns_session, "session message receiver owner mismatch");
    world
        .mailboxes
        .messages
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("session message receiver already taken"))
}

/// Complete mutable ownership admitted to one connected transport. The same
/// combat, vending, and remote-owner receivers move into the parked character and
/// back; NPC-hit receivers exist only while a link is attached.
pub(crate) struct ConnectedCharacterOwnership {
    pub player: PlayerState,
    pub revision: i64,
    pub session_token: String,
    pub npc_hit_rx: tokio::sync::mpsc::Receiver<crate::world::NpcAggroHit>,
    pub combat_reward_rx: tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>,
    pub gold_update_rx: tokio::sync::mpsc::Receiver<crate::world::GoldUpdateSessionEvent>,
    pub remote_recall_rx: tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>,
    /// Private transport delivery shared by direct trade and scoped chat.
    /// Every playable transport must drain this receiver.
    pub session_message_rx: tokio::sync::mpsc::Receiver<S2cMsg>,
}

/// Every per-character channel a connected transport must drain. Keeping
/// them in one struct with one `recv`/`deliver` pair means a new channel
/// cannot be wired into one transport loop and forgotten in another.
pub(crate) struct SessionChannels {
    pub npc_hit_rx: tokio::sync::mpsc::Receiver<crate::world::NpcAggroHit>,
    pub combat_reward_rx: tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>,
    pub gold_update_rx: tokio::sync::mpsc::Receiver<crate::world::GoldUpdateSessionEvent>,
    pub remote_recall_rx: tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>,
    pub friend_list_rx: tokio::sync::mpsc::Receiver<crate::world::FriendListSessionEvent>,
    pub session_message_rx: tokio::sync::mpsc::Receiver<S2cMsg>,
    /// Results of the session's storage and worker jobs.
    pub later_rx: tokio::sync::mpsc::Receiver<crate::world::LaterStep>,
    /// The events of the map the character is on, delivered by the world
    /// (stage 3c, `World::deliver_map_events`).
    pub map_event_rx: tokio::sync::mpsc::Receiver<crate::world::MapEventDelivery>,
}

/// Map events one turn of a session takes at most. A crowded map produces
/// them faster than a turn each can be afforded: the work around a turn (the
/// per-turn hooks, the copies of the character) costs far more than one event.
pub(crate) const MAP_EVENT_BATCH: usize = 64;

pub(crate) enum SessionChannelEvent {
    NpcHit(crate::world::NpcAggroHit),
    CombatReward(crate::world::CombatSessionEvent),
    GoldUpdate(crate::world::GoldUpdateSessionEvent),
    RemoteRecall(crate::world::RemoteRecallSessionEvent),
    FriendList(crate::world::FriendListSessionEvent),
    SessionMessage(S2cMsg),
    Later(crate::world::LaterStep),
    /// Every map event that was waiting, oldest first (at most
    /// [`MAP_EVENT_BATCH`]).
    MapEvents(Vec<crate::world::MapEventDelivery>),
    /// The world closed this session's lanes: it fell too far behind
    /// (`Mailboxes::hang_up_stalled`), or another link took the character.
    Stalled,
}

impl SessionChannels {
    /// The next event from any channel (cancel-safe: every arm is an mpsc
    /// `recv`).
    ///
    /// Biased, private session messages first: a producer that sends a
    /// TradeState on this channel and then a request on another (the direct
    /// trade committer: "committing", then PrepareDirectTrade) must not have
    /// the later event's terminal reply overtaken by the earlier state.
    pub(crate) async fn recv(&mut self) -> Option<SessionChannelEvent> {
        tokio::select! {
            biased;
            Some(message) = self.session_message_rx.recv() => Some(SessionChannelEvent::SessionMessage(message)),
            Some(hit) = self.npc_hit_rx.recv() => Some(SessionChannelEvent::NpcHit(hit)),
            Some(reward) = self.combat_reward_rx.recv() => Some(SessionChannelEvent::CombatReward(reward)),
            Some(event) = self.gold_update_rx.recv() => Some(SessionChannelEvent::GoldUpdate(event)),
            Some(event) = self.remote_recall_rx.recv() => Some(SessionChannelEvent::RemoteRecall(event)),
            Some(event) = self.friend_list_rx.recv() => Some(SessionChannelEvent::FriendList(event)),
            Some(result) = self.later_rx.recv() => Some(SessionChannelEvent::Later(result)),
            // Last, like the map events a channel subscription delivered.
            delivery = self.map_event_rx.recv() => Some(match delivery {
                Some(delivery) => self.map_event_batch(delivery),
                None => SessionChannelEvent::Stalled,
            }),
        }
    }

    /// `first` and the map events already waiting behind it.
    pub(crate) fn map_event_batch(
        &mut self,
        first: crate::world::MapEventDelivery,
    ) -> SessionChannelEvent {
        let mut batch = vec![first];
        while batch.len() < MAP_EVENT_BATCH {
            let Ok(next) = self.map_event_rx.try_recv() else {
                break;
            };
            batch.push(next);
        }
        SessionChannelEvent::MapEvents(batch)
    }
}

/// Apply and deliver one channel event. An error ends the session (the
/// transport loop breaks), exactly as each per-transport arm used to.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn deliver_session_channel_event(
    event: SessionChannelEvent,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let messages = match event {
        SessionChannelEvent::MapEvents(deliveries) => {
            loop_hooks::forward_map_event_deliveries_with_view(
                world, player, visibility, map_rx, writer, deliveries,
            )
            .await;
            return Ok(());
        }
        SessionChannelEvent::Stalled => anyhow::bail!("the session's lanes were closed"),
        SessionChannelEvent::NpcHit(hit) => {
            advance_npc_hit(account, revision, player, world, storage_url, hit)
                .await
                .context("NPC hit transaction")?
        }
        SessionChannelEvent::CombatReward(reward) => {
            advance_combat_event(account, revision, player, world, storage_url, reward)
                .await
                .context("combat reward transaction")?
        }
        SessionChannelEvent::GoldUpdate(event) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    advance_gold_update_event_in(
                        account,
                        revision,
                        player,
                        job_world,
                        storage_url,
                        event,
                    )
                })
            })
            .await
            .context("gold update transaction")?
        }
        SessionChannelEvent::RemoteRecall(event) => {
            return deliver_remote_recall_event(
                account, revision, player, world, writer, map_rx, visibility, event,
            )
            .await
            .context("remote recall transaction");
        }
        SessionChannelEvent::FriendList(event) => vec![S2cMsg::FriendList {
            friends: event.friends,
        }],
        SessionChannelEvent::Later(answer) => {
            later_step::take(
                answer, account, revision, player, world, storage_url, writer, map_rx, visibility,
            )
            .await?
        }
        SessionChannelEvent::SessionMessage(message) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    prepare_private_session_messages_with_visibility_in(
                        player, job_world, visibility, message,
                    )
                })
            })
            .await
        }
    };
    write_s2c_messages(writer, &messages).context("session channel delivery")
}

pub(super) fn source_client_variables(player: &PlayerState) -> HashMap<String, i64> {
    let mut variables = player
        .task_vars
        .iter()
        .map(|(name, value)| (name.clone(), i64::from(*value)))
        .collect::<HashMap<_, _>>();
    for (name, value) in &player.task_state.source_kill_counts {
        variables.insert(name.clone(), i64::from(*value));
    }
    variables
}

/// Overlay durable source variables onto the selected client's connection-local
/// KmScript table. Windows sends kill/task-variable changes to the client as
/// they happen; later NPC talk scripts branch on that table without querying
/// the server again. Keep unrelated client-only variables intact.
pub(super) fn synchronize_source_client_variables(world: &mut crate::world::World, player: &PlayerState) {
    let durable = source_client_variables(player);
    let variables = world
        .client_script_variables
        .entry(player.name.clone())
        .or_default();
    variables.extend(durable.iter().map(|(name, value)| (name.clone(), *value)));
    if let Some(dialogue) = world.task_dialogues.get_mut(&player.name) {
        for (name, value) in durable {
            dialogue.apply_remote_client_task_variable(
                &name,
                i32::try_from(value).expect("durable source variable is an i32"),
            );
        }
    }
}

