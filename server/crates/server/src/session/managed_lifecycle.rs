use super::*;

pub(super) async fn try_reconnect_managed_character(
    world: &SharedWorld,
    account: &str,
    character: &str,
    client_kind: xlqy3_shared::models::ClientKind,
) -> Result<Option<ConnectedCharacterOwnership>> {
    let (claim_token, command_tx) = {
        let mut world = world.lease().await;
        let Some(managed) = world.owners.parked.get_mut(character) else {
            if world
                .owners
                .parked
                .values()
                .any(|managed| managed.account == account)
            {
                anyhow::bail!("您要登录的帐号已经在线");
            }
            return Ok(None);
        };
        anyhow::ensure!(managed.account == account, "角色已经在线");
        anyhow::ensure!(managed.claim_token.is_none(), "角色已经在线");
        let claim_token = uuid::Uuid::new_v4().to_string();
        managed.claim_token = Some(claim_token.clone());
        (claim_token, managed.command_tx.clone())
    };

    let (response, response_rx) = tokio::sync::oneshot::channel();
    if command_tx
        .try_send(crate::world::ManagedCharacterCommand::Takeover {
            claim_token: claim_token.clone(),
            response,
        })
        .is_err()
    {
        let mut world = world.lease().await;
        if let Some(managed) = world.owners.parked.get_mut(character) {
            if managed.claim_token.as_deref() == Some(claim_token.as_str()) {
                managed.claim_token = None;
            }
        }
        anyhow::bail!("character '{}' managed owner is unavailable", character);
    }
    let transfer = match response_rx.await {
        Ok(transfer) => transfer,
        Err(_) => {
            let mut world = world.lease().await;
            if let Some(managed) = world.owners.parked.get_mut(character) {
                if managed.claim_token.as_deref() == Some(claim_token.as_str()) {
                    managed.claim_token = None;
                }
            }
            anyhow::bail!("character '{}' managed takeover failed", character);
        }
    };

    let mut world = world.lease().await;
    let valid_claim = world.owners.parked.get(character).is_some_and(|managed| {
        managed.account == account && managed.claim_token.as_deref() == Some(claim_token.as_str())
    });
    anyhow::ensure!(valid_claim, "managed takeover lease changed");
    anyhow::ensure!(!world.owners.linked.contains_key(character), "角色已经在线");
    anyhow::ensure!(
        !world
            .owners
            .linked
            .values()
            .any(|session| session.account == account),
        "您要登录的帐号已经在线"
    );

    let session_token = uuid::Uuid::new_v4().to_string();
    if world
        .owners
        .unpark(
            character,
            account,
            session_token.clone(),
            crate::world::ActiveCharacterSession::default(),
        )
        .is_err()
    {
        anyhow::bail!("managed takeover lease changed");
    }
    // The world's copy is the character: another player may have changed it
    // since its actor handed it over.
    let mut player = match world.online.get(character) {
        Some(current) => current.clone(),
        None => transfer.player,
    };
    let revision = world
        .storage_revisions
        .get(character)
        .copied()
        .unwrap_or(transfer.revision);
    // Reattaching a client reopens the lanes that exist only with a link;
    // the friend-list receiver waits in the mailbox like at login.
    let npc_hit_rx = world.mailboxes.npc_hits.open_owned(character);
    let gold_update_rx = world.mailboxes.gold_updates.open_owned(character);
    world.mailboxes.friend_list.open(character);
    world.mailboxes.map_events.open(character);
    world.mailboxes.later.open(character);
    let session_message_rx = world.mailboxes.messages.open_owned(character);
    world.client_script_variables.insert(
        character.to_string(),
        source_client_variables(&player),
    );
    player.online_client = client_kind.presented();
    world.online.insert(character.to_string(), player.clone());
    world.assistant_runtimes.insert(
        character.to_string(),
        lifecycle::restored_assistant_runtime(&player),
    );
    world.set_guild_member_presence(&player, true);
    // Rebinding a parked character is a new connection: friends see the
    // character online again, with the client it reconnected from.
    world.publish_friend_status(character);
    social_notices::publish_partner_presence(&world, &player, true);

    Ok(Some(ConnectedCharacterOwnership {
        player,
        revision,
        session_token,
        npc_hit_rx,
        combat_reward_rx: transfer.combat_reward_rx,
        gold_update_rx,
        remote_recall_rx: transfer.remote_recall_rx,
        session_message_rx,
    }))
}

