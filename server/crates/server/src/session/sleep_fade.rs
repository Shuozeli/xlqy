use super::*;

#[cfg(test)]
pub(crate) async fn next_source_sleep_deadline(
    world: &SharedWorld,
    player_name: &str,
) -> Option<Instant> {
    world_job::on_world(world, |job_world| {
        next_source_sleep_deadline_in(&mut *job_world, player_name)
    })
    .await
}

/// [`next_source_sleep_deadline`] on the world itself (inside a world job).
#[cfg(test)]
pub(crate) fn next_source_sleep_deadline_in(
    world: &mut crate::world::World,
    player_name: &str,
) -> Option<Instant> {
    world
        .task_dialogues
        .get(player_name)
        .and_then(crate::task_ir::TaskDialogueSession::source_sleep_deadline)
}

#[cfg(test)]
pub(crate) async fn next_screen_fade_deadline(
    world: &SharedWorld,
    player_name: &str,
) -> Option<Instant> {
    world_job::on_world(world, |job_world| {
        next_screen_fade_deadline_in(&mut *job_world, player_name)
    })
    .await
}

/// [`next_screen_fade_deadline`] on the world itself (inside a world job).
#[cfg(test)]
pub(crate) fn next_screen_fade_deadline_in(
    world: &mut crate::world::World,
    player_name: &str,
) -> Option<Instant> {
    world
        .task_dialogues
        .get(player_name)
        .and_then(crate::task_ir::TaskDialogueSession::screen_fade_deadline)
}


#[allow(clippy::too_many_arguments)]
pub(super) fn handle_source_sleep_inner_in(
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
    let Some(mut dialogue) = ({ world.task_dialogues.remove(&player.name) }) else {
        return Ok(());
    };
    let Some(deadline) = dialogue.source_sleep_deadline() else {
        world.task_dialogues.insert(player.name.clone(), dialogue);
        return Ok(());
    };
    if Instant::now() < deadline {
        world.task_dialogues.insert(player.name.clone(), dialogue);
        return Ok(());
    }

    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let dialogue_before = dialogue.clone();
    let player_before_sleep = player.clone();
    let interaction_id = dialogue.interaction_id.clone();
    let response = world_job::run_in(world, player, |world, job_player| {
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
                Some(ir) => dialogue.resume_source_sleep_with_authoritative_world_runtime(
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
    let advance = match response {
        Ok(advance) => advance,
        Err(error) => {
            world.task_dialogues.insert(player.name.clone(), dialogue);
            return Err(error);
        }
    };

    let complete = advance.complete;
    let travel_changed = advance.effects.travel_changed;
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(&dialogue.npc_id, complete, &advance.effects);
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
            &player_before_sleep,
            player,
            &interaction_id,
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
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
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

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_screen_fade_deadline_inner_in(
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
    let Some(mut dialogue) = ({ world.task_dialogues.remove(&player.name) }) else {
        return Ok(());
    };
    let Some(deadline) = dialogue.screen_fade_deadline() else {
        world.task_dialogues.insert(player.name.clone(), dialogue);
        return Ok(());
    };
    if Instant::now() < deadline {
        world.task_dialogues.insert(player.name.clone(), dialogue);
        return Ok(());
    }

    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let dialogue_before = dialogue.clone();
    let player_before_fade = player.clone();
    let interaction_id = dialogue.interaction_id.clone();
    let response = world_job::run_in(world, player, |world, job_player| {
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
                Some(ir) => dialogue.resume_screen_fade_with_authoritative_world_runtime(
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
    let advance = match response {
        Ok(advance) => advance,
        Err(error) => {
            world.task_dialogues.insert(player.name.clone(), dialogue);
            return Err(error);
        }
    };

    let complete = advance.complete;
    let travel_changed = advance.effects.travel_changed;
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(&dialogue.npc_id, complete, &advance.effects);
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
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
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

