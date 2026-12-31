use super::*;

pub(in crate::session) async fn handle_resource_action(
    npc_id: String,
    interaction: EntityInteraction,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            if interaction == EntityInteraction::Item
                && treasure::try_begin_in(player, job_world, &npc_id, writer)?
            {
                return Ok(());
            }
            let intent = match interaction {
                EntityInteraction::Item => Some(EntityIntent::Item),
                EntityInteraction::Dig => Some(EntityIntent::Dig),
                EntityInteraction::Gather => Some(EntityIntent::Gather),
                _ => None,
            };
            let expected_state = match interaction {
                EntityInteraction::Item => EntityState::Gather,
                EntityInteraction::Dig => EntityState::Dig,
                EntityInteraction::Gather => EntityState::Gather,
                _ => EntityState::Unspecified,
            };
            let idle = player.entity_state == EntityState::Stand
                && !player.move_running
                && player.pending_craft.is_none()
                && player.pending_item_use.is_none()
                && player.pending_resource_action.is_none()
                && player.pending_skill_cast.is_none()
                && player.basic_attack_phase == 0;
            let target = if intent.is_none() {
                Err("invalid-resource-interaction")
            } else if player.dead
                || player.is_mounted()
                || player.is_body_transformed()
                || player.on_sale
                || !idle
            {
                Err("invalid-state")
            } else {
                let w = &mut *job_world;
                w.validate_entity_target(
                    &player.map,
                    player.x,
                    player.y,
                    &npc_id,
                    intent.expect("validated resource intent"),
                )
                .map_err(|_| "invalid-target-or-range")
                .and_then(|npc| {
                    if interaction == EntityInteraction::Item
                        && (npc.state != EntityState::Dead || npc.hp > 0)
                    {
                        return Err("peeling-target-not-dead");
                    }
                    if interaction != EntityInteraction::Item && npc.hp <= 0 {
                        return Err("resource-depleted");
                    }
                    if !crate::gathering::source_client_resource_in_range(
                        player.x, player.y, npc.x, npc.y,
                    ) {
                        return Err("resource-too-far");
                    }
                    let rule = w
                        .source_gathering
                        .rule(interaction, &npc.template.name)
                        .ok_or("unknown-resource-table")?;
                    Ok((rule, npc.template.name.clone(), npc.x, npc.y))
                })
            };
            let (rule, resource_name, target_x, target_y) = match target {
                Ok(target) => target,
                Err(reason) => {
                    send!(
                        writer,
                        rejected_player_action(player, ActionKind::Interact, &npc_id, "", reason)
                    );
                    return Ok(());
                }
            };
            let learned = player
                .skills
                .iter()
                .find(|skill| skill.skill_id == rule.skill_id);
            let Some(learned) = learned else {
                send!(
                    writer,
                    correlate_skill_action(
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            &rule.skill_display_name,
                            "life-skill-not-learned",
                        ),
                        &rule.skill_id,
                        0,
                    )
                );
                return Ok(());
            };
            // The skill level alone decides (owner decision
            // 2026-12-13); the source's character-level gate of
            // `SendSpcExploreItem` (node level x 10) is removed.
            if learned.level < rule.required_level {
                send!(
                    writer,
                    correlate_skill_action(
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            &rule.skill_display_name,
                            "life-skill-level-too-low",
                        ),
                        &rule.skill_id,
                        0,
                    )
                );
                return Ok(());
            }

            let direction = movement::source_direction_from_vector(
                i32::from(target_x) - i32::from(player.x),
                i32::from(target_y) - i32::from(player.y),
            );
            clear_basic_attack(player);
            cancel_pending_skill_cast(player);
            movement::stand(player, direction);
            player.entity_state = expected_state;
            player.pending_resource_action = Some(PendingResourceAction {
                treasure: false,
                interaction,
                npc_id: npc_id.clone(),
                map_id: player.map.clone(),
                resource_name,
                skill_id: rule.skill_id.clone(),
                target_x,
                target_y,
                ticks_remaining: rule.ready_seconds,
            });
            let action = correlate_skill_action(
                player_action_result(
                    player,
                    ActionKind::Interact,
                    ActionResultKind::Accepted,
                    &npc_id,
                    &rule.server_command,
                    target_x,
                    target_y,
                    "",
                    0,
                    &player.map,
                    "preparing",
                ),
                &rule.skill_id,
                0,
            );
            {
                let w = &mut *job_world;
                if w.online.contains_key(&player.name) {
                    w.online.insert(player.name.clone(), player.clone());
                }
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                    map.broadcast(action.clone());
                }
            }
            send!(writer, action);
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn handle_talk_to_npc(
    npc_id: String,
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
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            enter_current_stand_state_in(player, job_world)
        })
    })
    .await;
    // Commands identify the runtime entity. Quest data may still use
    // legacy display names internally, so resolve that server-side.
    let target = if !player.dead {
        // A world job (stage 3a-5, `session::world_job`).
        world_job::on_world(world, |job_world| {
            let w = &mut *job_world;
            w.validate_entity_target(
                &player.map,
                player.x,
                player.y,
                &npc_id,
                EntityIntent::Talk,
            )
            .map(|npc| (npc.template.name.clone(), npc.x, npc.y))
        })
        .await
    } else {
        Err(crate::world::EntityTargetError::InvalidState)
    };
    let (npc_name, npc_x, npc_y) = match target {
        Ok(target) => target,
        Err(reason) => {
            tracing::debug!(
                player = %player.name,
                map = %player.map,
                target = %npc_id,
                ?reason,
                "rejected NPC interaction"
            );
            send!(
                writer,
                rejected_player_action(
                    player,
                    ActionKind::Interact,
                    &npc_id,
                    "",
                    "invalid-target-or-state",
                )
            );
            writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
                xlqy3_shared::tr!("交互目标无效、距离过远或不在当前地图"),
            )));
            return Ok(());
        }
    };
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| -> Result<_> {
            crate::task_objectives::advance(
                player,
                xlqy3_shared::models::TaskObjectiveKind::Talk,
                &npc_name,
                1,
            )?;
            Ok(())
        })
    })
    .await?;

    let direction = movement::source_direction_from_vector(
        i32::from(npc_x) - i32::from(player.x),
        i32::from(npc_y) - i32::from(player.y),
    );
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            enter_stand_state_in(player, job_world, direction)
        })
    })
    .await;
    let action = player_action_result(
        player,
        ActionKind::Interact,
        ActionResultKind::Accepted,
        &npc_id,
        "",
        npc_x,
        npc_y,
        "",
        0,
        &player.map,
        "",
    );
    send!(writer, action.clone());
    world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            if let Some(map) = w.maps.get(&player.map) {
                map.broadcast(action);
            }
        })
    })
    .await;
    if {
        let mut job_out = Out::new();
        let result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let writer = &mut job_out;
                instance::handle_tower_portal_talk_in(player, job_world, writer, &npc_id)
            })
        })
        .await;
        writer.append(&mut job_out);
        result
    }? {
        return Ok(());
    }

    // 活动大使 (formerly 游戏推广员): a server-generated menu replaces
    // every source option (design §6.1, decision 12).
    if crate::rewards::ambassador::is_ambassador(&player.map, &npc_name) {
        let settled = instance::refresh_tower_progress(player, world).await?;
        write_s2c_messages(writer, &settled)?;
        let outcome = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                crate::rewards::session::talk_in(player, job_world, &npc_id)
            })
        })
        .await;
        return {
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
        };
    }

    // Prefer the selected-client map/NPC talk script for every
    // authoritative source identity. The runtime entity supplies both
    // components, so the browser never selects a script path.
    let source_script = {
        let source_script_id = format!("talk/{}/{npc_name}.txt", player.map);
        // A world job (stage 3a-5, `session::world_job`).
        world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            world
                .data
                .task_ir
                .as_ref()
                .and_then(|catalogue| catalogue.script(&source_script_id))
                .cloned()
        })
        .await
    };
    if let Some(source_script) = source_script {
        return Box::pin(run_selected_source_script(
            source_script,
            npc_id.clone(),
            &npc_name,
            player,
            world,
            writer,
            visibility,
            teleport_publications,
            session_teleport_publications,
            player_state_publications,
            task_dialogue_publications,
            task_world_publications,
            deleted_character_counts,
            active_character_names,
        ))
        .await;
    }

    // Source: an NPC with no talk script does nothing.
    Ok(())
}
