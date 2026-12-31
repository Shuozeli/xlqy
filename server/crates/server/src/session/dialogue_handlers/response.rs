use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn handle_dialogue_response(
    interaction_id: String,
    node_id: String,
    kind: xlqy3_shared::models::DialogueResponseKind,
    choice_id: String,
    input_value: String,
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
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    if world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            crate::rewards::session::owns_interaction_in(player, job_world, &interaction_id)
        })
    })
    .await
    {
        // Weekly 通天塔 rollover/settlement first, so the menu shows
        // this week's floor.
        let settled = instance::refresh_tower_progress(player, world).await?;
        write_s2c_messages(writer, &settled)?;
        let mut outcome = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                crate::rewards::session::respond_in(
                    player,
                    job_world,
                    &node_id,
                    kind,
                    &choice_id,
                    &input_value,
                )
            })
        })
        .await;
        let tower = outcome.tower.take();
        {
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    let writer = &mut job_out;
                    write_welfare_outcome_in(player, job_world, writer, outcome)
                })
            })
            .await;
            writer.append(&mut job_out);
            result
        }?;
        if let Some(action) = tower {
            instance::ambassador_tower_action(player, world, writer, action).await?;
        }
        return Ok(());
    }
    let mut dialogue = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.task_dialogues.remove(&player.name)
        })
    })
    .await;
    let Some(mut dialogue) = dialogue.take() else {
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!("当前没有可继续的对话").into(),
            }
        );
        return Ok(());
    };
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let dialogue_before = dialogue.clone();
    let target_valid = match prevalidate_dialogue_response_target(
        player.dead,
        dialogue.requires_entity_target(),
    ) {
        Some(valid) => valid,
        None => {
            // A world job (stage 3a-5, `session::world_job`).
            world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                world
                    .validate_entity_target(
                        &player.map,
                        player.x,
                        player.y,
                        &dialogue.npc_id,
                        EntityIntent::Talk,
                    )
                    .is_ok()
            })
            .await
        }
    };
    // The menu of 土地卷轴 may have been open since before the fight.
    let refusal = world_job::on_world(world, |job_world| {
        let item = dialogue.started_by_item()?;
        crate::travel_scrolls::refusal(player, job_world, item)
    })
    .await;
    let target_valid = target_valid && refusal.is_none();
    if let Some(refusal) = refusal {
        let line = xlqy3_shared::chat_channel::system_text(refusal.text);
        writer.push(Outgoing::Message(line));
    }
    if !target_valid {
        let ended = dialogue.abort_for_authoritative_lifecycle();
        if let Ok(advance) = ended {
            for message in advance.presentation_messages {
                send!(writer, message);
            }
            if let Some(message) = advance.message {
                send!(writer, message);
            }
        }
        task_dialogue_publications.push(TaskDialoguePublication {
            player_name: player.name.clone(),
            before: Some(dialogue_before),
            client_variables: dialogue.connection_client_variables().clone(),
            screen_fade: dialogue.connection_screen_fade().clone(),
            compact_selection: dialogue.connection_compact_selection(),
            after: None,
        });
        return Ok(());
    }

    let player_before_response = player.clone();
    let response = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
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
            match task_ir.as_ref() {
                Some(ir) => dialogue.respond_with_authoritative_world_runtime_input(
                    &interaction_id,
                    &node_id,
                    kind,
                    &choice_id,
                    &input_value,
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
    })
    .await;
    match response {
        Ok(advance) => {
            let mutated = advance.mutated;
            let complete = advance.complete;
            let travel_changed = advance.effects.travel_changed;
            task_dialogue_publications.push(TaskDialoguePublication {
                player_name: player.name.clone(),
                before: Some(dialogue_before),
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
                let mut job_out = Out::new();
                let result = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        let writer = &mut job_out;
                        prepare_source_task_teleport_in(
                            &player_before_response,
                            player,
                            &interaction_id,
                            job_world,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                        )
                    })
                })
                .await;
                writer.append(&mut job_out);
                result?;
            }
            let task_messages = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    task_mutation_messages_in(player, job_world, &advance.effects)
                })
            })
            .await;
            if mutated && !travel_changed {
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
            if mutated {
                send!(writer, task_snapshot(player, world).await);
            }
            if !advance.world_actions.is_empty() {
                task_world_publications.push(TaskWorldPublication {
                    actions: advance.world_actions,
                });
            }
            task_database_actions.extend(advance.database_actions);
        }
        Err(error) => {
            tracing::debug!(
                player = %player.name,
                %error,
                "rejected source dialogue response"
            );
            let retry_node = dialogue.pending_message();
            world
                .lease()
                .await
                .task_dialogues
                .insert(player.name.clone(), dialogue);
            send!(
                writer,
                S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: if format!("{error:#}").contains("inventory-full") {
                        xlqy3_shared::tr!("背包已满，请整理背包后再来")
                    } else {
                        xlqy3_shared::tr!("对话响应无效，请使用当前显示的选项")
                    }
                    .into(),
                }
            );
            if let Some(retry_node) = retry_node {
                send!(writer, retry_node);
            }
        }
    }
    Ok(())
}
