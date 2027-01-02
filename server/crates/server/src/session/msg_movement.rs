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
        C2sMsg::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // A finished release tail must not keep blocking movement.
                    let _ = skill_release::finish_due(player, simulation_clock.now());
                    let run_start = if player.dead {
                        None
                    } else {
                        Some(movement::begin_run(player, speed))
                    };
                    if run_start == Some(movement::RunStart::StartedAtServerSpeed) {
                        // The `速度` correction: the run goes on at this speed.
                        send!(writer, state_update_with(player, &job_world.data));
                    }
                    if !matches!(
                        run_start,
                        Some(
                            movement::RunStart::Started | movement::RunStart::StartedAtServerSpeed
                        )
                    ) {
                        // Source RecvSpcRun: dead and stall owners are ignored.
                        tracing::info!(
                            player = %player.name,
                            map = %player.map,
                            claimed_x = x,
                            claimed_y = y,
                            dest_x,
                            dest_y,
                            claimed_speed = speed,
                            authoritative_speed = movement::authoritative_speed(player),
                            alive = !player.dead,
                            ?run_start,
                            "Refused movement run",
                        );
                        match run_start {
                            Some(movement::RunStart::Casting) => {
                                // Keep the client standing where the server is.
                                send!(
                                    writer,
                                    S2cMsg::MoveResult {
                                        x: player.x,
                                        y: player.y,
                                        accepted: false,
                                    }
                                );
                            }
                            _ => {}
                        }
                    } else {
                        clear_basic_attack(player);
                        cancel_pending_skill_cast(player);
                        let interrupted_resource =
                            interrupt_pending_resource_action(player, "interrupted-by-movement");
                        // Source RecvSpcRun clears the delayed "准备使用" item timer
                        // on every accepted Run, including the first manual/assistant
                        // packet. Rejected movement must leave that timer untouched.
                        player.pending_item_use = None;
                        player.entity_state = EntityState::Run;
                        player.appearance_action = 0;
                        player.move_run_dest = Some((dest_x, dest_y));
                        let w = &mut *job_world;
                        // A source ground click during an Assistant route is still a
                        // RecvSpcRun. Its rollback origin is the last server-accepted
                        // Pos, not this Web actor's between-waypoint frame position.
                        if origin == CommandOrigin::Client {
                            if let Some((x, y)) = assistant_motion::defer_client_run(
                                player,
                                &mut *w,
                                (dest_x, dest_y),
                            ) {
                                player.move_run_start_x = x;
                                player.move_run_start_y = y;
                            }
                        }
                        if let Some(online) = w.online.get_mut(&player.name) {
                            online.move_running = true;
                            online.move_run_dest = player.move_run_dest;
                            online.move_run_start_x = player.move_run_start_x;
                            online.move_run_start_y = player.move_run_start_y;
                            online.entity_state = player.entity_state;
                            online.appearance_action = 0;
                            online.pending_resource_action = None;
                            online.pending_item_use = None;
                        }
                        // A source ground click during an assistant-owned run changes
                        // only m_Dest; the old path and Assistant state survive until
                        // the natural callback or a nonterminal waypoint boundary.
                        if origin == CommandOrigin::Client {
                            assistant_motion::publish_legacy_player_run(
                                &w,
                                player,
                                (x, y),
                                (dest_x, dest_y),
                            );
                        }
                        if let Some(interrupted) = interrupted_resource {
                            send!(writer, interrupted);
                        }
                        tracing::trace!(
                            player = %player.name,
                            map = %player.map,
                            authoritative_x = player.x,
                            authoritative_y = player.y,
                            claimed_x = x,
                            claimed_y = y,
                            dest_x,
                            dest_y,
                            speed,
                            "Accepted movement run",
                        );
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::Stand {
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let source_expression = appearance_action != 0;
                    let throttled = source_expression
                        && player.last_appearance_action.is_some_and(|last| {
                            simulation_clock.now().duration_since(last) < Duration::from_secs(1)
                        });
                    let cancelling_expression = source_expression && player.appearance_action != 0;
                    let effective_action = if cancelling_expression {
                        0
                    } else {
                        appearance_action
                    };
                    let rejection = if throttled {
                        Some("appearance-action-throttled")
                    } else if cancelling_expression {
                        None
                    } else {
                        source_expression
                            .then(|| appearance_action_rejection(player, appearance_action))
                            .flatten()
                    };
                    if let Some(reason) = rejection {
                        send!(
                            writer,
                            rejected_player_action(
                                player,
                                ActionKind::Interact,
                                &crate::world::player_entity_id(&player.name),
                                appearance_action_name(appearance_action)
                                    .unwrap_or(xlqy3_shared::tr!("表情")),
                                reason,
                            )
                        );
                    } else if !player.dead {
                        // The map excludes the owner from its own action broadcasts.
                        // A server-driven assistant has no local DoStand prediction,
                        // so return the correlated cancellation as well as broadcasting it.
                        let interrupted_resource =
                            interrupt_pending_resource_action(player, "interrupted-by-action");
                        enter_stand_state_in(player, job_world, direction);
                        player.appearance_action = effective_action;
                        if source_expression {
                            player.last_appearance_action = Some(simulation_clock.now());
                        }
                        let world = &mut *job_world;
                        let stopped_motion = (origin == CommandOrigin::Client)
                            .then(|| {
                                assistant_motion::retire_client_stand(player, &mut *world, now_ms)
                            })
                            .flatten();
                        if let Some(online) = world.online.get_mut(&player.name) {
                            online.appearance_action = effective_action;
                            online.last_appearance_action = player.last_appearance_action;
                        }
                        if let Some(map) = world.maps.get(&player.map) {
                            if let Some(interrupted) = &interrupted_resource {
                                map.broadcast(interrupted.clone());
                            }
                            map.broadcast(S2cMsg::PlayerStand {
                                id: crate::world::player_entity_id(&player.name),
                                x,
                                y,
                                direction: player.move_direction,
                                appearance_action: effective_action,
                                contact_name: contact_name.clone(),
                            });
                        }
                        if let Some(interrupted) = interrupted_resource {
                            send!(writer, interrupted);
                        }
                        if let Some(stopped) = stopped_motion {
                            send!(writer, stopped);
                        }
                        if cancelling_expression {
                            send!(
                                writer,
                                S2cMsg::PlayerStand {
                                    id: crate::world::player_entity_id(&player.name),
                                    x: player.x,
                                    y: player.y,
                                    direction: player.move_direction,
                                    appearance_action: 0,
                                    contact_name: String::new(),
                                }
                            );
                        } else if let Some(name) = appearance_action_name(appearance_action) {
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::Interact,
                                    ActionResultKind::Accepted,
                                    &crate::world::player_entity_id(&player.name),
                                    name,
                                    player.x,
                                    player.y,
                                    "",
                                    0,
                                    &player.map,
                                    "",
                                )
                            );
                        }
                        tracing::trace!(
                            player = %player.name,
                            map = %player.map,
                            authoritative_x = player.x,
                            authoritative_y = player.y,
                            claimed_x = x,
                            claimed_y = y,
                            direction = player.move_direction,
                            appearance_action = effective_action,
                            contact_name,
                            "Accepted movement stand",
                        );
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Jump {
            x,
            y,
            dest_x,
            dest_y,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let now = simulation_clock.now();
                    // Boxed: keeps the large dispatch future's size unchanged.
                    jump::handle_request_in(
                        player,
                        job_world,
                        writer,
                        (x, y),
                        (dest_x, dest_y),
                        now,
                    )?;
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::Move { dest_x, dest_y } => {
            if player.entity_state == EntityState::Jump {
                let now = simulation_clock.now();
                if let Err(rejection) = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        jump::accept_checkpoint(player, (dest_x, dest_y), now)
                    })
                })
                .await
                {
                    let point = (dest_x, dest_y);
                    return Box::pin(jump::reject_checkpoint(
                        player, world, writer, point, rejection,
                    ))
                    .await;
                }
            }
            // The Run/Jump state, then the distance the player can have run
            // (`movement::client_position_decision`).
            let before_position = (player.x, player.y);
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    movement::refresh_checkpoint_window(player, simulation_clock.now());
                })
            })
            .await;
            let checkpoint_origin = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    assistant_motion::owned_checkpoint_origin(player, &w)
                })
            })
            .await;
            let accepted_position = checkpoint_origin.unwrap_or(before_position);
            let checkpoint_at = simulation_clock.now();
            let decision = movement::client_position_decision(
                player,
                accepted_position,
                (dest_x, dest_y),
                checkpoint_at,
            );
            if decision == movement::SourceCheckpointDecision::Ignored {
                // The Windows server silently discards a position packet while
                // standing, dead, or in another non-movement state.
                return Ok(());
            }
            let (vx, vy, accepted) = match decision {
                movement::SourceCheckpointDecision::Accepted => {
                    // Source RecvSpcPos never checks map obstacles; only
                    // server-owned Assistant routes do.
                    let passable = checkpoint_origin.is_none() || {
                        // A world job (stage 3a-5, `session::world_job`).
                        let job_result = world_job::on_world(world, |job_world| {
                            let w = &mut *job_world;
                            {
                                w.data.passability.is_passable(
                                    &player.map,
                                    dest_x,
                                    dest_y,
                                    player.is_mounted(),
                                )
                            }
                        })
                        .await;
                        job_result
                    };
                    if passable {
                        (dest_x, dest_y, true)
                    } else {
                        tracing::info!(
                            player = %player.name,
                            map = %player.map,
                            from_x = player.x,
                            from_y = player.y,
                            dest_x,
                            dest_y,
                            mounted = player.is_mounted(),
                            "Rejected impassable client position",
                        );
                        let (x, y) = checkpoint_origin.unwrap_or((player.x, player.y));
                        (x, y, false)
                    }
                }
                movement::SourceCheckpointDecision::RollbackTooFar
                | movement::SourceCheckpointDecision::RollbackTooFast => {
                    tracing::warn!(
                        player = %player.name,
                        map = %player.map,
                        from = ?accepted_position,
                        dest_x,
                        dest_y,
                        "Refused a position the player cannot have run to",
                    );
                    (accepted_position.0, accepted_position.1, false)
                }
                movement::SourceCheckpointDecision::Ignored => unreachable!(),
            };
            if accepted {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        movement::spend_run_allowance(
                            player,
                            accepted_position,
                            (vx, vy),
                            checkpoint_at,
                        );
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.x = vx;
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.y = vy;
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        movement::record_checkpoint(player);
                    })
                })
                .await;
            } else if checkpoint_origin.is_some() {
                // The source client DoStands after SendSpcPos correction. The
                // browser's rejected MoveResult stops prediction but cannot
                // retire an independently versioned Assistant motion plan.
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.x = vx;
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.y = vy;
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        enter_stand_state_in(player, job_world, player.move_direction)
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.pending_item_use = None;
                    })
                })
                .await;
            }
            // Both accepted positions and source rollback are authoritative for
            // combat/visibility. Keep the online mirror's timer in lockstep.
            let stopped_motion = {
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    if accepted {
                        assistant_motion::accept_client_checkpoint(player, &mut *w, (vx, vy));
                    }
                    let stopped = if !accepted && checkpoint_origin.is_some() {
                        w.assistant_navigations.remove(&player.name).map(|route| {
                            if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                if runtime.run_id == route.run_id
                                    && runtime.revision == route.runtime_revision
                                {
                                    runtime.navigation_stopped(route.navigation_id);
                                }
                            }
                            let stopped = assistant_motion::publish_stopped_route(
                                player,
                                &w,
                                &route,
                                now_ms,
                                xlqy3_shared::models::MotionStopReason::ActorStateChanged,
                            );
                            if let Some(map) = w.maps.get(&player.map) {
                                map.broadcast(S2cMsg::PlayerStand {
                                    id: crate::world::player_entity_id(&player.name),
                                    x: vx,
                                    y: vy,
                                    direction: player.move_direction,
                                    appearance_action: 0,
                                    contact_name: String::new(),
                                });
                            }
                            stopped
                        })
                    } else {
                        None
                    };
                    if let Some(ps) = w.online.get_mut(&player.name) {
                        ps.x = vx;
                        ps.y = vy;
                        ps.move_running = player.move_running;
                        ps.move_direction = player.move_direction;
                        ps.entity_state = player.entity_state;
                        ps.appearance_action = player.appearance_action;
                        ps.pending_item_use = player.pending_item_use.clone();
                        ps.move_run_start_x = player.move_run_start_x;
                        ps.move_run_start_y = player.move_run_start_y;
                        ps.move_window_started = player.move_window_started;
                        ps.move_checkpoints = player.move_checkpoints;
                        ps.run_allowance = player.run_allowance;
                    }
                    stopped
                })
                .await;
                job_result
            };
            send!(
                writer,
                S2cMsg::MoveResult {
                    x: vx,
                    y: vy,
                    accepted,
                }
            );
            if let Some(stopped) = stopped_motion {
                send!(writer, stopped);
            }
            if (accepted || before_position != (vx, vy))
                && visibility.needs_refresh(&player.map, player.x, player.y)
            {
                let (view, npcs, items) = {
                    // A world job (stage 3a-5, `session::world_job`).
                    let job_result = world_job::on_world(world, |job_world| {
                        let w = &mut *job_world;
                        w.ensure_map_populated(&player.map);
                        let view = w.client_view(&player.map, player.x, player.y);
                        let entities = w.visible_entities_in(&player.map, &view, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        if let Some(map) = w.maps.get(&player.map) {
                            map.broadcast(S2cMsg::NpcChanged {
                                npc: crate::world::player_view(player, &w.data),
                            });
                        }
                        (view, entities, items)
                    })
                    .await;
                    job_result
                };
                let snapshot = visibility.replace_with_items(&player.map, view, &npcs, &items);
                npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
            }
            // Source KmNpc::OnRun: on reaching a path point inside a map trap
            // the client sends NM_RUN_SCRIPT for the trap and stands. The web
            // client has no trap quads, so the server detects the same point.
            if accepted && checkpoint_origin.is_none() && origin == CommandOrigin::Client {
                let (trap, script_running) = {
                    // A world job (stage 3a-5, `session::world_job`).
                    let job_result = world_job::on_world(world, |job_world| {
                        let w = &mut *job_world;
                        {
                            (
                                w.data
                                    .passability
                                    .client_trap_script_at(&player.map, vx, vy)
                                    .map(|script| {
                                        w.data.source_portals.client_trap_action(
                                            &player.map,
                                            vx,
                                            vy,
                                            script,
                                        )
                                    }),
                                w.task_dialogues.contains_key(&player.name),
                            )
                        }
                    })
                    .await;
                    job_result
                };
                if let Some(trap) = trap.filter(|_| !script_running) {
                    tracing::info!(player = %player.name, map = %player.map, trap = %trap.id, "Entered map trap");
                    // DoStand: the rejected-position reply makes the client
                    // stand here and send its Stand, which is broadcast.
                    send!(
                        writer,
                        S2cMsg::MoveResult {
                            x: vx,
                            y: vy,
                            accepted: false,
                        }
                    );
                    if trap.transition {
                        return Box::pin(handle_msg_inner(
                            C2sMsg::UsePortal { portal_id: trap.id },
                            origin,
                            player,
                            world,
                            writer,
                            map_rx,
                            visibility,
                            publications,
                            teleport_publications,
                            session_teleport_publications,
                            floor_pickup_publications,
                            player_state_publications,
                            task_dialogue_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        ))
                        .await;
                    }
                    let script = if trap.script.is_empty() {
                        None
                    } else {
                        // A world job (stage 3a-5, `session::world_job`).
                        let job_result = world_job::on_world(world, |job_world| {
                            let w = &mut *job_world;
                            {
                                w.data
                                    .task_ir
                                    .as_ref()
                                    .and_then(|ir| ir.script(&trap.script))
                                    .cloned()
                            }
                        })
                        .await;
                        job_result
                    };
                    match script {
                        Some(script) => {
                            return Box::pin(run_selected_source_script(
                                script,
                                trap.id.clone(),
                                &trap.id,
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
                        None => tracing::warn!(
                            player = %player.name,
                            trap = %trap.id,
                            script = %trap.script,
                            "Map trap has no selected source script",
                        ),
                    }
                }
            }
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