/// Admit a selected character without ever replacing a retained managed actor
/// from an older database snapshot.
pub(crate) async fn admit_character_session(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    mut player: PlayerState,
    mut revision: i64,
    now: Instant,
    client_kind: xlqy3_shared::models::ClientKind,
) -> Result<ConnectedCharacterOwnership> {
    if let Some(ownership) =
        try_reconnect_managed_character(world, account, &player.name, client_kind).await?
    {
        return Ok(ownership);
    }
    let account_runtime = {
        let (storage_url, account) = (storage_url.to_owned(), account.to_owned());
        crate::runtime::storage_blocking(move || db::load_account_runtime(&storage_url, &account))
            .await?
    };
    v3::load_record(world, storage_url, account, &player.name).await?;
    let others = left_alone::read_others(world, storage_url, &player).await?;
    // Nothing waits from here until the character is in the world.
    offline_edits::catch_up(world, storage_url, account, &mut player, &mut revision).await?;
    // Zero-loss one-time migration of retired dual-bag (`rec.bag` · 百宝囊) into
    // `world.bag` (overflow 2,000-slot `world.store`; 3,000-full residual stays
    // safely in drain-only `rec.bag`).
    let migration_report = {
        let mut w = world.lease().await;
        let now_ms = w.simulation_clock.unix_time_ms();
        let items_cat = std::sync::Arc::clone(&w.data);
        let name = player.name.clone();
        if let Some(mut rec) = w.v3.players.remove(&name) {
            let report = crate::v3_service::migrate_legacy_bag_on_login(
                &mut player,
                &mut rec,
                &items_cat.items,
                now_ms,
            );
            if report.changed {
                w.v3.unsaved.record(&rec);
            }
            w.v3.players.insert(name, rec);
            report
        } else {
            // Still clear any stale `item_uid != 0` on inventory even if no v3 record exists.
            let mut empty_rec = crate::v3_store::V3PlayerRecord {
                player_name: name,
                ..Default::default()
            };
            crate::v3_service::migrate_legacy_bag_on_login(
                &mut player,
                &mut empty_rec,
                &items_cat.items,
                now_ms,
            )
        }
    };
    // The first step says what the save has; the login may add to it.
    player.end_step(world.open().v3.bag_of(&player.name));
    if migration_report.changed {
        world
            .lease()
            .await
            .snapshot_player_nonblocking(account, &mut revision, &player);
    }
    item_ledger::work_starts(&player.name, Kind::Login.into());
    let news = left_alone::settle(&world.open(), &mut player, &others);
    // A fresh login starts in 和平 (design §7 Q5); a managed reconnect
    // above keeps its live state like the source `KsSpc` reuse.
    crate::social::reset_pk_mode_on_login(&mut player);
    player.online_client = client_kind.presented();
    player.account_kind = account_runtime.kind;
    player.member_remaining_seconds = account_runtime.member_remaining_seconds;
    prepare_player_for_session(world, account, &mut player, &mut revision, now).await?;
    // Before the map hears of the player: observers keep the first view.
    let timed_realm_exit_notice = {
        let world = &mut *world.lease().await;
        let now_ms = world.simulation_clock.unix_time_ms();
        let data = std::sync::Arc::clone(&world.data);
        world.v3.sync_player_login_state(&mut player, &data, now_ms);
        let notice = crate::v3_service::sanitize_expired_timed_realm_on_login(world, &mut player);
        if notice.is_some() {
            world.snapshot_player_nonblocking(account, &mut revision, &player);
        }
        notice
    };
    let session_token = register_online_player(world, account, &player).await?;
    if let Some(notice) = timed_realm_exit_notice {
        world.open().mailboxes.messages.post(
            &player.name,
            xlqy3_shared::chat_channel::system_text(notice),
        );
    }
    if let Some(notice) = migration_report.notice {
        world.open().mailboxes.messages.post(
            &player.name,
            xlqy3_shared::chat_channel::system_text(notice),
        );
    }
    left_alone::tell(&world.open(), &player.name, news);
    let receiver_result = async {
        Ok::<_, anyhow::Error>(ConnectedCharacterOwnership {
            npc_hit_rx: take_npc_hit_receiver(world, account, &player, &session_token).await?,
            combat_reward_rx: take_combat_reward_receiver(world, account, &player, &session_token)
                .await?,
            gold_update_rx: take_gold_update_receiver(world, account, &player, &session_token)
                .await?,
            remote_recall_rx: take_remote_recall_receiver(world, account, &player, &session_token)
                .await?,
            session_message_rx: take_session_message_receiver(
                world,
                account,
                &player,
                &session_token,
            )
            .await?,
            player: player.clone(),
            revision,
            session_token: session_token.clone(),
        })
    }
    .await;
    if receiver_result.is_err() {
        unregister_online_player(world, account, &player, &session_token).await;
    }
    receiver_result
}

