use super::*;

pub(super) fn preflight_source_task_reset_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    task_id: &str,
    expected_revision: u64,
) -> Result<crate::task_ir::IrScript> {
    let ir = world
        .data
        .task_ir
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
    let (_, script) = ir
        .reset_script_for_task(task_id)
        .ok_or_else(|| anyhow::anyhow!("task has no exact reset capability"))?;
    let completion_steps = world
        .data
        .task_objectives
        .completion_steps(task_id)
        .ok_or_else(|| anyhow::anyhow!("task reset has no selected definition"))?;
    crate::task_state::validate_source_reset(player, task_id, expected_revision, completion_steps)?;
    Ok(script.clone())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_source_task_reset_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    visibility: &SessionVisibility,
    task_id: &str,
    script: &crate::task_ir::IrScript,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let source_log_order_before = player.task_state.source_log_order.clone();
    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        script,
        format!("task-reset/{task_id}"),
        player,
    )?;
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let advance = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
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
                )?
            })
        })
    })?;
    anyhow::ensure!(
        advance.complete,
        "task reset script attempted to yield an interactive or delayed capability"
    );
    anyhow::ensure!(
        !advance.effects.travel_changed,
        "task reset script attempted an unsupported travel transition"
    );
    let removed =
        crate::task_state::finalize_source_reset(player, task_id, &source_log_order_before)?;
    // The next talk must not see the step that was just given up.
    synchronize_source_client_variables(world, player);

    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    let mutation_messages = task_mutation_messages_in(player, world, &advance.effects);
    for message in mutation_messages {
        send!(writer, message);
    }
    if advance.mutated || !removed.is_empty() {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    send!(writer, crate::task_state::snapshot(player, &world.data));
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

pub(super) const SOURCE_TASK_HINT_SCRIPT_ID: &str = "talk\\主角\\系统提示.txt";
pub(super) const SOURCE_CASH_SHOP_MENU_SCRIPT_ID: &str = "talk\\主角\\藏珍阁.txt";

pub(super) fn assistant_learning_script(
    skill_id: &str,
    discipline: u8,
) -> std::result::Result<&'static str, &'static str> {
    if !skill_id.is_empty() {
        return Err("invalid-assistant-learning-payload");
    }
    match discipline {
        0 => Ok(xlqy3_shared::tr!("talk\\杭州城\\释家传功长老.txt")),
        1 => Ok(xlqy3_shared::tr!("talk\\杭州城\\儒家传功长老.txt")),
        2 => Ok(xlqy3_shared::tr!("talk\\杭州城\\道家传功长老.txt")),
        3 => Ok(xlqy3_shared::tr!("talk\\杭州城\\生活技能指导员.txt")),
        _ => Err("invalid-assistant-learning-discipline"),
    }
}


#[allow(clippy::too_many_arguments)]
pub(super) fn execute_source_detached_client_script_in(
    script_id: &str,
    interaction_id: &str,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    visibility: &SessionVisibility,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let (script, client_variables, screen_fade, compact_selection) = {
        anyhow::ensure!(
            !world.task_dialogues.contains_key(&player.name),
            "a source dialogue is already active"
        );
        let script = world
            .data
            .task_ir
            .as_ref()
            .and_then(|catalogue| catalogue.script(script_id))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("source client script is unavailable: {script_id}"))?;
        (
            script,
            world.client_script_variables.get(&player.name).cloned(),
            world
                .owners
                .linked
                .get(&player.name)
                .map(|active| active.screen_fade.clone()),
            world
                .owners
                .linked
                .get(&player.name)
                .map(|active| active.dialogue_selection),
        )
    };

    let player_before_hint = player.clone();
    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        &script,
        interaction_id.into(),
        player,
    )?;
    if interaction_id == "assistant-exchange" {
        dialogue.enable_assistant_exchange_batch(player);
    }
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    if let Some(client_variables) = client_variables {
        dialogue.apply_connection_client_variables(&client_variables);
    }
    if let Some(screen_fade) = screen_fade {
        dialogue.apply_connection_screen_fade(&screen_fade);
    }
    if let Some(compact_selection) = compact_selection {
        dialogue.apply_connection_compact_selection(compact_selection);
    }

    let advance = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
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
                dialogue.start_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    task_ir
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                )?
            })
        })
    })?;

    let complete = advance.complete;
    // The 强化 OK script now runs without its Sleep(75), so a gate that stops
    // it (一次只能强化一件物品, …) ends the started 强化 here, not on resume.
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(interaction_id, complete, &advance.effects);
    let travel_changed = advance.effects.travel_changed;
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: None,
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!complete).then_some(dialogue),
    });
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport_in(
            &player_before_hint,
            player,
            &script.virtual_path,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )?;
    }
    let task_messages = task_mutation_messages_in(player, world, &advance.effects);
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if let Some(message) = advance.message {
        send!(writer, message);
    }
    for message in task_messages {
        send!(writer, message);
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
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
    }
    Ok(())
}

