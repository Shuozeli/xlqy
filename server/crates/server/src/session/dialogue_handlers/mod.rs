mod interact;
mod response;
mod task_command;

use super::*;
pub(in crate::session) use interact::{handle_resource_action, handle_talk_to_npc};
pub(in crate::session) use response::handle_dialogue_response;
pub(in crate::session) use task_command::{handle_quest_action, handle_task_command};

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn handle_screen_fade_complete(
    interaction_id: String,
    fade_id: String,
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
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let mut dialogue = world_job::run_in(job_world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    world.task_dialogues.remove(&player.name)
                })
            });
            let Some(mut dialogue) = dialogue.take() else {
                let duplicate = job_world
                    .owners
                    .linked
                    .get(&player.name)
                    .is_some_and(|active| {
                        active
                            .screen_fade
                            .is_completed_capability(&interaction_id, &fade_id)
                    });
                if !duplicate {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("当前没有待完成的画面渐变").into(),
                        }
                    );
                }
                return Ok(());
            };
            dialogue.set_deleted_character_counts(deleted_character_counts.clone());
            dialogue.set_active_character_names(active_character_names.clone());
            let dialogue_before = dialogue.clone();
            let player_before_fade = player.clone();
            let response = world_job::run_in(job_world, player, |world, job_player| {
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
                        Some(ir) => dialogue
                            .acknowledge_screen_fade_with_authoritative_world_runtime(
                                &interaction_id,
                                &fade_id,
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
            match response {
                Ok(
                    crate::task_ir::ScreenFadeCompletion::Waiting
                    | crate::task_ir::ScreenFadeCompletion::Duplicate,
                ) => {
                    task_dialogue_publications.push(TaskDialoguePublication {
                        player_name: player.name.clone(),
                        before: Some(dialogue_before),
                        client_variables: dialogue.connection_client_variables().clone(),
                        screen_fade: dialogue.connection_screen_fade().clone(),
                        compact_selection: dialogue.connection_compact_selection(),
                        after: Some(dialogue),
                    });
                }
                Ok(crate::task_ir::ScreenFadeCompletion::Advanced(advance)) => {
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
                        prepare_source_task_teleport_in(
                            &player_before_fade,
                            player,
                            &interaction_id,
                            job_world,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                        )?;
                    }
                    let task_messages =
                        task_mutation_messages_in(player, job_world, &advance.effects);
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
                        send!(writer, crate::task_state::snapshot(player, &job_world.data));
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
                        "rejected source screen-fade completion"
                    );
                    let retry = dialogue.pending_screen_fade_message();
                    job_world
                        .task_dialogues
                        .insert(player.name.clone(), dialogue);
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("画面渐变响应无效").into(),
                        }
                    );
                    if let Some(retry) = retry {
                        send!(writer, retry);
                    }
                }
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}
