use super::*;

pub(super) fn execute_source_item_use_in(
    intent: crate::inventory::ItemScriptUse,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    visibility: &SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    if crate::starter_pack::opens(&intent) {
        return open_starter_pack_in(&intent, player, world, writer, player_state_publications);
    }
    let item = &intent.selected_item.name;
    if let Some(refusal) = crate::travel_scrolls::refusal(player, world, item) {
        refuse_travel(player, writer, item, refusal);
        return Ok(());
    }
    if let Some((reason, message)) = crate::task_ir::exp_pill::refusal(player, &intent) {
        send!(
            writer,
            player_action_result(
                player,
                ActionKind::ItemUse,
                ActionResultKind::Rejected,
                "",
                "",
                0,
                0,
                &intent.selected_item.name,
                0,
                &player.map,
                reason,
            )
        );
        send!(writer, xlqy3_shared::chat_channel::refusal(message));
        return Ok(());
    }
    let script = {
        let ir = world
            .data
            .task_ir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
        ir.script(&intent.script_file).cloned()
    };

    let Some(script) = script else {
        tracing::warn!(
            player = %player.name,
            item = %intent.selected_item.name,
            script = %intent.script_file,
            "item script missing from task IR catalogue"
        );
        // `KsScript::Load` leaves `m_UseItem` intact when the file cannot be
        // opened, so SpcUseItem still consumes the selected item.
        let consumed = crate::inventory::consume_script_item(player, &intent)
            .map_err(|error| anyhow::anyhow!(error.0))?;
        send!(
            writer,
            player_action_result(
                player,
                ActionKind::ItemUse,
                ActionResultKind::Accepted,
                "",
                "",
                0,
                0,
                &consumed.name,
                u32::from(consumed.quantity),
                &player.map,
                "",
            )
        );
        send!(writer, inventory_update(player));
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    };

    let player_before_source = player.clone();
    let mut dialogue =
        crate::task_ir::TaskDialogueSession::new_item_script(&script, player, &intent)?;
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let advance = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                dialogue.apply_always_open_time_window_scripts(world.always_open_entry_scripts());
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
                if let Some(client_variables) =
                    world.client_script_variables.get(&player.name).cloned()
                {
                    dialogue.apply_connection_client_variables(&client_variables);
                }
                if let Some(screen_fade) = world
                    .owners
                    .linked
                    .get(&player.name)
                    .map(|active| active.screen_fade.clone())
                {
                    dialogue.apply_connection_screen_fade(&screen_fade);
                }
                if let Some(selection) = world
                    .owners
                    .linked
                    .get(&player.name)
                    .map(|active| active.dialogue_selection)
                {
                    dialogue.apply_connection_compact_selection(selection);
                }
                let crate::world::World {
                    data: game_data,
                    maps,
                    source_drops,
                    source_death_scripts,
                    ..
                } = &mut *world;
                let crate::world::GameData {
                    task_ir,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    source_portals,
                    passability,
                    source_flowers,
                    ..
                } = &**game_data;
                let ir = task_ir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
                dialogue.start_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    ir,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                )
            })
        })
    })??;
    let now_ms = world.simulation_clock.unix_time_ms();
    world.travel.used(&player.name, item, now_ms);
    let consumed = dialogue.item_was_consumed().unwrap_or(false);
    send!(
        writer,
        player_action_result(
            player,
            ActionKind::ItemUse,
            ActionResultKind::Accepted,
            "",
            "",
            0,
            0,
            &intent.selected_item.name,
            u32::from(consumed),
            &player.map,
            if consumed { "" } else { "item-script-retained" },
        )
    );

    let travel_changed = advance.effects.travel_changed;
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport_in(
            &player_before_source,
            player,
            &script.virtual_path,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )?;
    }
    if !advance.complete {
        if let Some(message) = advance.message {
            send!(writer, message);
        }
    }
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: None,
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!advance.complete).then_some(dialogue),
    });
    for message in task_mutation_messages_in(player, world, &advance.effects) {
        send!(writer, message);
    }
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if advance.mutated {
        send!(writer, crate::task_state::snapshot(player, &world.data));
    }
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

/// User decision 2026-11-18: the 新手大礼包 grants the starter pack
/// (crate::starter_pack) instead of running its source script. All or
/// nothing: a bag without room keeps the pack.
pub(super) fn open_starter_pack_in(
    intent: &crate::inventory::ItemScriptUse,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    let opened = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let rules = crate::starter_pack::mount::MountRules::from_world(&world)?;
                crate::starter_pack::open::open(player, &rules, intent, &mut rand::thread_rng())?
            })
        })
    })?;
    match opened {
        Ok(()) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemUse,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    &intent.selected_item.name,
                    1,
                    &player.map,
                    "",
                )
            );
            send!(writer, inventory_update(player));
            let now_ms = world.simulation_clock.unix_time_ms();
            if let Some(unlocked) = world.unlock_title(player, "starter_welcome", now_ms) {
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!(
                            "【称号解锁】获得称号「{}」！被动属性已生效，打开「称号图鉴」即可自由佩戴。",
                            unlocked.title_name
                        ),
                    }
                );
                writer.push(Outgoing::v3_state());
            }
            player_state_publications.push(PlayerStatePublication {
                player: player.clone(),
            });
        }
        Err(rejection) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemUse,
                    ActionResultKind::Rejected,
                    "",
                    "",
                    0,
                    0,
                    &intent.selected_item.name,
                    0,
                    &player.map,
                    rejection.reason(),
                )
            );
            send!(
                writer,
                xlqy3_shared::chat_channel::refusal(rejection.message())
            );
        }
    }
    Ok(())
}