/// Return the live process-owned player for a same-account managed reconnect,
/// while preserving the normal exclusive admission checks for every other
/// selection. This is a preview only: the managed actor remains the sole
/// mutable owner until `admit_character_session` wins its takeover lease.
pub(crate) async fn managed_character_selection_preview(
    world: &SharedWorld,
    account: &str,
    character: &str,
) -> Result<Option<PlayerState>> {
    world_job::on_world(world, |job_world| {
        managed_character_selection_preview_in(&mut *job_world, account, character)
    })
    .await
}

/// [`managed_character_selection_preview`] on the world itself (inside a world job).
pub(crate) fn managed_character_selection_preview_in(
    world: &mut crate::world::World,
    account: &str,
    character: &str,
) -> Result<Option<PlayerState>> {
    if let Some(managed) = world.owners.parked.get(character) {
        anyhow::ensure!(managed.account == account, "角色已经在线");
        anyhow::ensure!(managed.claim_token.is_none(), "角色已经在线");
        let player = world.online.get(character).cloned().ok_or_else(|| {
            anyhow::anyhow!("managed character '{}' has no live state", character)
        })?;
        return Ok(Some(player));
    }
    if world.owners.linked.contains_key(character) {
        anyhow::bail!("角色已经在线");
    }
    if world.owners.account_online(account) {
        anyhow::bail!("您要登录的帐号已经在线");
    }
    Ok(None)
}

