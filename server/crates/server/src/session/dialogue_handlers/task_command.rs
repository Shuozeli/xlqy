use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn handle_task_command(
    task_id: String,
    kind: xlqy3_shared::models::TaskCommandKind,
    expected_revision: u64,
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
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            if crate::afk::activity::is_activity_id(&task_id) {
                // 活动任务: 放弃 (and the desktop 重置 button) abandons it.
                let abandon = matches!(
                    kind,
                    xlqy3_shared::models::TaskCommandKind::Abandon
                        | xlqy3_shared::models::TaskCommandKind::Reset
                );
                let mut given_up = false;
                let text = match abandon.then(|| {
                    crate::afk::activity::abandon(player, &task_id, expected_revision)
                }) {
                    Some(Ok(text)) => {
                        given_up = true;
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        text
                    }
                    _ => xlqy3_shared::tr!("任务状态已变化，请使用最新任务列表").to_owned(),
                };
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text,
                    }
                );
                send!(writer, crate::task_state::snapshot(player, &job_world.data));
                if given_up {
                    // The page of 今日任务 offers the task again.
                    writer.push(Outgoing::Encoded(afk_requests::status_frame(
                        player,
                        job_world,
                        xlqy3_shared::afk::AfkResult::None,
                        "",
                    )));
                }
                return Ok(());
            }
            if kind == xlqy3_shared::models::TaskCommandKind::Hint {
                if !task_id.is_empty() || expected_revision != 0 || player.dead {
                    tracing::debug!(
                        player = %player.name,
                        task = %task_id,
                        expected_revision,
                        dead = player.dead,
                        "rejected malformed source task Hint command"
                    );
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                            "当前状态无法查看任务提示"
                        ))
                    );
                    return Ok(());
                }
                let active_node = job_world
                    .task_dialogues
                    .get(&player.name)
                    .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                if let Some(active_node) = active_node {
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("请先完成当前对话"))
                    );
                    send!(writer, active_node);
                    return Ok(());
                }
                execute_source_detached_client_script_in(
                    SOURCE_TASK_HINT_SCRIPT_ID,
                    "task-hint",
                    player,
                    job_world,
                    visibility,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                    player_state_publications,
                    task_dialogue_publications,
                    task_world_publications,
                    deleted_character_counts,
                    active_character_names,
                    task_database_actions,
                )?;
            } else if kind == xlqy3_shared::models::TaskCommandKind::Reset {
                match preflight_source_task_reset_in(player, job_world, &task_id, expected_revision)
                {
                    Ok(script) => {
                        execute_source_task_reset_in(
                            player,
                            job_world,
                            visibility,
                            &task_id,
                            &script,
                            writer,
                            player_state_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        )?;
                    }
                    Err(error) => {
                        tracing::debug!(
                            player = %player.name,
                            task = %task_id,
                            %error,
                            "rejected source task reset"
                        );
                        send!(
                            writer,
                            xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                                "任务无法重置，请使用最新任务列表"
                            ))
                        );
                        send!(writer, crate::task_state::snapshot(player, &job_world.data));
                    }
                }
            } else {
                match crate::task_state::apply_command(player, &task_id, kind, expected_revision) {
                    Ok(()) => {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        send!(writer, crate::task_state::snapshot(player, &job_world.data));
                    }
                    Err(error) => {
                        tracing::debug!(player = %player.name, task = %task_id, %error, "rejected task lifecycle command");
                        send!(
                            writer,
                            xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                                "任务状态已变化，请使用最新任务列表"
                            ))
                        );
                        send!(writer, crate::task_state::snapshot(player, &job_world.data));
                    }
                }
            }
            Ok(())
        })
    })
    .await
}

pub(in crate::session) async fn handle_quest_action(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            // Pre-TASK-003 clients carried unrevisioned free-form actions in a
            // JSON chat envelope. Keep decoding compatibility, but never let
            // that legacy path mutate durable task state.
            send!(
                writer,
                S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: xlqy3_shared::tr!("旧版任务指令已停用，请刷新任务列表后重试").into(),
                }
            );
            send!(writer, crate::task_state::snapshot(player, &job_world.data));
            Ok(())
        })
    })
    .await
}