pub(super) async fn complete_pending_item_use(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let Some(pending) = player.pending_item_use.as_ref() else {
        return Ok(());
    };
    if pending.ticks_remaining != 0 {
        return Ok(());
    }
    world.lease().await.because_for(&player.name, Kind::UseItem);

    let (source_script_before, source_drop_before) = {
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            {
                (
                    world.source_death_scripts.snapshot_state(),
                    world.source_drops.clone(),
                )
            }
        })
        .await;
        job_result
    };
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let task_transition_before = player.task_state.transition_seq;
    let pending = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player
                .pending_item_use
                .take()
                .expect("checked pending item use")
        })
    })
    .await;
    let intent = crate::inventory::ItemScriptUse {
        container: pending.container,
        slot: pending.slot,
        selected_item: pending.expected_item,
        script_file: pending.script_file,
        delay_ticks: 0,
    };
    let mut response = Out::new();
    let mut teleport_publications = Vec::new();
    let mut session_teleport_publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut task_dialogue_publications = Vec::new();
    let mut task_world_publications = Vec::new();
    let mut task_database_actions = Vec::new();
    let (deleted_character_counts, active_character_names) = {
        let world = world.lease().await;
        (
            world.character_names.deleted(),
            world.character_names.active(),
        )
    };

    if crate::source_flags::active(player, crate::source_flags::PUNISH) {
        send!(
            &mut response,
            rejected_player_action(player, ActionKind::ItemUse, "", "", "punished",)
        );
        send!(
            &mut response,
            xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("被流放过程中无法使用此物品"))
        );
    } else {
        let selected_valid = task_item_selection(player, &intent).is_some_and(|item| {
            !crate::inventory::is_expired(item, crate::inventory::source_local_day())
        });
        if !selected_valid {
            send!(
                &mut response,
                rejected_player_action(
                    player,
                    ActionKind::ItemUse,
                    "",
                    "",
                    "item-use-selection-changed",
                )
            );
        } else if let Err(error) = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                execute_source_item_use_in(
                    intent,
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
        {
            tracing::warn!(player = %player.name, %error, "delayed source item script rejected");
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    *player = before.clone();
                    player.pending_item_use = None;
                })
            })
            .await;
            response.clear();
            teleport_publications.clear();
            session_teleport_publications.clear();
            player_state_publications.clear();
            task_dialogue_publications.clear();
            task_world_publications.clear();
            task_database_actions.clear();
            send!(
                &mut response,
                rejected_player_action(player, ActionKind::ItemUse, "", "", "item-script-rejected",)
            );
        }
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
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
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
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        return Err(error);
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    restore_authenticated_player_in(player, &before, job_world)
                })
            })
            .await;
            return Err(error.into());
        }
    };
    let actor_changed = after_durable != before_durable;
    if task_database_actions.iter().any(|action| {
        matches!(
            action,
            crate::task_ir::TaskDatabaseAction::RenamePlayer { .. }
        )
    }) {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        anyhow::bail!("player rename is not reachable from a delayed source item");
    }
    let restore_names: Vec<String> = task_database_actions
        .iter()
        .filter_map(|action| match action {
            crate::task_ir::TaskDatabaseAction::RestoreCharacter { name } => Some(name.clone()),
            crate::task_ir::TaskDatabaseAction::RenamePlayer { .. } => None,
        })
        .collect();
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
        + usize::from(!global_item_intents.is_empty());
    if remote_owner_family_count > 1 {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        anyhow::bail!("distinct remote-owner action families cannot share one command");
    }
    if remote_owner_family_count != 0 && !restore_names.is_empty() {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        anyhow::bail!("remote owner mutation cannot share a command with character restoration");
    }
    let prepared_remote_recalls =
        match prepare_remote_recall_intents(player, world, &mut response, remote_recall_intents)
            .await
        {
            Ok(prepared) => prepared,
            Err(error) => {
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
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
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    restore_authenticated_player_in(player, &before, job_world)
                })
            })
            .await;
            return Err(error);
        }
    };
    if missing_required_remote_teammate_mutation_target(
        &required_remote_teammate_targets,
        &prepared_remote_teammate_mutations,
    ) {
        reject_remote_recalls(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        // Taken back with the rest, the use would try again without end.
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.pending_item_use = None;
            })
        })
        .await;
        let rejected =
            rejected_player_action(player, ActionKind::ItemUse, "", "", "item-script-rejected");
        send!(writer, rejected);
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
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    restore_authenticated_player_in(player, &before, job_world)
                })
            })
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
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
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
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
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
    if !prepared_global_items.is_empty() {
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

    // The server-owned state is committed and its storage snapshot is queued at
    // this point. Publish world and interpreter state even if the connection
    // disappears while releasing the buffered response.
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_teleport_publications {
        publication.publish(map_rx, visibility);
    }
    for publication in pre_task_travel_publications {
        publication.publish(world).await;
    }
    for publication in teleport_publications {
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
    Ok(())
}

