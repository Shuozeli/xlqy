use super::*;
use xlqy3_shared::models::C2sMsg;

pub(super) async fn handle_client_assistant_preamble(
    msg: &mut C2sMsg,
    origin: CommandOrigin,
    now_ms: u64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    // Earlier committed receipts drained by the assistant controls below.
    let mut drained_item_lines = Vec::new();
    let statistics_messages = if origin == CommandOrigin::Client
        && matches!(
            msg,
            C2sMsg::AssistantSnapshotRequest { .. }
                | C2sMsg::AssistantStatisticsRefresh { .. }
                | C2sMsg::AssistantStatisticsClear { .. }
                | C2sMsg::AssistantStatisticsImport { .. }
        ) {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let w = &mut *job_world;
                drained_item_lines
                    .extend(assistant_statistics::drain_receipts(player, &mut *w).item_lines);
                let mut runtime = w
                    .assistant_runtimes
                    .remove(&player.name)
                    .unwrap_or_else(|| {
                        let mut runtime = crate::assistant::Runtime::default();
                        runtime.restore_statistics(&player.assistant_profile.statistics.counters);
                        runtime
                    });
                let messages = if matches!(&*msg, C2sMsg::AssistantSnapshotRequest { .. }) {
                    // Authoritative pull-on-open: always return fresh runtime,
                    // validated config, and live statistics with zero stale-revision error.
                    runtime.refresh_statistics();
                    player.assistant_profile.statistics.counters = runtime.export_statistics();
                    Some(vec![crate::assistant::snapshot(
                        &runtime,
                        &player.assistant_profile,
                    )])
                } else {
                    assistant_statistics::handle(msg, player, &mut runtime)
                };
                w.assistant_runtimes.insert(player.name.clone(), runtime);
                if let Some(online) = w.online.get_mut(&player.name) {
                    online.assistant_profile = player.assistant_profile.clone();
                }
                messages
            })
        })
        .await;
        job_result
    } else {
        None
    };
    for line in std::mem::take(&mut drained_item_lines) {
        send!(writer, line);
    }
    if let Some(messages) = statistics_messages {
        for message in messages {
            send!(writer, message);
        }
        return Ok(true);
    }
    let mut loaded_attacks = None;
    let assistant_messages = if origin == CommandOrigin::Client {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                drained_item_lines
                    .extend(assistant_statistics::drain_receipts(player, &mut *world).item_lines);
                let mut runtime = world
                    .assistant_runtimes
                    .remove(&player.name)
                    .unwrap_or_else(|| {
                        let mut runtime = crate::assistant::Runtime::default();
                        runtime.restore_statistics(&player.assistant_profile.statistics.counters);
                        runtime
                    });
                loaded_attacks =
                    assistant_default_attack::before_start(msg, player, &runtime, world);
                let previous_run_id = runtime.run_id;
                let switching_idle_origin_exchange = matches!(&*msg, C2sMsg::AssistantStart { .. })
                    && runtime.phase == crate::assistant::Phase::Exchanging
                    && !runtime.run_checkbox_checked;
                let messages =
                    assistant_control::dead_reply(msg, player, &runtime).or_else(|| {
                        crate::assistant::handle_control_command(
                            msg,
                            &mut player.assistant_profile,
                            &mut runtime,
                            &mut world.next_assistant_run_id,
                            now_ms,
                        )
                    });
                if matches!(&*msg, C2sMsg::AssistantStart { .. })
                    && (runtime.run_id != previous_run_id
                        || (switching_idle_origin_exchange
                            && runtime.phase == crate::assistant::Phase::Searching))
                {
                    // Source Run() updates SpcExp/SpcNumen on every checked edge,
                    // including emSwapItem -> emNormal, without resetting m_Timer or
                    // the existing run's accumulated statistics.
                    runtime.reset_statistics_baseline(player.exp, i64::from(player.numen));
                }
                world
                    .assistant_runtimes
                    .insert(player.name.clone(), runtime);
                if messages.is_some() {
                    if let Some(online) = world.online.get_mut(&player.name) {
                        online.assistant_profile = player.assistant_profile.clone();
                    }
                }
                messages
            })
        })
        .await;
        job_result
    } else {
        None
    };
    for line in std::mem::take(&mut drained_item_lines) {
        send!(writer, line);
    }
    if let Some(messages) = assistant_messages {
        let started_normal = matches!(&*msg, C2sMsg::AssistantStart { .. })
            && messages.iter().any(|message| {
                matches!(
                    message,
                    S2cMsg::AssistantStateChanged {
                        phase: xlqy3_shared::models::AssistantRuntimePhase::Searching,
                        ..
                    }
                )
            });
        let stopped_exchange = matches!(&*msg, C2sMsg::AssistantStop { .. })
            && messages.iter().any(|message| {
                matches!(
                    message,
                    S2cMsg::AssistantStateChanged {
                        phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                        reason: xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested,
                        ..
                    }
                )
            });
        if let Some(loaded) = loaded_attacks {
            assistant_default_attack::announce(writer, player, &loaded, now_ms);
        }
        for message in messages {
            send!(writer, message);
        }
        if started_normal {
            let config = &player.assistant_profile.config;
            let unknown = world_job::on_world(world, |job_world| {
                let monsters = job_world.data.npc_templates.values();
                let names = monsters.map(|template| template.name.as_str());
                crate::assistant::filters::unknown_name_lines(config, names)
            })
            .await;
            for text in unknown {
                send!(writer, system_line(text));
            }
        }
        if stopped_exchange || started_normal {
            world_job::on_world(world, |job_world| {
                job_world.assistant_exchanges.remove(&player.name);
            })
            .await;
        }
        let cancelled_navigation = world_job::run(world, player, |world, job_player| {
            world_job::with_player(world, job_player, |world, player| {
                let still_navigating = world
                    .assistant_runtimes
                    .get(&player.name)
                    .and_then(|runtime| runtime.pending_navigation_id)
                    .is_some();
                if still_navigating {
                    None
                } else {
                    world.assistant_navigations.remove(&player.name)
                }
            })
        })
        .await;
        if let Some(navigation) = cancelled_navigation {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    movement::retain_stopped_route_checkpoint(
                        player,
                        &navigation.map_id,
                        navigation.last_accepted_checkpoint,
                    );
                })
            })
            .await;
            send!(
                writer,
                crate::assistant::motion_stopped(
                    &navigation,
                    player,
                    now_ms,
                    xlqy3_shared::models::MotionStopReason::Replanned,
                )
            );
        }
        return Ok(true);
    }

    let detached_dead_dialogue_target = if origin == CommandOrigin::Client
        && player.dead
        && matches!(&*msg, C2sMsg::DialogueResponse { .. })
    {
        world
            .lease()
            .await
            .task_dialogues
            .get(&player.name)
            .map(|dialogue| dialogue.requires_entity_target())
    } else {
        None
    };
    let preserves_assistant = preserves_assistant_for_dead_detached_dialogue(
        player.dead,
        detached_dead_dialogue_target,
        msg,
    );
    if origin == CommandOrigin::Client
        && !preserves_assistant
        && crate::assistant::is_manual_override_command(msg)
    {
        let (stopped, navigation) = {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                world.assistant_exchanges.remove(&player.name);
                let stopped = world
                    .assistant_runtimes
                    .get_mut(&player.name)
                    .and_then(|runtime| {
                        crate::assistant::manual_override(
                            runtime,
                            &player.assistant_profile,
                            now_ms,
                        )
                    });
                let navigation = world.assistant_navigations.remove(&player.name);
                (stopped, navigation)
            })
            .await;
            job_result
        };
        if let Some(message) = stopped {
            // This state change is deliberately queued before the direct
            // command result: the action arbiter has already revoked the
            // assistant run before manual gameplay is evaluated.
            send!(writer, message);
        }
        if let Some(navigation) = navigation {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    movement::retain_stopped_route_checkpoint(
                        player,
                        &navigation.map_id,
                        navigation.last_accepted_checkpoint,
                    );
                })
            })
            .await;
            send!(
                writer,
                crate::assistant::motion_stopped(
                    &navigation,
                    player,
                    now_ms,
                    xlqy3_shared::models::MotionStopReason::ManualOverride,
                )
            );
        }
    }

    Ok(false)
}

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
        C2sMsg::AssistantExchange { kind, running } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    tracing::debug!(
                        player = %player.name,
                        ?kind,
                        running,
                        "received assistant exchange command"
                    );
                    let messages =
                        assistant_exchange::command_in(player, job_world, kind, running, now_ms);
                    for message in messages {
                        send!(writer, message);
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Sit => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // RecvSpcSit itself trusts the selected client after the same
                    // death guard as the Windows server. DoSit owns mount, costume,
                    // faint, and prior-Stand validation on the browser side.
                    if !player.dead {
                        clear_basic_attack(player);
                        cancel_pending_skill_cast(player);
                        player.pending_resource_action = None;
                        movement::stand(player, player.move_direction);
                        player.entity_state = EntityState::Sit;
                        player.appearance_action = 0;
                        // RecvSpcSit clears the source item preparation timer and
                        // ends the magic report pool and window (GameMain.cpp:1994-1995).
                        player.pending_item_use = None;
                        player.source_magic_hit_pool = 0;
                        player.source_magic_window_secs = 0;
                        let world = &mut *job_world;
                        if let Some(online) = world.online.get_mut(&player.name) {
                            online.move_running = false;
                            online.entity_state = EntityState::Sit;
                            online.appearance_action = 0;
                            online.pending_item_use = None;
                            online.pending_resource_action = None;
                        }
                        if let Some(map) = world.maps.get(&player.map) {
                            map.broadcast(S2cMsg::PlayerSit {
                                id: crate::world::player_entity_id(&player.name),
                            });
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::Revive { method } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    if !player.dead {
                        send!(
                            writer,
                            rejected_player_action(
                                player,
                                ActionKind::Revive,
                                &crate::world::player_entity_id(&player.name),
                                "复活",
                                "not-dead",
                            )
                        );
                        return Ok(());
                    }

                    let mut enter_map = None;
                    let mut scripted_messages = None;
                    let result = if method == crate::death::REVIVE_PILL {
                        let advance =
                            run_source_revival_pill_script_in(player, job_world, visibility)?;
                        if player.dead {
                            Err(crate::death::ReviveFailure::MissingPill)
                        } else {
                            anyhow::ensure!(
                                advance.mutated
                                    && advance.effects.inventory_changed
                                    && advance.effects.state_changed,
                                "source revival pill completed without its item/state mutation"
                            );
                            anyhow::ensure!(
                                advance.world_actions.iter().all(|action| matches!(
                                    action,
                                    crate::task_ir::TaskWorldAction::ActorEffect(_)
                                )),
                                "source revival pill attempted an unsupported world action"
                            );
                            let world_actions = advance.world_actions;
                            let mut messages = task_presentation_messages(&advance.effects);
                            messages.extend(task_mutation_messages_in(
                                player,
                                job_world,
                                &advance.effects,
                            ));
                            scripted_messages = Some(messages);
                            player_state_publications.push(PlayerStatePublication {
                                player: player.clone(),
                            });
                            if !world_actions.is_empty() {
                                task_world_publications.push(TaskWorldPublication {
                                    actions: world_actions,
                                });
                            }
                            Ok(crate::death::ReviveSuccess {
                                method,
                                gold_spent: 0,
                                consumed_pill: true,
                            })
                        }
                    } else if method == crate::death::REVIVE_RETURN_CITY {
                        let (return_map, return_x, return_y) = {
                            let world = &mut *job_world;
                            source_return_destination(&world, player)
                        };
                        let life_max = world_job::run_in(job_world, player, |world, job_player| {
                            world_job::with_player(world, job_player, |world, player| {
                                crate::effects::effective_player_stats(player, &world.data.skills)
                                    .life_max
                            })
                        });
                        player.map = return_map;
                        player.x = return_x;
                        player.y = return_y;
                        crate::death::revive_returning_to_city(player, life_max);
                        for closed in
                            crate::world::task_dialogues::end_for_travel(job_world, player)
                        {
                            send!(writer, closed);
                        }
                        movement::reset_run(player);
                        clear_basic_attack(player);
                        let view;
                        let (npcs, items, pk_mode, receiver) = {
                            let world = &mut *job_world;
                            world.ensure_map_populated(&player.map);
                            relocate_blocked_player(&world, player);
                            view = world.client_view(&player.map, player.x, player.y);
                            match world.maps.get(&player.map) {
                                Some(map) => (
                                    world.visible_entities_at(
                                        &player.map,
                                        player.x,
                                        player.y,
                                        &player.name,
                                    ),
                                    world.visible_floor_items_at(&player.map, player.x, player.y),
                                    map.pk_mode,
                                    Some(map.subscribe()),
                                ),
                                None => (Vec::new(), Vec::new(), 1, None),
                            }
                        };
                        *map_rx = receiver;
                        visibility.reset_with_items(&player.map, view, &npcs, &items);
                        // Owned before the statement: a guard temporary would live through it.
                        let portals = job_world.data.source_portals.portal_markers(&player.map);
                        enter_map = Some(S2cMsg::EnterMap {
                            map_id: player.map.clone(),
                            x: player.x,
                            y: player.y,
                            direction: Some(player.move_direction),
                            npcs,
                            items,
                            pk_mode,
                            portals,
                        });
                        Ok(crate::death::ReviveSuccess {
                            method,
                            gold_spent: 0,
                            consumed_pill: false,
                        })
                    } else {
                        let (pk_mode, life_max) = {
                            let world = &mut *job_world;
                            (
                                world.maps.get(&player.map).map_or(1, |map| map.pk_mode),
                                crate::effects::effective_player_stats(player, &world.data.skills)
                                    .life_max,
                            )
                        };
                        crate::death::revive_on_site_with_life_max(
                            player, method, pk_mode, false, life_max,
                        )
                    };

                    let success = match result {
                        Ok(success) => success,
                        Err(failure) => {
                            let (reason, text) = match failure {
                                crate::death::ReviveFailure::NotDead => {
                                    ("not-dead", xlqy3_shared::tr!("当前状态不能复活"))
                                }
                                crate::death::ReviveFailure::NotEnoughGold => {
                                    ("not-enough-gold", xlqy3_shared::tr!("金钱不足"))
                                }
                                crate::death::ReviveFailure::MissingPill => {
                                    ("missing-pill", xlqy3_shared::tr!("身上好像没有带还魂丹"))
                                }
                                crate::death::ReviveFailure::ArenaLimit => {
                                    ("arena-limit", xlqy3_shared::tr!("比武时最多原地复活3次"))
                                }
                                crate::death::ReviveFailure::OtherPlayerOnly => (
                                    "other-player-only",
                                    xlqy3_shared::tr!("只能由其他玩家施放复活"),
                                ),
                                crate::death::ReviveFailure::InvalidMethod => {
                                    ("invalid-method", xlqy3_shared::tr!("无效的复活方式"))
                                }
                            };
                            send!(
                                writer,
                                rejected_player_action(
                                    player,
                                    ActionKind::Revive,
                                    &crate::world::player_entity_id(&player.name),
                                    "复活",
                                    reason,
                                )
                            );
                            send!(
                                writer,
                                S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: text.into(),
                                }
                            );
                            // GameMain.cpp:20535-20573 `SpcRelive`: the arena limit and
                            // both 金钱不足 branches re-send `\Talk\主角\主角死亡.txt`,
                            // so the dead player always gets the revive menu back.
                            if matches!(
                                failure,
                                crate::death::ReviveFailure::NotEnoughGold
                                    | crate::death::ReviveFailure::ArenaLimit
                            ) && player.dead
                            {
                                let (mut publication, advance) =
                                    begin_source_player_death_dialogue_in(player, job_world)
                                        .context("selected source revive-menu resend failed")?;
                                let task_messages =
                                    task_mutation_messages_in(player, job_world, &advance.effects);
                                publication.synchronize_durable_variables(player);
                                publication.publish_in(job_world);
                                for message in advance.presentation_messages {
                                    send!(writer, message);
                                }
                                if let Some(message) = advance.message {
                                    send!(writer, message);
                                }
                                for message in task_messages {
                                    send!(writer, message);
                                }
                            }
                            return Ok(());
                        }
                    };

                    let active_dialogue = { job_world.task_dialogues.get(&player.name).cloned() };
                    if let Some(mut dialogue) = active_dialogue {
                        let dialogue_before = dialogue.clone();
                        let ended = dialogue.abort_for_authoritative_lifecycle()?;
                        task_dialogue_publications.push(TaskDialoguePublication {
                            player_name: player.name.clone(),
                            before: Some(dialogue_before),
                            client_variables: dialogue.connection_client_variables().clone(),
                            screen_fade: dialogue.connection_screen_fade().clone(),
                            compact_selection: dialogue.connection_compact_selection(),
                            after: None,
                        });
                        for message in ended.presentation_messages {
                            send!(writer, message);
                        }
                        if let Some(message) = ended.message {
                            send!(writer, message);
                        }
                    }

                    movement::reset_run(player);
                    clear_basic_attack(player);
                    if method != crate::death::REVIVE_RETURN_CITY
                        && method != crate::death::REVIVE_PILL
                    {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::Revive,
                            ActionResultKind::Accepted,
                            &crate::world::player_entity_id(&player.name),
                            "复活",
                            player.x,
                            player.y,
                            if success.consumed_pill {
                                crate::death::REVIVAL_PILL
                            } else {
                                ""
                            },
                            u32::from(success.method),
                            &player.map,
                            "",
                        )
                    );
                    if let Some(enter_map) = enter_map {
                        npc_motion::write_projection_in(job_world, &player.map, writer, enter_map)?;
                    }
                    if let Some(messages) = scripted_messages {
                        for message in messages {
                            send!(writer, message);
                        }
                    } else {
                        send!(writer, state_update_with(player, &job_world.data));
                        send!(writer, inventory_update(player));
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::SetMount { mounted } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let now = simulation_clock.now();
                    let had_equipped_item = player.has_mount_equipped();
                    let known_mount = world_job::run_in(job_world, player, |w, job_player| {
                        world_job::with_player(w, job_player, |w, player| {
                            w.data.mounts.synchronize_player(player)
                        })
                    });
                    let (map_pk_mode, arena_name, ground_obstructed) = {
                        let w = &mut *job_world;
                        (
                            w.maps.get(&player.map).map_or(1, |map| map.pk_mode),
                            player.map.contains("比武场"),
                            if mounted {
                                // A rider can escape a pocket by mounting here.
                                !w.data.passability.is_passable(&player.map, player.x, player.y, false)
                            } else {
                                !w.data.passability.can_dismount_at(&player.map, player.x, player.y)
                            },
                        )
                    };
                    let currently_mounted = player.is_mounted();
                    let mut state_changed = false;
                    let paused = crate::mounts::pause_refuses(player, now);
                    let reason = if currently_mounted == mounted {
                        None
                    } else if paused.is_some() {
                        paused.as_deref()
                    } else if player.dead {
                        Some(xlqy3_shared::tr!("死亡状态不能上下坐骑"))
                    } else if mounted && !had_equipped_item {
                        Some(xlqy3_shared::tr!("你还没有装备坐骑"))
                    } else if mounted && !known_mount {
                        Some(xlqy3_shared::tr!("装备的坐骑数据无效"))
                    } else if mounted && player.pk != 0 {
                        Some(xlqy3_shared::tr!("PK时不能上坐骑"))
                    } else if mounted && arena_name {
                        Some(xlqy3_shared::tr!("比武场不能上坐骑"))
                    } else if mounted && map_pk_mode >= 3 {
                        Some(xlqy3_shared::tr!("比武地图不能上坐骑"))
                    } else if player.on_sale {
                        Some(xlqy3_shared::tr!("摆摊时不能上坐骑"))
                    } else if player.is_body_transformed() {
                        Some(xlqy3_shared::tr!("该状态不能上坐骑"))
                    } else if ground_obstructed {
                        // GameMain::GetDownMount checks the ground before NPC_STAND,
                        // including an attempt to mount rather than dismount.
                        Some(xlqy3_shared::tr!("不能在这里下坐骑"))
                    } else if !matches!(
                        player.entity_state,
                        EntityState::Stand | EntityState::MountedStand
                    ) || player.move_running
                        || player.basic_attack_phase != BASIC_ATTACK_IDLE
                    {
                        Some(xlqy3_shared::tr!("只能在站立状态上下坐骑"))
                    } else {
                        crate::mounts::speed_effect_refuses(player, mounted)
                    };

                    if let Some(reason) = reason {
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: reason.into(),
                            }
                        );
                    } else if currently_mounted != mounted {
                        enter_current_stand_state_in(player, job_world);
                        player.mount_active = mounted;
                        player.last_mount_toggle = Some(now);
                        player.knocked_off_mount = false;
                        state_changed = true;
                    }
                    let w = &mut *job_world;
                    w.data.mounts.synchronize_player(player);
                    if let Some(online) = w.online.get_mut(&player.name) {
                        online.mount_active = player.mount_active;
                        online.mount_id = player.mount_id;
                        online.speed = player.speed;
                        online.last_mount_toggle = player.last_mount_toggle;
                        online.knocked_off_mount = player.knocked_off_mount;
                    }
                    if state_changed {
                        if let Some(map) = w.maps.get(&player.map) {
                            map.broadcast(S2cMsg::NpcChanged {
                                npc: crate::world::player_view(player, &w.data),
                            });
                        }
                    }
                    send!(writer, mount_appearance(player, &job_world.data));
                    send!(writer, state_update_with(player, &job_world.data));
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::SetPkMode { mode } => {
            // A world job (stage 3a): it runs on the world's copy of the
            // player (`session::world_job`).
            let now = simulation_clock.now();
            let replies = world_job::run(world, player, |world, name| {
                world_job::set_pk_mode(world, name, mode, now)
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
