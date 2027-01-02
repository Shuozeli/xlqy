use super::*;

pub(super) enum AuthenticatedInput {
    Client(xlqy3_shared::models::C2sMsg),
    Assistant(xlqy3_shared::models::C2sMsg),
    AssistantExchangeScript(&'static str),
    SourceSleep,
    ScreenFadeDeadline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommandOrigin {
    Client,
    Assistant,
}


pub async fn handle_authenticated_msg(
    msg: xlqy3_shared::models::C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    if assistant_control::is_toggle(&msg) {
        return Box::pin(assistant_control::handle(
            msg,
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
        ))
        .await;
    }
    // `handle_authenticated_input` intentionally owns the complete command
    // transaction surface and is therefore a very large async state machine.
    // Keep it on the heap so each socket/test caller does not need that full
    // state machine on its thread stack.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::Client(msg),
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}

pub(crate) async fn handle_source_sleep_timer(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // This is the same complete transactional state machine used by ordinary
    // authenticated input. Keep it behind the same heap boundary so merely
    // enabling a pending source Sleep timer does not embed that large future
    // in every socket session's `tokio::select!` stack frame.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::SourceSleep,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}

pub(crate) async fn handle_screen_fade_timer(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // Screen-fade continuation shares the large authenticated transaction
    // machine too. Boxing it here keeps the rare task continuation from
    // inflating every unrelated connection future on the runtime stack.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::ScreenFadeDeadline,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}


pub(super) async fn handle_authenticated_input(
    input: AuthenticatedInput,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if let AuthenticatedInput::Client(command) = &input {
        let friend_command = match command {
            C2sMsg::FriendDecision { requester, accept } => Some(C2sMsg::FriendDecision {
                requester: requester.clone(),
                accept: *accept,
            }),
            C2sMsg::FriendRemove { name } => Some(C2sMsg::FriendRemove { name: name.clone() }),
            _ => None,
        };
        if let Some(friend_command) = friend_command {
            return handle_authoritative_friend_command(
                friend_command,
                account,
                revision,
                player,
                world,
                writer,
            )
            .await;
        }
    }
    if let AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TradeCommand {
        command,
        target_id,
        partner_name,
        bag_slot,
        offer_slot,
        gold,
    }) = &input
    {
        return handle_direct_trade_command(
            account,
            revision,
            player,
            world,
            writer,
            *command,
            target_id.clone(),
            partner_name.clone(),
            *bag_slot,
            *offer_slot,
            *gold,
        )
        .await;
    }
    if let AuthenticatedInput::Client(msg) | AuthenticatedInput::Assistant(msg) = &input {
        let active_trade = world.lease().await.direct_trades.is_in_trade(&player.name);
        if active_trade && direct_trade_blocks_client_command(msg) {
            return send_direct_trade_reason(world, writer, &player.name, "", "trade-active").await;
        }
    }
    let input = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TopTenRequest { category }) => {
            if category == crate::dungeon::TOWER_TOP_TEN_CATEGORY {
                let rows =
                    world_job::on_world(world, |world| instance::tower_ranking_in(world)).await;
                let page = [S2cMsg::TopTen { category, rows }];
                return write_s2c_messages(writer, &page);
            }
            if category > crate::ranking::EQUIP_COLLECTION {
                tracing::warn!(
                    character = %player.name,
                    category,
                    "ignoring invalid top-ten category"
                );
                return Ok(());
            }
            if category == crate::ranking::WEALTH {
                // What somebody owns is nobody else's business (owner,
                // 2026-12-26). Clients before 3.0.1 still have the page.
                let rows = Vec::new();
                return write_s2c_messages(writer, &[S2cMsg::TopTen { category, rows }]);
            }
            if category == 5 {
                let rows = world_job::on_world(world, |job_world| {
                    crate::ranking::guild_rows(&job_world.guilds)
                })
                .await;
                send!(writer, S2cMsg::TopTen { category, rows });
                return Ok(());
            }
            let cached = world_job::on_world(world, |job_world| {
                job_world.ranking_cache.populated.then(|| {
                    job_world
                        .ranking_cache
                        .categories
                        .get(&category)
                        .cloned()
                        .unwrap_or_default()
                })
            })
            .await;
            if let Some(rows) = cached {
                send!(writer, S2cMsg::TopTen { category, rows });
                return Ok(());
            }
            // Cache not populated yet (e.g. passive unit test): read storage off-thread.
            let storage_url = storage_url.to_owned();
            world.lease().await.ask_storage(
                &player.name,
                move || db::active_players_with_v3(&storage_url),
                move |world, _, res| {
                    let messages = match res {
                        Ok(db_rows) => {
                            let now_ms = world.simulation_clock.unix_time_ms();
                            let week_id = crate::dungeon::week_id_for_day(
                                crate::dungeon::local_day_at(now_ms),
                            );
                            let entries = crate::ranking::overlay_online_snapshot(db_rows, world);
                            let rows = match category {
                                crate::ranking::CENTRAL_CHINA_KILLS => {
                                    crate::ranking::central_china_kill_rows(&entries, week_id)
                                }
                                crate::ranking::EQUIP_COLLECTION => {
                                    crate::ranking::equip_collection_rows(&entries)
                                }
                                _ => {
                                    let players: Vec<PlayerState> =
                                        entries.into_iter().map(|e| e.player).collect();
                                    crate::ranking::player_rows(&players, category)
                                }
                            };
                            vec![S2cMsg::TopTen { category, rows }]
                        }
                        Err(error) => {
                            tracing::warn!(%error, "a ranking page could not read storage");
                            Vec::new()
                        }
                    };
                    crate::world::StepReply {
                        messages,
                        changed: false,
                    }
                },
            );
            return Ok(());
        }
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        }) => {
            return handle_vending_purchase(
                account,
                revision,
                player,
                world,
                writer,
                seller_id,
                slot,
                quantity,
                expected_unit_price,
            )
            .await;
        }
        other => other,
    };
    let ScriptTurnPreflight {
        source_script_before,
        source_drop_before,
        deleted_character_counts,
        active_character_names,
    } = prepare_script_turn_preflight(&input, player, world).await;
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let task_transition_before = player.task_state.transition_seq;
    let mut response = Out::new();
    let mut publications = Vec::new();
    let mut teleport_publications = Vec::new();
    let mut session_teleport_publications = Vec::new();
    let mut floor_pickup_publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut task_dialogue_publications = Vec::new();
    let mut task_world_publications = Vec::new();
    let mut task_database_actions = Vec::new();
    let result = match input {
        AuthenticatedInput::Client(msg) => {
            Box::pin(handle_msg_inner(
                msg,
                CommandOrigin::Client,
                player,
                world,
                &mut response,
                map_rx,
                visibility,
                &mut publications,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut floor_pickup_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            ))
            .await
        }
        AuthenticatedInput::Assistant(msg) => {
            Box::pin(handle_msg_inner(
                msg,
                CommandOrigin::Assistant,
                player,
                world,
                &mut response,
                map_rx,
                visibility,
                &mut publications,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut floor_pickup_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            ))
            .await
        }
        AuthenticatedInput::AssistantExchangeScript(script_id) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    execute_source_detached_client_script_in(
                        script_id,
                        "assistant-exchange",
                        player,
                        job_world,
                        visibility,
                        &mut response,
                        &mut teleport_publications,
                        &mut session_teleport_publications,
                        &mut player_state_publications,
                        &mut task_dialogue_publications,
                        &mut task_world_publications,
                        &deleted_character_counts,
                        &active_character_names,
                        &mut task_database_actions,
                    )
                })
            })
            .await
        }
        AuthenticatedInput::SourceSleep => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    handle_source_sleep_inner_in(
                        player,
                        job_world,
                        &mut response,
                        visibility,
                        &mut teleport_publications,
                        &mut session_teleport_publications,
                        &mut player_state_publications,
                        &mut task_dialogue_publications,
                        &mut task_world_publications,
                        &deleted_character_counts,
                        &active_character_names,
                        &mut task_database_actions,
                    )
                })
            })
            .await
        }
        AuthenticatedInput::ScreenFadeDeadline => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    handle_screen_fade_deadline_inner_in(
                        player,
                        job_world,
                        &mut response,
                        visibility,
                        &mut teleport_publications,
                        &mut session_teleport_publications,
                        &mut player_state_publications,
                        &mut task_dialogue_publications,
                        &mut task_world_publications,
                        &deleted_character_counts,
                        &active_character_names,
                        &mut task_database_actions,
                    )
                })
            })
            .await
        }
    };
    if let Err(error) = result {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        return Err(error);
    }
    // 活跃度: a finished 循环任务 raised `Day/循环活动` inside this command.
    {
        // A world job (stage 3a, `session::world_job`).
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                let today = crate::rewards::session::today(&world);
                crate::rewards::reconcile_cycle(player, world.data.goals.as_deref(), today);
            })
        })
        .await;
    }

    let (objective_result, party_members) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                let result = world
                    .data
                    .task_objectives
                    .materialize_item_requirements(player, &world.data.items)
                    .and_then(|_| {
                        world
                            .data
                            .task_objectives
                            .materialize_timer_requirements(player)
                    });
                let party_members = world
                    .parties
                    .find_by_member(&player.name)
                    .map(|party| party.members().len())
                    .unwrap_or(0);
                (result, party_members)
            })
        })
        .await;
        job_result
    };
    let objective_result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            objective_result
                .and_then(|_| crate::task_objectives::reconcile_item_progress(player))
                .and_then(|_| crate::task_objectives::reconcile_source_kill_counters(player))
                .and_then(|_| {
                    crate::task_objectives::reconcile_party_progress(player, party_members)
                })
        })
    })
    .await;
    if let Err(error) = objective_result {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        return Err(error);
    }
    let task_data =
        world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data)).await;
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != task_transition_before,
    ) {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        return Err(error);
    }

    // 邮箱: a reward mail arrived during this command (通天塔 floor, 扫荡 or
    // weekly settlement): push the status so the HUD button starts blinking.
    if player.mailbox.next_id != before.mailbox.next_id {
        response.push(Outgoing::Encoded(crate::mailbox::status_frame(
            player,
            xlqy3_shared::mailbox::MailboxResult::Ok,
            String::new(),
        )));
    }

    let mut restore_names = Vec::new();
    let mut rename_targets = Vec::new();
    for action in task_database_actions.drain(..) {
        match action {
            crate::task_ir::TaskDatabaseAction::RestoreCharacter { name } => {
                restore_names.push(name);
            }
            crate::task_ir::TaskDatabaseAction::RenamePlayer { new_name } => {
                rename_targets.push(new_name);
            }
        }
    }
    let identity_target = if rename_targets.len() == 1 {
        Some(rename_targets.remove(0))
    } else {
        None
    };
    let identity_error = if !rename_targets.is_empty() {
        Some(anyhow::anyhow!(
            "one authenticated command staged more than one player rename"
        ))
    } else if identity_target.is_some() && !restore_names.is_empty() {
        Some(anyhow::anyhow!(
            "player rename cannot share a command with character restoration"
        ))
    } else if let Some(new_name) = identity_target.as_deref() {
        if new_name.is_empty()
            || !crate::task_ir::source_valid_task_string_value(new_name)
            || !world
                .lease()
                .await
                .character_names
                .can_rename(&before.name, new_name)
        {
            Some(anyhow::anyhow!(
                "player rename target is invalid, unchanged, or already active"
            ))
        } else {
            None
        }
    } else {
        None
    };
    if let Some(error) = identity_error {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        return Err(error);
    }
    if let Some(new_name) = identity_target.as_deref() {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                let former = std::mem::replace(&mut player.name, new_name.to_string());
                player.former_names.push(former);
            })
        })
        .await;
        // Any ordinary player-state publication still carries the old
        // name-key. The identity publication installs the complete committed
        // state and emits the source remove/append projection instead.
        player_state_publications.clear();
        response.push(Outgoing::Message(S2cMsg::PlayerRenamed {
            old_name: before.name.clone(),
            new_name: new_name.to_string(),
            self_renamed: true,
        }));
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            rollback_authenticated_turn(
                world,
                player,
                &before,
                &publications,
                &floor_pickup_publications,
                &task_dialogue_publications,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            return Err(error.into());
        }
    };
    let actor_changed = after_durable != before_durable;
    let remote_recall_intents = take_remote_recall_intents(&mut task_world_publications);
    let remote_teammate_mutation_intents =
        take_remote_teammate_mutation_intents(&mut task_world_publications);
    let required_remote_teammate_targets =
        required_remote_teammate_mutation_targets(&remote_teammate_mutation_intents);
    let remote_client_team_variable_intents =
        take_remote_client_team_variable_intents(&mut task_world_publications);
    let global_item_intents = take_global_item_intents(&mut task_world_publications);
    let pre_task_travel_publications =
        take_pre_task_travel_publications(&mut task_world_publications);
    let remote_owner_family_count = usize::from(!remote_recall_intents.is_empty())
        + usize::from(!remote_teammate_mutation_intents.is_empty())
        + usize::from(!remote_client_team_variable_intents.is_empty())
        + usize::from(!global_item_intents.is_empty())
        + usize::from(identity_target.is_some());
    if remote_owner_family_count > 1 {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        anyhow::bail!("distinct remote-owner action families cannot share one command");
    }
    if remote_owner_family_count != 0 && !restore_names.is_empty() {
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        anyhow::bail!("remote owner mutation cannot share a command with character restoration");
    }
    let prepared_identity_rename = if let Some(new_name) = identity_target.as_deref() {
        match prepare_identity_rename(&before, new_name, world).await {
            Ok(prepared) => prepared,
            Err(error) => {
                rollback_authenticated_turn(
                    world,
                    player,
                    &before,
                    &publications,
                    &floor_pickup_publications,
                    &task_dialogue_publications,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                return Err(error);
            }
        }
    } else {
        None
    };
    let prepared_remote_recalls =
        match prepare_remote_recall_intents(player, world, &mut response, remote_recall_intents)
            .await
        {
            Ok(prepared) => prepared,
            Err(error) => {
                rollback_authenticated_turn(
                    world,
                    player,
                    &before,
                    &publications,
                    &floor_pickup_publications,
                    &task_dialogue_publications,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                return Err(error);
            }
        };
    let prepared_remote_teammate_mutations = match prepare_remote_teammate_mutation_intents(
        &before,
        world,
        remote_teammate_mutation_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recalls(prepared_remote_recalls);
            rollback_authenticated_turn(
                world,
                player,
                &before,
                &publications,
                &floor_pickup_publications,
                &task_dialogue_publications,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            return Err(error);
        }
    };
    if missing_required_remote_teammate_mutation_target(
        &required_remote_teammate_targets,
        &prepared_remote_teammate_mutations,
    ) {
        // Pair creation is indivisible. A target that vanishes or rejects
        // after the VM snapshot rolls the whole actor command and interpreter
        // state back, but is a source-silent no-op rather than a disconnect.
        reject_remote_recalls(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        rollback_authenticated_turn(
            world,
            player,
            &before,
            &publications,
            &floor_pickup_publications,
            &task_dialogue_publications,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        // A script that goes on after a fade or a sleep is back in front of
        // the same step, and its timer has run out: it ends here.
        let told = crate::world::task_dialogues::step_refused(world, &player.name).await;
        return write_s2c_messages(writer, &told);
    }
    resolve_remote_teammate_audits(
        &mut task_world_publications,
        &prepared_remote_teammate_mutations,
    );
    let prepared_remote_client_team_variables = match prepare_remote_client_team_variable_intents(
        player,
        world,
        remote_client_team_variable_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recalls(prepared_remote_recalls);
            reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
            rollback_authenticated_turn(
                world,
                player,
                &before,
                &publications,
                &floor_pickup_publications,
                &task_dialogue_publications,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            return Err(error);
        }
    };
    let prepared_global_items =
        match prepare_global_item_intents(player, world, &global_item_intents).await {
            Ok(prepared) => prepared,
            Err(error) => {
                reject_remote_recalls(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                rollback_authenticated_turn(
                    world,
                    player,
                    &before,
                    &publications,
                    &floor_pickup_publications,
                    &task_dialogue_publications,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                return Err(error);
            }
        };
    let global_item_audits =
        match global_item_audit_actions(&global_item_intents, &prepared_global_items) {
            Ok(actions) => actions,
            Err(error) => {
                reject_remote_recalls(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                reject_global_item_proposals(prepared_global_items);
                rollback_authenticated_turn(
                    world,
                    player,
                    &before,
                    &publications,
                    &floor_pickup_publications,
                    &task_dialogue_publications,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                return Err(error);
            }
        };
    if !global_item_audits.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: global_item_audits,
        });
    }
    let mut remote_teammate_player_publications = Vec::new();
    let mut player_identity_publication = None;
    if let Some(new_name) = identity_target.as_deref() {
        reject_remote_recalls(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        reject_global_item_proposals(prepared_global_items);
        commit_identity_rename(
            world,
            account,
            revision,
            &before.name,
            player,
            prepared_identity_rename,
        )
        .await;
        player_identity_publication = Some(PlayerIdentityPublication {
            old_name: before.name.clone(),
            new_name: new_name.to_string(),
            player: Box::new(player.clone()),
        });
    } else if !prepared_global_items.is_empty() {
        reject_remote_recalls(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        commit_global_item_proposals(
            world,
            account,
            revision,
            player,
            actor_changed,
            prepared_global_items,
        )
        .await;
    } else if !prepared_remote_recalls.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        commit_remote_recalls(
            world,
            account,
            revision,
            player,
            actor_changed,
            prepared_remote_recalls,
        )
        .await;
    } else if !prepared_remote_teammate_mutations.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        remote_teammate_player_publications = commit_remote_teammate_mutation_proposals(
            world,
            account,
            revision,
            player,
            actor_changed,
            prepared_remote_teammate_mutations,
        )
        .await;
    } else if !prepared_remote_client_team_variables.is_empty() {
        commit_remote_client_team_variable_proposals(
            world,
            account,
            revision,
            player,
            actor_changed,
            prepared_remote_client_team_variables,
        )
        .await;
    } else {
        let mut world = world.lease().await;
        if actor_changed {
            world.snapshot_player_nonblocking(account, revision, player);
        }
        if !restore_names.is_empty() {
            world.restore_characters(restore_names);
            world.answer_after_saves(std::slice::from_ref(&player.name));
        }
    }
    if let Some(publication) = player_identity_publication.as_ref() {
        visibility.rename_viewer(&publication.old_name, &publication.new_name);
    }
    // RunTask can update PlayerState after the dialogue VM produced its
    // connection-local variable snapshot. Merge the committed durable values
    // into that publication before it replaces the live table. Continuing
    // client VMs receive the same NM_TASK_VAR-equivalent overlay.
    for publication in &mut task_dialogue_publications {
        publication.synchronize_durable_variables(player);
    }
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_teleport_publications {
        publication.publish(map_rx, visibility);
    }
    for publication in publications {
        publication.publish(world).await;
    }
    for publication in pre_task_travel_publications {
        publication.publish(world).await;
    }
    for publication in teleport_publications {
        publication.publish(world).await;
    }
    for publication in floor_pickup_publications {
        publication.publish(world).await;
    }
    for mut publication in player_state_publications {
        publication.adopt_committed(player);
        publication.publish(&before, world).await;
    }
    for publication in remote_teammate_player_publications {
        publication.publish(world).await;
    }
    for publication in task_dialogue_publications {
        publication.publish(world).await;
    }
    for publication in task_world_publications {
        publication.publish(world).await;
    }
    if let Some(publication) = player_identity_publication {
        publication.publish(world).await;
    }
    // Transactions and their publications are committed now. Counting earlier
    // would include rolled-back grants; writing later could miss a disconnect.
    let receipts = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let receipts = assistant_statistics::drain_receipts(player, &mut *w);
            if receipts.statistics_changed {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            receipts
        })
    })
    .await;
    let write_result = receipts.deliver(writer).await;
    // The command committed: its 福利 grants become ledger rows.
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            crate::rewards::session::flush_pending_grants_in(player, job_world)
        })
    })
    .await;
    write_result?;
    Ok(())
}

