use super::*;

/// Deliver a committed recall to the target, then switch its private map
/// subscription and publish observer membership even if the socket write
/// itself fails. This mirrors the ordinary authenticated teleport boundary.
pub(crate) async fn deliver_remote_recall_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    event: crate::world::RemoteRecallSessionEvent,
) -> Result<()> {
    match event {
        crate::world::RemoteRecallSessionEvent::Operations(event) => {
            Box::pin(operations::deliver_event(
                account, revision, player, world, writer, event,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::PvpKill(credit) => {
            Box::pin(pvp::deliver_kill_credit(
                account, revision, player, world, writer, map_rx, visibility, credit,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::Dungeon(event) => {
            Box::pin(instance::deliver_dungeon_event(
                account, revision, player, world, writer, map_rx, visibility, event,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::TimedRealmExit(event) => {
            Box::pin(deliver_timed_realm_exit(
                account, revision, player, world, writer, map_rx, visibility, event,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::GuildProjection(event) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.guild_name = event.guild_name;
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.guild_place = event.guild_place;
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.guild_title = event.guild_title;
                })
            })
            .await;
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                world.online.insert(player.name.clone(), player.clone());
                world.snapshot_player_nonblocking(account, revision, player);
                Ok(())
            })
            .await;
            job_result
        }
    }
}


pub(super) fn take_remote_recall_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteRecallIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteRecall(intent) => intents.push(intent),
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

pub(super) fn take_remote_teammate_mutation_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteTeammateMutationIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteTeammateMutation(intent) => {
                    intents.push(intent);
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

pub(super) fn required_remote_teammate_mutation_targets(
    intents: &[crate::task_ir::TaskRemoteTeammateMutationIntent],
) -> HashSet<String> {
    intents
        .iter()
        .filter(|intent| {
            matches!(
                intent.mutation,
                crate::task_ir::TaskTeammateMutation::MakePartner
                    | crate::task_ir::TaskTeammateMutation::MakeMarry
                    | crate::task_ir::TaskTeammateMutation::BecomeMaster
                    | crate::task_ir::TaskTeammateMutation::ReleaseMaster
                    | crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantSourceItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantTaskItem { .. }
            )
        })
        .map(|intent| intent.target_name.clone())
        .collect()
}

pub(super) fn missing_required_remote_teammate_mutation_target(
    required_targets: &HashSet<String>,
    prepared: &[PreparedRemoteTeammateMutation],
) -> bool {
    if required_targets.is_empty() {
        return false;
    }
    let prepared_targets = prepared
        .iter()
        .map(|prepared| prepared.plan.target.name.as_str())
        .collect::<HashSet<_>>();
    required_targets
        .iter()
        .any(|target| !prepared_targets.contains(target.as_str()))
}

pub(super) fn resolve_remote_teammate_audits(
    publications: &mut Vec<TaskWorldPublication>,
    prepared: &[PreparedRemoteTeammateMutation],
) {
    let accepted_targets = prepared
        .iter()
        .map(|prepared| prepared.plan.target.name.as_str())
        .collect::<HashSet<_>>();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteTeammateAudits {
                    target_name,
                    audits,
                } => {
                    if accepted_targets.contains(target_name.as_str()) {
                        retained_actions.extend(audits.into_iter().map(|audit| {
                            crate::task_ir::TaskWorldAction::AuditLog {
                                category: audit.category,
                                actor: audit.actor,
                                text: audit.text,
                            }
                        }));
                    }
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
}

pub(super) fn take_remote_client_team_variable_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteClientTeamVariableIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteClientTeamVariable(intent) => {
                    intents.push(intent);
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

pub(super) fn take_global_item_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskGlobalItemIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::GlobalItem(intent) => intents.push(intent),
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

/// Split source actions around a task travel. Hosts validate that one VM
/// advance can stage at most one live-player barrier, so flattening here
/// preserves the complete source order without exposing the marker to
/// `World`.
pub(super) fn take_pre_task_travel_publications(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<TaskWorldPublication> {
    let Some(barrier) = publications
        .iter()
        .flat_map(|publication| publication.actions.iter())
        .position(|action| matches!(action, crate::task_ir::TaskWorldAction::TaskTravelBarrier))
    else {
        return Vec::new();
    };

    let mut actions = publications
        .drain(..)
        .flat_map(|publication| publication.actions)
        .collect::<Vec<_>>();
    debug_assert_eq!(
        actions
            .iter()
            .filter(|action| matches!(action, crate::task_ir::TaskWorldAction::TaskTravelBarrier))
            .count(),
        1
    );
    let after = actions.split_off(barrier + 1);
    let marker = actions.pop();
    debug_assert!(matches!(
        marker,
        Some(crate::task_ir::TaskWorldAction::TaskTravelBarrier)
    ));

    if !after.is_empty() {
        publications.push(TaskWorldPublication { actions: after });
    }
    if actions.is_empty() {
        Vec::new()
    } else {
        vec![TaskWorldPublication { actions }]
    }
}

pub(super) async fn append_remote_recall_failure(response: &mut Out, message: &str) -> Result<()> {
    if message.is_empty() {
        return Ok(());
    }
    write_s2c_messages(
        response,
        &[S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: message.to_string(),
        }],
    )
}

pub(super) async fn prepare_identity_rename(
    actor_before: &PlayerState,
    new_name: &str,
    world: &SharedWorld,
) -> Result<Option<PreparedIdentityRename>> {
    if actor_before.name == new_name {
        return Ok(None);
    }
    let mut tied: Vec<String> = Vec::new();
    for name in [
        &actor_before.partner,
        &actor_before.master,
        &actor_before.prentice,
    ] {
        if !name.is_empty() && *name != actor_before.name && !tied.contains(name) {
            tied.push(name.clone());
        }
    }
    if tied.is_empty() {
        return Ok(None);
    }
    // Whoever is away hears of the new name at the next login (`left_alone`).
    world_job::on_world(world, |world| {
        tied.retain(|name| {
            world.online.contains_key(name)
                && world.mailboxes.remote_recall.address(name).is_some()
                && world.process_player_account(name).is_some()
                && world.storage_revisions.contains_key(name)
        });
    })
    .await;
    Ok((!tied.is_empty()).then_some(PreparedIdentityRename { tied }))
}

pub(super) async fn commit_identity_rename(
    world: &SharedWorld,
    account: &str,
    revision: &mut i64,
    actor_old_name: &str,
    player: &PlayerState,
    prepared: Option<PreparedIdentityRename>,
) {
    world_job::on_world(world, |world| {
        let mut rows = vec![world.rows_to_save(account, revision, player)];
        for name in prepared.into_iter().flat_map(|prepared| prepared.tied) {
            let Some(other) = world.online.get_mut(&name) else {
                continue;
            };
            for tie in [&mut other.partner, &mut other.master, &mut other.prentice] {
                if tie == actor_old_name {
                    tie.clone_from(&player.name);
                }
            }
            world.mailboxes.messages.post(
                &name,
                S2cMsg::PlayerRenamed {
                    old_name: actor_old_name.to_owned(),
                    new_name: player.name.clone(),
                    self_renamed: false,
                },
            );
            rows.extend(world.changed_rows(&name));
        }
        world.save_renamed_character(account, actor_old_name, rows);
    })
    .await;
}

pub(super) async fn prepare_remote_recall_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    response: &mut Out,
    intents: Vec<crate::task_ir::TaskRemoteRecallIntent>,
) -> Result<Vec<PreparedRemoteRecall>> {
    let mut prepared = Vec::with_capacity(intents.len());
    let mut target_names = std::collections::HashSet::with_capacity(intents.len());
    for intent in intents {
        if intent.target_name == actor.name || !target_names.insert(intent.target_name.clone()) {
            append_remote_recall_failure(response, &intent.unavailable_message).await?;
            continue;
        }
        let planned = world_job::on_world(world, |world| {
            plan_remote_recall_in(world, &actor.name, &intent)
        })
        .await;
        let before = match planned {
            Ok(planned) => planned,
            Err(message) => {
                append_remote_recall_failure(
                    response,
                    if message.is_empty() {
                        &intent.unavailable_message
                    } else {
                        &message
                    },
                )
                .await?;
                continue;
            }
        };
        let mut target = before.clone();
        target.map = intent.destination_map;
        target.x = intent.destination_x;
        target.y = intent.destination_y;
        // The recall's EnterMap makes the source client DoStand.
        stand_after_enter_map(&mut target);
        prepared.push(PreparedRemoteRecall {
            recall: PlannedRemoteRecall {
                before,
                target,
                actor_name: actor.name.clone(),
                interaction_id: intent.interaction_id,
            },
        });
    }
    Ok(prepared)
}

/// The target's side of a source `SendSpcRecall`, checked on the world's
/// copy: the character as it is, or the
/// message the actor sees (empty: the intent's own "unavailable" line).
pub(super) fn plan_remote_recall_in(
    world: &crate::world::World,
    actor_name: &str,
    intent: &crate::task_ir::TaskRemoteRecallIntent,
) -> std::result::Result<PlayerState, String> {
    let name = &intent.target_name;
    // Only a character with an owner (a session or a parked actor) is
    // recalled, as before.
    world
        .mailboxes
        .remote_recall
        .address(name)
        .ok_or_else(String::new)?;
    let target = world.online.get(name).ok_or_else(String::new)?;
    world.process_player_account(name).ok_or_else(String::new)?;
    world.storage_revisions.get(name).ok_or_else(String::new)?;
    if let Some(message) = remote_recall_rejection_in(
        world,
        actor_name,
        target,
        &intent.policy,
        &intent.destination_map,
    ) {
        return Err(message);
    }
    Ok(target.clone())
}

/// Why `player` cannot be recalled under `policy` (an empty message uses the
/// intent's own line), or `None`.
pub(super) fn remote_recall_rejection_in(
    world: &crate::world::World,
    actor_name: &str,
    player: &PlayerState,
    policy: &crate::task_ir::TaskRemoteRecallPolicy,
    destination_map: &str,
) -> Option<String> {
    match policy {
        crate::task_ir::TaskRemoteRecallPolicy::RandomFate { actor_gender } => {
            (!world.maps.contains_key(destination_map)
                || player.gender == *actor_gender
                || !player.partner.is_empty()
                || !world
                    .maps
                    .get(&player.map)
                    .is_some_and(|map| map.pk_mode < 2))
            .then(|| xlqy3_shared::tr!("没有找到和你有缘分的人").to_string())
        }
        crate::task_ir::TaskRemoteRecallPolicy::NamedPlayer => {
            if !world
                .maps
                .get(destination_map)
                .is_some_and(|map| map.pk_mode < 2)
            {
                Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
            } else if !world
                .maps
                .get(&player.map)
                .is_some_and(|map| map.pk_mode < 2)
            {
                Some(xlqy3_shared::tr!("对方所在的地图不能召唤").into())
            } else if player.on_sale {
                Some(xlqy3_shared::tr!("不能召唤正在摆摊的角色").into())
            } else if crate::source_flags::active(player, crate::source_flags::PUNISH) {
                Some(xlqy3_shared::tr!("不能召唤正在流放的角色").into())
            } else {
                None
            }
        }
        crate::task_ir::TaskRemoteRecallPolicy::NamedRedPlayer => {
            if !world
                .maps
                .get(destination_map)
                .is_some_and(|map| map.pk_mode < 2)
            {
                Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
            } else if player.honor_v2 < crate::social::RED_NAME_VALUE {
                Some(xlqy3_shared::tr!("不能召唤白名的角色").into())
            } else if crate::source_flags::active(player, crate::source_flags::PUNISH) {
                Some(xlqy3_shared::tr!("不能召唤正在流放的角色").into())
            } else if !world
                .maps
                .get(&player.map)
                .is_some_and(|map| map.pk_mode < 2)
            {
                Some(xlqy3_shared::tr!("对方所在的地图不能召唤").into())
            } else {
                None
            }
        }
        crate::task_ir::TaskRemoteRecallPolicy::TeamMember { party_id } => {
            if !world
                .maps
                .get(destination_map)
                .is_some_and(|map| map.pk_mode < 2)
            {
                Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
            } else {
                let actor_party = world.parties.find_by_member(actor_name);
                let target_party = world.parties.find_by_member(&player.name);
                let same_live_party = actor_party.is_some_and(|party| {
                    crate::party::XlqyPartyExt::id_string(party) == *party_id
                        && party.leader() == actor_name
                }) && target_party
                    .is_some_and(|party| crate::party::XlqyPartyExt::id_string(party) == *party_id);
                (!same_live_party
                    || !world
                        .data
                        .source_portals
                        .source_recall_region_matches(destination_map, &player.map))
                .then(String::new)
            }
        }
    }
}

/// Nothing was asked of the targets: dropping the plans (and their holds on
/// the targets) is the rejection.
pub(super) fn reject_remote_recalls(prepared: Vec<PreparedRemoteRecall>) {
    drop(prepared);
}

pub(super) async fn commit_remote_recalls(
    world: &SharedWorld,
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    prepared: Vec<PreparedRemoteRecall>,
) {
    world_job::on_world(world, |world| {
        let mut rows = Vec::with_capacity(prepared.len() + 1);
        if actor_changed {
            rows.push(world.rows_to_save(account, revision, player));
        }
        for prepared in prepared {
            let name = prepared.recall.target.name.clone();
            apply_remote_recall_in(world, prepared.recall);
            rows.extend(world.changed_rows(&name));
        }
        world.save_together(rows);
    })
    .await;
}

/// A committed recall, in the world (stages 3a and 3c): the target's copy
/// and revision move together, its owner's view moves to the destination
/// (the owner takes it with its next handler), its client gets the recall
/// and the new map on its message lane, which the session reads before map
/// events, and the players on both maps see it leave and arrive.
pub(super) fn apply_remote_recall_in(world: &mut crate::world::World, recall: PlannedRemoteRecall) {
    let PlannedRemoteRecall {
        before,
        target,
        actor_name,
        interaction_id,
    } = recall;
    let name = target.name.clone();
    // A character that left meanwhile is already saved where it went.
    if !world.online.contains_key(&name) {
        return;
    }
    world.online.insert(name.clone(), target.clone());
    world.ensure_map_populated(&target.map);
    let Some(map) = world.maps.get(&target.map) else {
        tracing::error!(character = %name, map = %target.map, "recall destination map is unavailable");
        return;
    };
    let pk_mode = map.pk_mode;
    let subscription = map.subscribe();
    let view = world.client_view(&target.map, target.x, target.y);
    let npcs = world.visible_entities_at(&target.map, target.x, target.y, &name);
    let items = world.visible_floor_items_at(&target.map, target.x, target.y);
    let action = player_action_result(
        &target,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        &crate::world::player_entity_id(&actor_name),
        &format!("task-recall/{interaction_id}"),
        target.x,
        target.y,
        "",
        0,
        &target.map,
        "",
    );
    let enter_map = S2cMsg::EnterMap {
        map_id: target.map.clone(),
        x: target.x,
        y: target.y,
        direction: Some(target.move_direction),
        npcs: npcs.clone(),
        items: items.clone(),
        pk_mode,
        portals: world.data.source_portals.portal_markers(&target.map),
    };
    let motion_plans = npc_motion::plans_in(world, &target.map, &enter_map);
    world.start_session_view(
        &name,
        crate::world::SessionView {
            visibility: SessionVisibility::new_with_items(&name, &target.map, view, &npcs, &items),
            subscription: Some(subscription),
        },
    );
    for message in [action.clone(), enter_map].into_iter().chain(motion_plans) {
        world.mailboxes.messages.post(&name, message);
    }
    TeleportPublication {
        old_map: before.map.clone(),
        old_player: before,
        player: target,
        action,
    }
    .publish_in(world);
}

/// Deliver a forced exit from a shared timed secret realm (e.g. `灵材秘境`) on expiry:
/// cancels pending casts/gathering/dialogues, revives if dead, moves back to `杭州城`,
/// updates observers, and pushes a refreshed `S2cV3State` so the HUD badge clears.
#[allow(clippy::too_many_arguments)]
async fn deliver_timed_realm_exit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    event: crate::world::TimedRealmExitEvent,
) -> Result<()> {
    let advance = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            timed_realm_exit_in(account, revision, player, job_world, event)
        })
    })
    .await?;
    let exited = advance.session_publication.is_some();
    let write_result = write_s2c_messages(writer, &advance.messages);
    if exited {
        writer.push(Outgoing::v3_state());
    }
    if let Some(publication) = advance.session_publication {
        publication.publish(map_rx, visibility);
    }
    if let Some(publication) = advance.world_publication {
        publication.publish(world).await;
    }
    write_result
}

fn timed_realm_exit_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    event: crate::world::TimedRealmExitEvent,
) -> Result<RemoteRecallAdvance> {
    if player.map != event.from_map {
        return Ok(RemoteRecallAdvance::empty());
    }
    let before = player.clone();
    let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
    cancel_pending_skill_cast(player);
    stand_after_enter_map(player);
    player.pending_resource_action = None;
    let revived =
        event.revive && crate::death::revive_from_source_script_with_life_max(player, life_max);
    let closed_menu = crate::world::task_dialogues::end_for_travel(world, player);
    player.map = event.dest_map;
    player.x = event.dest_x;
    player.y = event.dest_y;

    let (view, npcs, items, pk_mode, destination_rx) = {
        world.ensure_map_populated(&player.map);
        world.snapshot_player_nonblocking(account, revision, player);
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("timed realm exit destination is not loaded"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            map.pk_mode,
            Some(map.subscribe()),
        )
    };
    let action = player_action_result(
        player,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        "timed-realm-exit",
        "",
        player.x,
        player.y,
        "",
        0,
        &player.map,
        "",
    );
    let portals = world.data.source_portals.portal_markers(&player.map);
    let enter_map = S2cMsg::EnterMap {
        map_id: player.map.clone(),
        x: player.x,
        y: player.y,
        direction: Some(player.move_direction),
        npcs: npcs.clone(),
        items: items.clone(),
        pk_mode,
        portals,
    };
    let motion_plans = npc_motion::plans_in(world, &player.map, &enter_map);
    let mut messages = vec![action.clone(), enter_map];
    messages.extend(motion_plans);
    if revived {
        messages.push(state_update_with(player, &world.data));
    }
    messages.extend(closed_menu);
    if !event.notice.is_empty() {
        messages.push(xlqy3_shared::chat_channel::system_text(event.notice));
    }
    Ok(RemoteRecallAdvance {
        messages,
        session_publication: Some(SessionTeleportPublication {
            map_rx: destination_rx,
            visibility: SessionVisibility::new_with_items(
                &player.name,
                &player.map,
                view,
                &npcs,
                &items,
            ),
        }),
        world_publication: Some(TeleportPublication {
            old_map: before.map.clone(),
            old_player: before,
            player: player.clone(),
            action,
        }),
    })
}

