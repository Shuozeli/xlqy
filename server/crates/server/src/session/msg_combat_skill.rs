use super::*;
use xlqy3_shared::models::C2sMsg;

#[allow(unused_variables, clippy::too_many_arguments)]
pub(super) async fn handle(msg: C2sMsg, ctx: &mut MsgCtx<'_>) -> Result<()> {
    let origin = ctx.origin;
    let now_ms = ctx.now_ms;
    let simulation_clock = &ctx.simulation_clock;
    let player = &mut *ctx.player;
    let world = ctx.world;
    let writer = &mut *ctx.writer;
    let map_rx = &mut *ctx.map_rx;
    let visibility = &mut *ctx.visibility;
    let publications = &mut *ctx.publications;
    let teleport_publications = &mut *ctx.teleport_publications;
    let session_teleport_publications = &mut *ctx.session_teleport_publications;
    let floor_pickup_publications = &mut *ctx.floor_pickup_publications;
    let player_state_publications = &mut *ctx.player_state_publications;
    let task_dialogue_publications = &mut *ctx.task_dialogue_publications;
    let task_world_publications = &mut *ctx.task_world_publications;
    let deleted_character_counts = ctx.deleted_character_counts;
    let active_character_names = ctx.active_character_names;
    let task_database_actions = &mut *ctx.task_database_actions;

    match msg {
        C2sMsg::CompanionAttack { map_id, target_id } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    companion_control::handle_in(
                        player,
                        job_world,
                        &map_id,
                        crate::world::companion_control::Order::Attack(&target_id),
                        simulation_clock.now(),
                        writer,
                    )?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::CombatObject { map_id, target_id } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    companion_control::select_combat_object_in(
                        player, job_world, &map_id, &target_id,
                    );
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::CompanionMove { map_id, x, y } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    companion_control::handle_in(
                        player,
                        job_world,
                        &map_id,
                        crate::world::companion_control::Order::Move(x, y),
                        simulation_clock.now(),
                        writer,
                    )?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Attack { target_id } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let _ = begin_basic_attack_cycle_in(
                        &target_id,
                        SwingFrom::Anywhere,
                        simulation_clock.now(),
                        player,
                        job_world,
                        writer,
                    )?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::ForcedAttack { x, y } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let _ = begin_forced_attack_in(
                        x,
                        y,
                        simulation_clock.now(),
                        player,
                        job_world,
                        writer,
                    )?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::UseSkill {
            skill_id,
            skill_name,
            target_type,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => {
            let ability = if skill_name.is_empty() {
                skill_id.as_str()
            } else {
                skill_name.as_str()
            };
            if player.dead
                || player.on_sale
                || player.is_body_transformed()
                || player.is_mounted()
                || player.entity_state == EntityState::Sit
                || (player.entity_state == EntityState::Magic
                    && player.skill_release_tail.is_some())
                || player.effects.timers[crate::effects::TIMER_FAINT] > 0
                || player.effects.timers[crate::effects::TIMER_IMMUNITY] > 0
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        ability,
                        &skill_id,
                        client_action_id,
                        if player.on_sale {
                            "vending"
                        } else if player.is_mounted() {
                            "mounted"
                        } else if player.is_body_transformed() {
                            "transformed"
                        } else {
                            "invalid-state"
                        },
                    )
                );
                if player.is_mounted() {
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("坐骑状态不能施法"))
                    );
                }
                return Ok(());
            }
            let Some(skill_index) = source_skill_entry_index(player, &skill_id, &skill_name) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        ability,
                        &skill_id,
                        client_action_id,
                        "unknown-or-ambiguous-skill",
                    )
                );
                return Ok(());
            };
            let entry = player.skills[skill_index].clone();
            if origin == CommandOrigin::Client
                && !player
                    .quick_skill_ids
                    .iter()
                    .any(|quick_skill_id| quick_skill_id == &entry.skill_id)
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "skill-not-in-quick-bar",
                    )
                );
                return Ok(());
            }
            let Some((skill_template, skill_level)) = ({
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    {
                        world
                            .data
                            .skills
                            .template_for_entry(&entry)
                            .cloned()
                            .and_then(|template| {
                                crate::skills::runtime_level_for_entry(&template, &entry)
                                    .map(|level| (template, level))
                            })
                    }
                })
                .await;
                job_result
            }) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "unknown-skill-definition",
                    )
                );
                return Ok(());
            };
            let Some(skill_function) = crate::skills::source_skill_function(&skill_template) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "unsupported-skill-function",
                    )
                );
                return Ok(());
            };
            if let Some(reason) = skill_function.active_cast_rejection() {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        reason,
                    )
                );
                return Ok(());
            }

            if player.pending_skill_cast.is_some() {
                let same_skill = player
                    .pending_skill_cast
                    .as_ref()
                    .is_some_and(|pending| pending.skill_id == entry.skill_id);
                if same_skill {
                    let ready_at = simulation_clock.now()
                        + Duration::from_secs(u64::from(skill_level.timing.cast_delay));
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            player
                                .pending_skill_cast
                                .as_mut()
                                .expect("checked pending skill cast")
                                .ready_at = ready_at;
                        })
                    })
                    .await;
                }
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        if same_skill {
                            "preparation-reset"
                        } else {
                            "already-casting"
                        },
                    )
                );
                return Ok(());
            }

            if player.skills[skill_index].cooldown_ticks > 0 {
                // GameServer RecvSpcMagic restarts the timer here, but the
                // original client (KmSpc::UseSkill) never sends a cast while
                // m_Timer > 0, so players never hit that path. Our client can
                // race by one RTT; reject without touching the remaining time
                // or burning the 2/s cast rate-limit counter.
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "cooldown",
                    )
                );
                send!(
                    writer,
                    S2cMsg::SkillList {
                        skills: player.skills.clone().into_inner(),
                        quick_skill_ids: player.quick_skill_ids.to_vec(),
                    }
                );
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
                return Ok(());
            }
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.skill_cast_attempts_this_second =
                        player.skill_cast_attempts_this_second.saturating_add(1);
                })
            })
            .await;
            if player.skill_cast_attempts_this_second > crate::skills::SOURCE_MAGIC_CASTS_PER_SECOND
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "cast-rate-limited",
                    )
                );
                return Ok(());
            }
            if !crate::skills::source_profession_matches(player, &skill_template) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "wrong-profession",
                    )
                );
                return Ok(());
            }
            if !crate::skills::source_cast_resources_available(player, &skill_level) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "insufficient-resources",
                    )
                );
                return Ok(());
            }
            if !crate::inventory::has_skill_cast_item(player, &skill_level.req_item) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "cast-item-missing",
                    )
                );
                return Ok(());
            }

            let (target_id, target_x, target_y) =
                match world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        validate_source_skill_target_in(
                            player,
                            job_world,
                            &skill_template,
                            &skill_level,
                            &target_id,
                            target_x,
                            target_y,
                        )
                    })
                })
                .await
                {
                    Ok(target) => target,
                    Err(reason) => {
                        send!(
                            writer,
                            rejected_skill_action(
                                player,
                                &target_id,
                                &entry.name,
                                &entry.skill_id,
                                client_action_id,
                                reason,
                            )
                        );
                        return Ok(());
                    }
                };
            // A valid active skill owns the next actor action. The quick bar
            // must be usable during the repeating basic-attack cycle instead
            // of waiting for a sub-frame idle gap between recovery and retry.
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    interrupt_basic_attack_for_skill(player);
                })
            })
            .await;
            if target_x != player.x || target_y != player.y {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.move_direction = movement::source_direction_from_vector(
                            i32::from(target_x) - i32::from(player.x),
                            i32::from(target_y) - i32::from(player.y),
                        );
                    })
                })
                .await;
            }
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    clear_basic_attack(player);
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    movement::stand(player, player.move_direction);
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.entity_state = EntityState::Magic;
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.pending_item_use = None;
                })
            })
            .await;
            let now = simulation_clock.now();
            // Source random-region skills (move codes 18..=21) scatter their
            // six areas from this seed. A debug-seeded world draws it from the
            // same deterministic counter as catches so its casts reproduce.
            let geometry_seed = {
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    {
                        world.debug_random_seed.map(|seed| {
                            let counter = world.debug_random_counter;
                            world.debug_random_counter = counter.wrapping_add(1);
                            seed.wrapping_add(counter)
                        })
                    }
                })
                .await;
                job_result
            }
            .unwrap_or_else(rand::random);
            let cast = PendingSkillCast {
                skill_id: entry.skill_id.clone(),
                client_action_id,
                learned_level: entry.level,
                target_type,
                target_id: target_id.clone(),
                target_x,
                target_y,
                map_id: player.map.clone(),
                actor_x: player.x,
                actor_y: player.y,
                direction: player.move_direction,
                geometry_seed,
                ready_at: now + Duration::from_secs(u64::from(skill_level.timing.cast_delay)),
            };
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.pending_skill_cast = Some(cast.clone());
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    charge_source_magic_hit_pool(
                        player,
                        skill_template.damage_cap,
                        skill_template.damage_hits,
                    );
                })
            })
            .await;

            let action = correlate_skill_action(
                player_action_result(
                    player,
                    ActionKind::Skill,
                    ActionResultKind::Accepted,
                    &target_id,
                    &entry.name,
                    target_x,
                    target_y,
                    "",
                    0,
                    &player.map,
                    if skill_level.timing.cast_delay > 0 {
                        "preparing"
                    } else {
                        ""
                    },
                ),
                &entry.skill_id,
                client_action_id,
            );
            send!(writer, action.clone());
            publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
                map_id: player.map.clone(),
                event: action,
            }));
            // A delayed preparation remains in Magic until its timer fires,
            // so observers need that intermediate state. An immediate cast
            // already publishes Magic with its Released state in the same
            // transaction; the actor returns to Stand only after the source
            // tail deadline. Avoid duplicating the pre-release snapshot here.
            if skill_level.timing.cast_delay > 0 {
                let duration_ms = u32::from(skill_level.timing.cast_delay) * 1_000;
                let preparation = preparing_skill_presentation(player, &cast, duration_ms);
                send!(writer, preparation.clone());
                publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
                    map_id: player.map.clone(),
                    event: preparation,
                }));
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
            }

            if skill_level.timing.cast_delay == 0 {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.pending_skill_cast = None;
                    })
                })
                .await;
                let position_before_release = (player.x, player.y);
                release_source_skill(
                    cast,
                    now,
                    player,
                    world,
                    writer,
                    publications,
                    player_state_publications,
                )
                .await?;
                if (player.x, player.y) != position_before_release
                    && visibility.needs_refresh(&player.map, player.x, player.y)
                {
                    {
                        let mut job_out = Out::new();
                        let result = world_job::run(world, player, |job_world, job_player| {
                            world_job::with_player(job_world, job_player, |job_world, player| {
                                let writer = &mut job_out;
                                prepare_source_skill_visibility_refresh_in(
                                    player,
                                    visibility,
                                    job_world,
                                    writer,
                                    session_teleport_publications,
                                )
                            })
                        })
                        .await;
                        writer.append(&mut job_out);
                        result
                    }?;
                }
            }
        }
        C2sMsg::SkillCommand {
            kind,
            skill_id,
            slot,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    if kind == xlqy3_shared::models::SkillCommandKind::AssistantLearning {
                        let script_id = match assistant_learning_script(&skill_id, slot) {
                            Ok(script_id) if !player.dead => script_id,
                            Ok(_) => {
                                send!(
                                    writer,
                                    rejected_player_action(
                                        player,
                                        ActionKind::Skill,
                                        "",
                                        "",
                                        "actor-dead",
                                    )
                                );
                                return Ok(());
                            }
                            Err(reason) => {
                                send!(
                                    writer,
                                    rejected_player_action(
                                        player,
                                        ActionKind::Skill,
                                        "",
                                        "",
                                        reason,
                                    )
                                );
                                return Ok(());
                            }
                        };
                        let active_node = job_world
                            .task_dialogues
                            .get(&player.name)
                            .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                        if let Some(active_node) = active_node {
                            send!(
                                writer,
                                xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                                    "请先完成当前对话"
                                ))
                            );
                            send!(writer, active_node);
                            return Ok(());
                        }
                        if let Err(error) = execute_source_detached_client_script_in(
                            script_id,
                            "assistant-learning",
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
                        ) {
                            tracing::warn!(
                                player = %player.name,
                                script = script_id,
                                %error,
                                "assistant learning source script failed"
                            );
                            send!(
                                writer,
                                rejected_player_action(
                                    player,
                                    ActionKind::Skill,
                                    "",
                                    "",
                                    "assistant-learning-script-failed",
                                )
                            );
                        }
                        return Ok(());
                    }
                    let mut attributes_changed = false;
                    let outcome = match kind {
                        xlqy3_shared::models::SkillCommandKind::Upgrade => {
                            if player.pending_skill_cast.is_some() {
                                Err("Cannot upgrade while casting".to_string())
                            } else {
                                let world = &mut *job_world;
                                match world.data.skills.get_by_id(&skill_id).cloned() {
                                    Some(template) => crate::skills::upgrade_skill(
                                        player,
                                        &world.data.skills,
                                        &template,
                                    )
                                    .map(|_| {
                                        attributes_changed = true;
                                    }),
                                    None => Err("Unknown skill identity".into()),
                                }
                            }
                        }
                        xlqy3_shared::models::SkillCommandKind::AssignQuick => {
                            let world = &mut *job_world;
                            crate::skills::assign_quick_skill(
                                player,
                                &world.data.skills,
                                &skill_id,
                                slot,
                            )
                            .map(|_| ())
                        }
                        xlqy3_shared::models::SkillCommandKind::ClearQuick => {
                            crate::skills::clear_quick_skill(player, &skill_id).map(|_| ())
                        }
                        xlqy3_shared::models::SkillCommandKind::AssistantLearning => unreachable!(),
                        xlqy3_shared::models::SkillCommandKind::Unspecified => {
                            Err("Invalid skill command".to_string())
                        }
                    };
                    match outcome {
                        Ok(_) => {
                            let skill_name = player
                                .skills
                                .iter()
                                .find(|skill| skill.skill_id == skill_id)
                                .map_or("", |skill| skill.name.as_str());
                            send!(
                                writer,
                                correlate_skill_action(
                                    player_action_result(
                                        player,
                                        ActionKind::Skill,
                                        ActionResultKind::Accepted,
                                        "",
                                        skill_name,
                                        player.x,
                                        player.y,
                                        "",
                                        0,
                                        &player.map,
                                        "",
                                    ),
                                    &skill_id,
                                    0,
                                )
                            );
                            if attributes_changed {
                                send!(writer, attr_update_with(player, &job_world.data));
                            }
                            send!(
                                writer,
                                S2cMsg::SkillList {
                                    skills: player.skills.clone().into_inner(),
                                    quick_skill_ids: player.quick_skill_ids.to_vec(),
                                }
                            );
                            if attributes_changed {
                                player_state_publications.push(PlayerStatePublication {
                                    player: player.clone(),
                                });
                            }
                        }
                        Err(reason) => {
                            send!(
                                writer,
                                correlate_skill_action(
                                    player_action_result(
                                        player,
                                        ActionKind::Skill,
                                        ActionResultKind::Rejected,
                                        "",
                                        "",
                                        player.x,
                                        player.y,
                                        "",
                                        0,
                                        &player.map,
                                        &reason,
                                    ),
                                    &skill_id,
                                    0,
                                )
                            );
                        }
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Chat {
            channel,
            text,
            to,
            show,
        } => {
            // TmNetChat carries Text[80]/To[20]; the source server cuts both
            // before any command, admission or delivery (GameMain.cpp:3402).
            let text =
                crate::world_chat::truncate_gbk(&text, crate::world_chat::SOURCE_CHAT_TEXT_BYTES);
            let to =
                crate::world_chat::truncate_gbk(&to, crate::world_chat::SOURCE_CHAT_TARGET_BYTES);
            if instance::handle_tower_chat_command(player, world, writer, &text).await? {
                return Ok(());
            }
            if operations::handle_chat_command(player, world, writer, &text).await? {
                return Ok(());
            }
            if v3::handle_revert_body_chat_command(player, world, writer, &text).await? {
                return Ok(());
            }
            // Any other `/…` line is an unrecognised command. The source hid
            // such lines from every chat log ("防止发错系统命令被玩家看到",
            // GameClient ChatLog.cpp:309-313); the server drops them before
            // admission so they are never relayed nor charged as world chat.
            if is_unknown_chat_command(&text) {
                return Ok(());
            }
            // Source RecvWorldChat/RecvMapChat admission runs after the
            // FLAG_FORBID silent drop, which deliver_source_chat owns.
            let admitted = if crate::source_flags::active(player, crate::source_flags::FORBID_CHAT)
            {
                Ok(())
            } else {
                let gold_before = player.gold;
                let admitted = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        crate::world_chat::admit(player, channel, &text)
                    })
                })
                .await;
                if player.gold != gold_before {
                    send!(
                        writer,
                        S2cMsg::GoldUpdate {
                            gold: player.gold,
                            store_gold: player.store_gold
                        }
                    );
                }
                admitted
            };
            match admitted {
                Ok(()) => {
                    let mut job_out = Out::new();
                    let result = world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |job_world, player| {
                            let writer = &mut job_out;
                            deliver_source_chat_in(
                                player, job_world, writer, channel, text, to, &show,
                            )
                        })
                    })
                    .await;
                    writer.append(&mut job_out);
                    result
                }?,
                Err(reason) => write_private_system_text(writer, &reason)?,
            }
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