/// Run one selected source task script (an NPC talk script or a trap
/// script) as a task dialogue for `player`: the shared body of source
/// `KsScript::Load` for talk (`NM_NPC_TALK`) and `NM_RUN_SCRIPT` traps.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_selected_source_script(
    source_script: crate::task_ir::IrScript,
    npc_id: String,
    npc_name: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            run_selected_source_script_in(
                source_script,
                npc_id,
                npc_name,
                player,
                job_world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
            )
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`run_selected_source_script`] on the world itself (inside a world job).
pub(super) fn run_selected_source_script_in(
    source_script: crate::task_ir::IrScript,
    npc_id: String,
    npc_name: &str,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
) -> Result<()> {
    let player_before_source = player.clone();
    let previous_dialogue = world.task_dialogues.remove(&player.name);
    let source_dialogue =
        match crate::task_ir::TaskDialogueSession::new(&source_script, npc_id.clone(), player) {
            Ok(mut dialogue) => {
                dialogue.set_deleted_character_counts(deleted_character_counts.clone());
                dialogue.set_active_character_names(active_character_names.clone());
                let advance = world_job::run_in(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        dialogue.apply_source_unix_ms(world.simulation_clock.unix_time_ms());
                        dialogue.apply_always_open_time_window_scripts(
                            world.always_open_entry_scripts(),
                        );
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
                        match task_ir.as_ref() {
                            Some(ir) => dialogue.start_with_authoritative_world_runtime(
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
                            ),
                            None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
                        }
                    })
                });
                advance.map(|advance| (dialogue, advance))
            }
            Err(error) => Err(error),
        };
    match source_dialogue {
        Ok((dialogue, advance)) => {
            let complete = advance.complete;
            let travel_changed = advance.effects.travel_changed;
            task_dialogue_publications.push(TaskDialoguePublication {
                player_name: player.name.clone(),
                before: previous_dialogue,
                client_variables: dialogue.connection_client_variables().clone(),
                screen_fade: dialogue.connection_screen_fade().clone(),
                compact_selection: dialogue.connection_compact_selection(),
                after: (!complete).then_some(dialogue),
            });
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
                    &source_script.virtual_path,
                    world,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                )?;
            }
            let task_messages = task_mutation_messages_in(player, world, &advance.effects);
            if advance.mutated && !travel_changed {
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
            }
            if let Some(message) = advance.message {
                send!(writer, message);
            }
            for message in task_messages {
                send!(writer, message);
            }
            if advance.mutated {
                send!(writer, crate::task_state::snapshot(player, &world.data));
            }
            if !advance.world_actions.is_empty() {
                task_world_publications.push(TaskWorldPublication {
                    actions: advance.world_actions,
                });
            }
            return Ok(());
        }
        Err(error) => {
            if let Some(previous_dialogue) = previous_dialogue {
                world
                    .task_dialogues
                    .insert(player.name.clone(), previous_dialogue);
            }
            tracing::warn!(
                player = %player.name,
                npc = %npc_name,
                %error,
                "source dialogue execution failed closed"
            );
            return Err(error).with_context(|| {
                format!(
                    "selected source dialogue failed for map {:?}, NPC {:?}",
                    player.map, npc_name
                )
            });
        }
    }
}



pub(super) struct ScriptTurnPreflight {
    pub(super) source_script_before: Option<crate::death_scripts::SourceScriptState>,
    pub(super) source_drop_before: Option<crate::loot::SourceDropCatalogue>,
    pub(super) deleted_character_counts: std::sync::Arc<HashMap<String, u32>>,
    pub(super) active_character_names: std::sync::Arc<HashSet<String>>,
}