pub(crate) async fn unregister_online_player(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> bool {
    world_job::on_world(world, |job_world| {
        unregister_online_player_in(&mut *job_world, account, player, token)
    })
    .await
}

/// [`unregister_online_player`] on the world itself (inside a world job).
pub(crate) fn unregister_online_player_in(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> bool {
    unregister_online_player_locked(&mut *world, account, player, token)
}

pub(super) fn unregister_online_player_locked(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> bool {
    let owns_session = world.owners.owns(&player.name, account, token);
    if !owns_session {
        return false;
    }
    world.owners.linked.remove(&player.name);
    cleanup_offline_session_in(world, account, player);
    true
}

/// Shared cleanup for every path that removes a character from the live world
/// (normal disconnect or parked-character expiry), preventing per-path drift.
pub(super) fn cleanup_offline_session_in(world: &mut crate::world::World, account: &str, player: &PlayerState) {
    crate::direct_trade::cancel_for(world, &player.name, "partner-disconnected");
    world.forget_answer(&player.name);
    world.mailboxes.close_all(&player.name);
    world.assistant_runtimes.remove(&player.name);
    world.assistant_navigations.remove(&player.name);
    world.assistant_exchanges.remove(&player.name);
    world.task_dialogues.remove(&player.name);
    world.client_script_variables.remove(&player.name);
    // 欧冶子's window and an unkept 洗练 roll are transient (world.rs):
    // the connection that opened them is gone.
    world.equipment_upgrade_windows.remove(&player.name);
    world.equipment_refine_pending.remove(&player.name);
    world.ambassador_dialogues.remove(&player.name);
    world.item_receipt_line_watermarks.remove(&player.name);
    world.remove_owned_pet(&player.name);
    world.remove_owned_summon(&player.name);
    world.set_guild_member_presence(player, false);
    world.online.remove(&player.name);
    world.storage_revisions.remove(&player.name);
    world.session_views.remove(&player.name);
    world.publish_friend_status(&player.name);
    social_notices::publish_partner_presence(world, player, false);
    world.clear_marriage_proposals_for(&player.name);
    world.clear_party_invites_for(&player.name);
    world.clear_friend_invites_for(&player.name);
    world.unregister_npc_detection_player(&player.name);
    crate::world::team_projection::member_goes_offline(world, &player.name);
    world.evict_account_login_ips_if_offline(account);
    world.v3.evict_offline_player(&player.name);
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(S2cMsg::NpcDespawned {
            id: crate::world::player_entity_id(&player.name),
        });
    }
}

/// Persist and release one connected character as a single admission boundary.
///
/// The save is queued and the character leaves the world in one job. A new
/// login of the character loads it only after the saves queued so far are
/// written ([`SharedWorld::saves_written`]), so it never sees an older state.
/// Waits for this save, which is the session's last work, and returns the
/// revision it has.
pub(crate) async fn save_and_unregister_online_player(
    world: &SharedWorld,
    account: &str,
    session_token: &str,
    mut revision: i64,
    player: &PlayerState,
) -> Result<i64> {
    {
        let mut world = world.lease().await;
        let persisted =
            prepare_connected_disconnect_save(&mut world, account, session_token, player);
        if let Ok(persisted) = &persisted {
            world.snapshot_player_nonblocking(account, &mut revision, persisted);
        }
        unregister_online_player_locked(&mut world, account, player, session_token);
        persisted?;
    }
    world.saves_written().await?;
    Ok(revision)
}

pub(crate) async fn transition_connected_to_managed(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    mut player: PlayerState,
    revision: i64,
    session_token: &str,
    combat_reward_rx: tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>,
    remote_recall_rx: tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>,
    until: std::time::Instant,
) -> Result<()> {
    let actor_token = uuid::Uuid::new_v4().to_string();
    const MANAGED_CHARACTER_COMMAND_CAPACITY: usize = 16;
    let (command_tx, command_rx) =
        tokio::sync::mpsc::channel(MANAGED_CHARACTER_COMMAND_CAPACITY);
    {
        let mut world = world.lease().await;
        let owns_session = world.owners.owns(&player.name, account, session_token);
        anyhow::ensure!(owns_session, "parked session owner mismatch");
        anyhow::ensure!(
            !world.owners.parked.contains_key(&player.name),
            "character '{}' already has a managed owner",
            player.name
        );
        // The world's copy is the character (stage 3a-3); the session's may
        // lag a change another party made since its last handler.
        if let Some(current) = world.online.get(&player.name) {
            player = current.clone();
        }

        // The connection is gone: no client receives RecvSpcGetItem lines.
        let _ = assistant_statistics::drain_receipts(&mut player, &mut world);
        player = world.player_with_assistant_statistics(&player);

        crate::direct_trade::cancel_for(&mut world, &player.name, "partner-unavailable");
        world.owners.linked.remove(&player.name);
        world.session_views.remove(&player.name);
        world.mailboxes.close_link_lanes(&player.name);
        world.assistant_runtimes.remove(&player.name);
        world.assistant_navigations.remove(&player.name);
        world.assistant_exchanges.remove(&player.name);
            world.task_dialogues.remove(&player.name);
        world.client_script_variables.remove(&player.name);
        // 欧冶子's window and an unkept 洗练 roll are transient (world.rs):
        // the connection that opened them is gone.
        world.equipment_upgrade_windows.remove(&player.name);
        world.equipment_refine_pending.remove(&player.name);
        world.ambassador_dialogues.remove(&player.name);
        world.item_receipt_line_watermarks.remove(&player.name);
        world.disassociate_source_player(&player.name);
        world.online.insert(player.name.clone(), player.clone());
        // The character stays in the simulation, but it no longer owns a
        // client session. Friend presence follows the connection, not
        // world residency, and must be pushed immediately to every observer.
        world.publish_friend_status(&player.name);
        social_notices::publish_partner_presence(&world, &player, false);
        world.clear_friend_invites_for(&player.name);
        world.owners.parked.insert(
            player.name.clone(),
            engine_session::online::Parked {
                account: account.to_string(),
                state: crate::world::ManagedCharacterHandle {
                    actor_token: actor_token.clone(),
                    claim_token: None,
                    command_tx,
                },
            },
        );
    }

    let world_for_actor = world.clone();
    let storage_url = storage_url.to_string();
    let account = account.to_string();
    tokio::spawn(async move {
        run_managed_character(
            world_for_actor,
            storage_url,
            account,
            actor_token,
            player,
            revision,
            combat_reward_rx,
            remote_recall_rx,
            command_rx,
            until,
        )
        .await;
    });
    Ok(())
}

/// How long a character parked by a takeover waits for the newer login to
/// take it back before it is saved and released.
pub(crate) const TAKEOVER_DETACH_GRACE: Duration = Duration::from_secs(60);

/// How long everybody asked to save and release their parked character may
/// take.
pub(super) const RELEASE_LIMIT: Duration = Duration::from_secs(5);

/// A newer login of this account is about to choose `selected`: save and
/// release the account's other characters parked by a takeover first (one
/// account plays one character).
pub(crate) async fn release_detached_characters(
    world: &SharedWorld,
    account: &str,
    selected: &str,
) {
    release_parked(world, |name, owner| owner == account && name != selected).await;
}

/// Save and release the parked characters that `whose` (character, account)
/// picks and no login is taking back.
pub(crate) async fn release_parked(world: &SharedWorld, whose: impl Fn(&str, &str) -> bool) {
    let released = {
        let world = world.lease().await;
        let parked = world.owners.parked.iter();
        parked
            .filter(|(name, managed)| {
                managed.claim_token.is_none() && whose(name, &managed.account)
            })
            .filter_map(|(_, managed)| {
                let (response, released) = tokio::sync::oneshot::channel();
                let command = crate::world::ManagedCharacterCommand::Release { response };
                managed.command_tx.try_send(command).ok().map(|()| released)
            })
            .collect::<Vec<_>>()
    };
    let all = async {
        for released in released {
            let _ = released.await;
        }
    };
    if tokio::time::timeout(RELEASE_LIMIT, all).await.is_err() {
        tracing::warn!("a parked character was not released in time");
    }
}

pub(super) async fn managed_character_still_active(
    world: &SharedWorld,
    player_name: &str,
    actor_token: &str,
) -> bool {
    world_job::on_world(world, |job_world| {
        managed_character_still_active_in(&mut *job_world, player_name, actor_token)
    })
    .await
}

/// [`managed_character_still_active`] on the world itself (inside a world job).
pub(super) fn managed_character_still_active_in(
    world: &mut crate::world::World,
    player_name: &str,
    actor_token: &str,
) -> bool {
    world
        .owners
        .parked
        .get(player_name)
        .is_some_and(|managed| managed.actor_token == actor_token)
}

pub(super) async fn expire_managed_character(
    world: &SharedWorld,
    account: &str,
    actor_token: &str,
    revision: &mut i64,
    player: &PlayerState,
) -> bool {
    let mut world = world.lease().await;
    let eligible = world
        .owners
        .parked
        .get(&player.name)
        .is_some_and(|managed| {
            managed.account == account
                && managed.actor_token == actor_token
                && managed.claim_token.is_none()
        });
    if !eligible {
        return false;
    }
    let mut committed = player.clone();
    world.managed_run_payer_leaves(&player.name);
    // No client link remains for RecvSpcGetItem lines.
    let _ = assistant_statistics::drain_receipts(&mut committed, &mut world);
    let released = player_for_disconnect_save(&world, &committed);
    // The save is queued and the character leaves in one job: a login loads
    // it only after the saves queued so far are written.
    world.snapshot_player_nonblocking(account, revision, &released);
    world.owners.parked.remove(&player.name);
    cleanup_offline_session_in(&mut world, account, player);
    tracing::info!(
        character = %player.name,
        "parked character saved and released"
    );
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_managed_character(
    world: SharedWorld,
    storage_url: String,
    account: String,
    actor_token: String,
    mut player: PlayerState,
    mut revision: i64,
    mut combat_reward_rx: tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent>,
    mut remote_recall_rx: tokio::sync::mpsc::Receiver<crate::world::RemoteRecallSessionEvent>,
    mut command_rx: tokio::sync::mpsc::Receiver<crate::world::ManagedCharacterCommand>,
    until: std::time::Instant,
) {
    let clock = world.simulation_clock().clone();
    let (mut map_rx, mut visibility) = {
        let mut world = world.lease().await;
        world.ensure_map_populated(&player.map);
        let view = world.client_view(&player.map, player.x, player.y);
        let npcs = world.visible_entities_in(&player.map, &view, &player.name);
        let items = world.visible_floor_items_at(&player.map, player.x, player.y);
        (
            world.maps.get(&player.map).map(|map| map.subscribe()),
            SessionVisibility::new_with_items(&player.name, &player.map, view, &npcs, &items),
        )
    };
    // The view rests in the world between handlers (stage 3c,
    // `world::SessionView`), like a session's.
    crate::world::start_view(&world, &player, &mut visibility, &mut map_rx).await;
    // No client is attached: what the handlers queue for it is dropped
    // every turn.
    let mut writer = Out::new();
    let mut effect_tick_deadline = next_effect_tick_deadline(&world, clock.as_ref()).await;
    // 日志 keeps recording while the character is parked (no client to push to).
    let mut log_watch = crate::player_log::PlayerLogWatch::new(&player);
    let mut seen = world_job::turn::Seen::default();

    loop {
        writer.clear();
        if !managed_character_still_active(&world, &player.name, &actor_token).await {
            return;
        }
        // Another player may have changed the character since its last turn.
        world_job::turn::refresh(&world, &mut player, &mut seen, &mut revision);
        log_watch.observe(&mut player);
        // Nobody took it back in time.
        if std::time::Instant::now() >= until
            && expire_managed_character(
                &world,
                &account,
                &actor_token,
                &mut revision,
                &player,
            )
            .await
        {
            return;
        }

        tokio::select! {
            biased;
            Some(command) = command_rx.recv() => {
                world_job::turn::refresh(&world, &mut player, &mut seen, &mut revision);
                match command {
                    crate::world::ManagedCharacterCommand::Takeover {
                        claim_token,
                        response,
                    } => {
                        let valid_claim = world
                            .lease()
                            .await
                            .owners.parked
                            .get(&player.name)
                            .is_some_and(|managed| {
                                managed.actor_token == actor_token
                                    && managed.claim_token.as_deref()
                                        == Some(claim_token.as_str())
                            });
                        if !valid_claim {
                            continue;
                        }
                        let transfer = crate::world::ManagedCharacterTransfer {
                            player,
                            revision,
                            combat_reward_rx,
                            remote_recall_rx,
                        };
                        match response.send(transfer) {
                            Ok(()) => return,
                            Err(returned) => {
                                player = returned.player;
                                revision = returned.revision;
                                combat_reward_rx = returned.combat_reward_rx;
                                remote_recall_rx = returned.remote_recall_rx;
                                let mut world = world.lease().await;
                                if let Some(managed) =
                                    world.owners.parked.get_mut(&player.name)
                                {
                                    if managed.actor_token == actor_token
                                        && managed.claim_token.as_deref()
                                            == Some(claim_token.as_str())
                                    {
                                        managed.claim_token = None;
                                    }
                                }
                            }
                        }
                    }
                    crate::world::ManagedCharacterCommand::Release { response } => {
                        let released = expire_managed_character(
                            &world,
                            &account,
                            &actor_token,
                            &mut revision,
                            &player,
                        )
                        .await;
                        let _ = response.send(released);
                        if released {
                            return;
                        }
                    }
                }
            }
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(until)) => {}
            _ = wait_for_effect_tick(clock.as_ref(), effect_tick_deadline) => {
                effect_tick_deadline += Duration::from_secs(1);
                world_job::turn::in_one_go("a parked character's turn", async {
                    world_job::turn::begin(
                        &world,
                        &mut player,
                        &mut seen,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                    item_ledger::work_starts(&player.name, Kind::Timer.into());
                    if let Err(error) = advance_effect_tick(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut writer,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!(
                            character = %player.name,
                            %error,
                            "parked character's one-second timer failed"
                        );
                    }
                    {
                        let mut world = world.lease().await;
                        if world
                            .owners.parked
                            .get(&player.name)
                            .is_some_and(|managed| managed.actor_token == actor_token)
                        {
                            world.online.insert(player.name.clone(), player.clone());
                        }
                    }
                    world_job::turn::end(
                        &world,
                        &player,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                })
                .await;
            }
            Some(event) = combat_reward_rx.recv() => {
                world_job::turn::in_one_go("a parked character's turn", async {
                    world_job::turn::begin(
                        &world,
                        &mut player,
                        &mut seen,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                    item_ledger::work_starts(&player.name, causes::of_combat(&event));
                    if let Err(error) = advance_combat_event(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        event,
                    ).await {
                        tracing::warn!(character = %player.name, %error, "managed combat reward failed");
                    }
                    world_job::turn::end(
                        &world,
                        &player,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                })
                .await;
            }
            Some(event) = remote_recall_rx.recv() => {
                world_job::turn::in_one_go("a parked character's turn", async {
                    world_job::turn::begin(
                        &world,
                        &mut player,
                        &mut seen,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                    let cause = causes::of_recall(&event).into();
                    item_ledger::work_starts(&player.name, cause);
                    let delivered = deliver_remote_recall_event(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &mut writer,
                        &mut map_rx,
                        &mut visibility,
                        event,
                    ).await;
                    if let Err(error) = delivered {
                        tracing::warn!(character = %player.name, %error, "managed remote-owner event failed");
                    }
                    world_job::turn::end(
                        &world,
                        &player,
                        &mut revision,
                        &mut visibility,
                        &mut map_rx,
                    );
                })
                .await;
            }
        }
    }
}