pub(super) async fn prepare_script_turn_preflight(
    input: &AuthenticatedInput,
    player: &PlayerState,
    world: &SharedWorld,
) -> ScriptTurnPreflight {
    let dialogue_requires_character_catalogue = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::DialogueResponse {
            interaction_id,
            ..
        }) => {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    // The 活动大使 menu never reads the character catalogue.
                    let ambassador = world
                        .ambassador_dialogues
                        .get(&player.name)
                        .is_some_and(|dialogue| dialogue.interaction_id == *interaction_id);
                    {
                    !ambassador
                        && world
                            .task_dialogues
                            .get(&player.name)
                            .map(
                                crate::task_ir::TaskDialogueSession::requires_character_catalogue_on_response,
                            )
                            // A missing session will be rejected by the handler. Keep
                            // the fail-closed catalogue behavior for that malformed
                            // command.
                            .unwrap_or(true)
                    }
            })
            .await;
            job_result
        }
        _ => false,
    };
    let timed_source_continuation_requires_character_catalogue = match input {
        AuthenticatedInput::SourceSleep
        | AuthenticatedInput::ScreenFadeDeadline
        | AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }) => {
            world
                .lease()
                .await
                .task_dialogues
                .get(&player.name)
                .is_some_and(
                    crate::task_ir::TaskDialogueSession::requires_character_catalogue_on_response,
                )
        }
        _ => false,
    };
    let item_use_requires_character_catalogue = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::UseItem { container, slot })
        | AuthenticatedInput::Assistant(xlqy3_shared::models::C2sMsg::UseItem {
            container,
            slot,
        }) => {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                let slots = match container {
                    ItemContainer::Bag => Some(&player.inventory.bag),
                    ItemContainer::Quick => Some(&player.inventory.quick),
                    _ => None,
                };
                {
                    slots
                        .and_then(|slots| slots.get(usize::from(*slot)))
                        .and_then(Option::as_ref)
                        .and_then(|item| world.data.items.definition(&item.name))
                        .and_then(|definition| definition.behavior.script_file.as_deref())
                        .is_some_and(|script_file| {
                            world.data.task_ir.as_ref().is_none_or(|ir| {
                                ir.script_requires_character_catalogue(script_file)
                            })
                        })
                }
            })
            .await;
            job_result
        }
        _ => false,
    };
    let talk_requires_character_catalogue = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TalkToNpc { npc_id }) => {
            if player.dead {
                false
            } else {
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    {
                        world
                            .validate_entity_target(
                                &player.map,
                                player.x,
                                player.y,
                                npc_id,
                                EntityIntent::Talk,
                            )
                            .ok()
                            .is_some_and(|npc| {
                                let source_script_id =
                                    format!("talk/{}/{}.txt", player.map, npc.template.name);
                                world.data.task_ir.as_ref().is_none_or(|catalogue| {
                                    catalogue.script_requires_character_catalogue(&source_script_id)
                                })
                            })
                    }
                })
                .await;
                job_result
            }
        }
        _ => false,
    };
    let assistant_exchange_requires_character_catalogue = match input {
        AuthenticatedInput::AssistantExchangeScript(script_id) => world
            .lease()
            .await
            .data
            .task_ir
            .as_ref()
            .is_none_or(|catalogue| catalogue.script_requires_character_catalogue(script_id)),
        _ => false,
    };
    let source_task_uses_reward_ledger = match input {
        AuthenticatedInput::SourceSleep | AuthenticatedInput::ScreenFadeDeadline => true,
        AuthenticatedInput::Assistant(C2sMsg::UseItem { .. }) => true,
        AuthenticatedInput::AssistantExchangeScript(_) => true,
        AuthenticatedInput::Assistant(_) => false,
        AuthenticatedInput::Client(msg) => matches!(
            msg,
            xlqy3_shared::models::C2sMsg::DialogueResponse { .. }
                | xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }
                | xlqy3_shared::models::C2sMsg::TalkToNpc { .. }
                | xlqy3_shared::models::C2sMsg::UseItem { .. }
                | xlqy3_shared::models::C2sMsg::UseItemMany { .. }
                | xlqy3_shared::models::C2sMsg::TaskCommand {
                    kind: xlqy3_shared::models::TaskCommandKind::Reset
                        | xlqy3_shared::models::TaskCommandKind::Hint,
                    ..
                }
        ),
    };
    let (source_script_before, source_drop_before) = if source_task_uses_reward_ledger {
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            {
                (
                    Some(world.source_death_scripts.snapshot_state()),
                    Some(world.source_drops.clone()),
                )
            }
        })
        .await;
        job_result
    } else {
        (None, None)
    };
    // The selected reset catalogue and the selected hint script contain none
    // of FindPlayer/RenamePlayer/GetDelName/RestorePlayer. Do not perform two
    // full character-table scans for commands that cannot consume them.
    let needs_character_catalogue = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::DialogueResponse { .. }) => {
            dialogue_requires_character_catalogue
        }
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::UseItem { .. })
        | AuthenticatedInput::Assistant(xlqy3_shared::models::C2sMsg::UseItem { .. }) => {
            item_use_requires_character_catalogue
        }
        // No script that may batch reads it (`task_ir::batch_use`).
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::UseItemMany { .. }) => false,
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TalkToNpc { .. }) => {
            talk_requires_character_catalogue
        }
        AuthenticatedInput::AssistantExchangeScript(_) => {
            assistant_exchange_requires_character_catalogue
        }
        AuthenticatedInput::SourceSleep
        | AuthenticatedInput::ScreenFadeDeadline
        | AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }) => {
            timed_source_continuation_requires_character_catalogue
        }
        _ => {
            source_task_uses_reward_ledger
                && !matches!(
                    input,
                    AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TaskCommand {
                        kind: xlqy3_shared::models::TaskCommandKind::Reset
                            | xlqy3_shared::models::TaskCommandKind::Hint,
                        ..
                    })
                )
        }
    };
    let (deleted_character_counts, active_character_names) = if needs_character_catalogue {
        let world = world.lease().await;
        (
            world.character_names.deleted(),
            world.character_names.active(),
        )
    } else {
        Default::default()
    };
    ScriptTurnPreflight {
        source_script_before,
        source_drop_before,
        deleted_character_counts,
        active_character_names,
    }
}
