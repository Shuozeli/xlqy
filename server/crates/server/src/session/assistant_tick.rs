use super::*;


pub(super) fn run_assistant_main_loop_in(
    w: &mut crate::world::World,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    visibility: &SessionVisibility,
    source_callback: Option<u64>,
    now_ms: u64,
) -> (
    Vec<crate::assistant::Intent>,
    Option<S2cMsg>,
    Option<crate::assistant::default_attack::Loaded>,
    Vec<String>,
) {
    let mut notices = Vec::new();
    let mut tail_snapshot = None;
    let mut loaded_attacks = None;
    let intents = world_job::run_leased(w, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            if source_callback.is_some() {
                loaded_attacks = assistant_default_attack::while_running(player, w);
                if loaded_attacks.is_some() {
                    w.snapshot_player_nonblocking(account, revision, player);
                }
            }
            // Movement and completions are handled on every 100 ms tick, new
            // decisions once a second: only then look around.
            let decides = w
                .assistant_runtimes
                .get(&player.name)
                .is_some_and(|runtime| runtime.pending_main_loop_counter(now_ms).is_some());
            let observation =
                decides.then(|| assistant_pickup::observe(player, w, visibility));
            let runtime = w.assistant_runtimes.entry(player.name.clone()).or_default();
            // Enforce XLQY 3.0 华中禁挂 policy even if the character walked or
            // teleported into a forbidden map while 仙侣助手 was already running.
            if runtime.phase != crate::assistant::Phase::Idle
                && crate::v3_rules::can_use_afk_on_map(&player.map).is_err()
            {
                let stop_intents = runtime.stop(crate::assistant::StopReason::ExclusiveActivity);
                tail_snapshot = Some(crate::assistant::snapshot(
                    runtime,
                    &player.assistant_profile,
                ));
                return stop_intents;
            }
            if runtime.pending_action_id.is_some()
                && player.pending_skill_cast.is_none()
                && player.pending_resource_action.is_none()
            {
                let action_id = runtime.pending_action_id.expect("checked pending action");
                runtime.action_resolved(action_id, true, true, now_ms);
            }
            let intents = match &observation {
                Some(observation) => runtime.main_loop_tick(
                    now_ms,
                    &observation.player,
                    &observation.targets,
                    &observation.skills,
                ),
                None => {
                    runtime.take_main_loop_callback(now_ms);
                    Vec::new()
                }
            };
            notices = runtime.take_notices();
            if intents.is_empty() {
                tail_snapshot = Some(crate::assistant::snapshot(
                    runtime,
                    &player.assistant_profile,
                ));
            }
            intents
        })
    });
    (intents, tail_snapshot, loaded_attacks, notices)
}

pub(crate) async fn handle_assistant_tick(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // Every WebSocket session uses this callback, including idle runs.
    // Drain committed peer/timer receipts, read the clock, evaluate medicine,
    // and (when idle) finish the callback in one world lease.
    let (receipts, now_ms, medicine_eval, idle_done) = world_job::on_world(world, |w| {
        let receipts = world_job::run_leased(w, player, |w, job_player| {
            world_job::with_player(w, job_player, |w, player| {
                let receipts = assistant_statistics::drain_receipts(player, &mut *w);
                if receipts.statistics_changed {
                    w.snapshot_player_nonblocking(account, revision, player);
                }
                receipts
            })
        });
        let now_ms = w.simulation_clock.unix_time_ms();
        let medicine_eval = assistant_medicine::evaluate_in(player, w, now_ms);
        let idle_done = if medicine_eval.is_none() {
            let active = w.assistant_navigations.contains_key(&player.name)
                || w.assistant_exchanges.contains_key(&player.name)
                || w.assistant_runtimes
                    .get(&player.name)
                    .is_some_and(|runtime| runtime.phase != crate::assistant::Phase::Idle);
            if !active {
                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                    runtime.take_main_loop_callback(now_ms);
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        (receipts, now_ms, medicine_eval, idle_done)
    })
    .await;
    receipts.deliver(writer).await?;
    if idle_done {
        return Ok(());
    }
    let source_callback = match medicine_eval {
        Some(evaluated) => {
            assistant_medicine::finish_decision(
                evaluated,
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                map_rx,
                visibility,
                now_ms,
            )
            .await?
        }
        None => None,
    };
    if let Some(callback_counter) = source_callback {
        assistant_maintenance::execute(
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
            callback_counter,
        )
        .await?;
    }
    // In the source frame GameMain::OnTimerEvent (and Assistant::MainLoop)
    // precedes KmNpc::Activate/OnRun. Snapshot the exchange range before this
    // session tick advances its retained route: entering the rectangle later
    // in this same callback cannot retroactively send the exchange script.
    let (exchange_outside_at_source_callback, exchange_run_issued_before_navigation, active) =
        if source_callback.is_some() {
            world_job::on_world(world, |w| {
                let outside = w
                    .assistant_exchanges
                    .get(&player.name)
                    .is_some_and(|exchange| {
                        !assistant_exchange::at_exchange_point(
                            player,
                            assistant_exchange::spec(exchange.kind).destination,
                        )
                    });
                let issued = world_job::run_leased(w, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        assistant_exchange::before_navigation_callback_in(player, w, now_ms)
                    })
                });
                let active = w.assistant_navigations.contains_key(&player.name)
                    || w.assistant_exchanges.contains_key(&player.name)
                    || w.assistant_runtimes
                        .get(&player.name)
                        .is_some_and(|runtime| runtime.phase != crate::assistant::Phase::Idle);
                if !active {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        runtime.take_main_loop_callback(now_ms);
                    }
                }
                (outside, issued, active)
            })
            .await
        } else {
            (false, false, true)
        };
    if !active {
        return Ok(());
    }
    let mut direct_messages = Vec::new();
    let mut moved = false;

    {
        let mut port = assistant_cast::SessionPort {
            account,
            revision,
            player,
            world,
            storage_url,
            map_rx,
            visibility,
            response: Out::new(),
        };
        assistant_motion::interrupt(&mut port, now_ms).await?;
        crate::session::outgoing::push_batch(writer, &mut port.response);
    }

    let (exchange_active, needs_near_refresh, deferred) = world_job::on_world(world, |w| {
        if w.assistant_navigations.contains_key(&player.name) {
            world_job::run_leased(w, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    if let Some(mut navigation) = w.assistant_navigations.remove(&player.name) {
                        let advance = crate::assistant::advance_navigation(
                            &mut navigation,
                            player,
                            w,
                            now_ms,
                        );
                        if navigation.presentation_replan.is_some() {
                            w.next_assistant_movement_id = w
                                .next_assistant_movement_id
                                .max(navigation.movement_id)
                                .saturating_add(1)
                                .max(1);
                            let movement_id = w.next_assistant_movement_id;
                            if let Some(messages) = crate::assistant::motion_replanned(
                                &mut navigation,
                                player,
                                movement_id,
                            ) {
                                direct_messages.extend(messages);
                            }
                        }
                        moved = (player.x, player.y)
                            != w.online
                                .get(&player.name)
                                .map(|online| (online.x, online.y))
                                .unwrap_or((player.x, player.y));
                        match advance {
                            crate::assistant::NavigationAdvance::Progress => {
                                w.assistant_navigations
                                    .insert(player.name.clone(), navigation);
                                w.ask_next_walk(player);
                            }
                            crate::assistant::NavigationAdvance::Reached => {
                                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                    runtime.navigation_reached(navigation.navigation_id);
                                }
                                player.move_running = false;
                                player.entity_state = EntityState::Stand;
                                direct_messages.push(crate::assistant::motion_stopped(
                                    &navigation,
                                    player,
                                    now_ms,
                                    xlqy3_shared::models::MotionStopReason::Arrived,
                                ));
                            }
                            crate::assistant::NavigationAdvance::RouteFinished => {
                                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                    runtime.navigation_stopped(navigation.navigation_id);
                                }
                                player.move_running = false;
                                player.entity_state = EntityState::Stand;
                                direct_messages.push(crate::assistant::motion_stopped(
                                    &navigation,
                                    player,
                                    now_ms,
                                    xlqy3_shared::models::MotionStopReason::Arrived,
                                ));
                            }
                            crate::assistant::NavigationAdvance::CheckpointRejected => {
                                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                    runtime.navigation_stopped(navigation.navigation_id);
                                }
                                player.move_running = false;
                                player.entity_state = EntityState::Stand;
                                direct_messages.push(S2cMsg::MoveResult {
                                    x: player.x,
                                    y: player.y,
                                    accepted: false,
                                });
                                direct_messages.push(crate::assistant::motion_stopped(
                                    &navigation,
                                    player,
                                    now_ms,
                                    xlqy3_shared::models::MotionStopReason::ActorStateChanged,
                                ));
                            }
                            crate::assistant::NavigationAdvance::Blocked
                            | crate::assistant::NavigationAdvance::TargetLost => {
                                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                    runtime.navigation_rejected(navigation.navigation_id);
                                }
                                player.move_running = false;
                                player.entity_state = EntityState::Stand;
                                direct_messages.push(crate::assistant::motion_stopped(
                                    &navigation,
                                    player,
                                    now_ms,
                                    xlqy3_shared::models::MotionStopReason::Blocked,
                                ));
                            }
                            crate::assistant::NavigationAdvance::MapChanged => {
                                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                                    runtime.navigation_rejected(navigation.navigation_id);
                                }
                                direct_messages.push(crate::assistant::motion_stopped(
                                    &navigation,
                                    player,
                                    now_ms,
                                    xlqy3_shared::models::MotionStopReason::MapChanged,
                                ));
                            }
                        }
                        let runtime_changed = w.online.get(&player.name).is_some_and(|online| {
                            online.move_checkpoints != player.move_checkpoints
                                || online.move_window_started != player.move_window_started
                                || online.move_running != player.move_running
                                || online.entity_state != player.entity_state
                        });
                        if moved || runtime_changed {
                            w.online.insert(player.name.clone(), player.clone());
                        }
                        if moved {
                            let view = crate::world::player_view(player, &w.data);
                            if let Some(map) = w.maps.get(&player.map) {
                                map.broadcast(S2cMsg::NpcChanged { npc: view });
                            }
                        }
                    }
                })
            });
            if moved {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            for message in &direct_messages {
                let motion_map_id = match message {
                    S2cMsg::ActorMotionPlan { plan } => Some(plan.map_id.as_str()),
                    S2cMsg::ActorMotionStopped { map_id, .. } => Some(map_id.as_str()),
                    _ => None,
                };
                if let Some(motion_map_id) = motion_map_id {
                    if let Some(map) = w.maps.get(motion_map_id) {
                        map.broadcast(message.clone());
                    }
                    if motion_map_id == player.map {
                        w.publish_same_map_team_event(player, message);
                    }
                }
            }
        }
        let needs_near_refresh = moved && visibility.needs_refresh(&player.map, player.x, player.y);
        let exchange_active = w.assistant_exchanges.contains_key(&player.name);
        let deferred = if !exchange_active && !needs_near_refresh {
            Some(run_assistant_main_loop_in(
                w,
                account,
                revision,
                player,
                visibility,
                source_callback,
                now_ms,
            ))
        } else {
            None
        };
        (exchange_active, needs_near_refresh, deferred)
    })
    .await;

    // Navigation may finish on the same assistant tick that begins an
    // exchange. Publish its terminal motion receipt before the exchange path
    // returns early.
    for message in direct_messages {
        send!(writer, message);
    }

    // RecvSpcRun/Stand refreshes the source near list once the player has
    // moved beyond half of its introduction window.
    if needs_near_refresh {
        let (view, npcs, items) = world_job::on_world(world, |w| {
            let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
            let items = w.visible_floor_items_at(&player.map, player.x, player.y);
            (w.client_view(&player.map, player.x, player.y), npcs, items)
        })
        .await;
        let snapshot = visibility.replace_with_items(&player.map, view, &npcs, &items);
        npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
    }

    if exchange_active {
        // Source OnSwapItem runs only inside the admitted one-second MainLoop.
        // Navigation above still advances on every 100 ms session tick, but
        // arrival, exhaustion, and task-script decisions must wait for the
        // next live callback rather than running ten times per source second.
        let exchange_decision_due = if source_callback.is_some() {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let w = &mut *job_world;
                let observation = assistant_pickup::observe(player, &w, visibility);
                let entered_after_source_callback = exchange_outside_at_source_callback
                    && w.assistant_exchanges
                        .get(&player.name)
                        .is_some_and(|exchange| {
                            assistant_exchange::at_exchange_point(
                                player,
                                assistant_exchange::spec(exchange.kind).destination,
                            )
                        });
                {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        let due = runtime.phase == crate::assistant::Phase::Exchanging
                            && runtime.pending_main_loop_counter(now_ms).is_some()
                            && !observation.player.dead
                            && player.entity_state != EntityState::Dead
                            && !entered_after_source_callback
                            && !exchange_run_issued_before_navigation;
                        runtime.exchange_callback(now_ms, &observation.player);
                        due
                    } else {
                        false
                    }
                }
            })
            .await;
            job_result
        } else {
            false
        };
        if !exchange_decision_due {
            return Ok(());
        }
        let (script, mut response) = {
            let mut port = assistant_cast::SessionPort {
                account,
                revision,
                player,
                world,
                storage_url,
                map_rx,
                visibility,
                response: Out::new(),
            };
            let script = assistant_exchange::tick(&mut port, now_ms).await?;
            (script, port.response)
        };
        crate::session::outgoing::push_batch(writer, &mut response);
        if let Some(script_id) = script {
            Box::pin(handle_authenticated_input(
                AuthenticatedInput::AssistantExchangeScript(script_id),
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                map_rx,
                visibility,
            ))
            .await?;
            tracing::debug!(
                player = %player.name,
                script = script_id,
                now_ms,
                "assistant exchange source script completed"
            );
        }
        return Ok(());
    }

    let (intents, idle_tail_snapshot, loaded_attacks, notices) = match deferred {
        Some(done) => done,
        None => {
            world_job::on_world(world, |w| {
                run_assistant_main_loop_in(
                    w,
                    account,
                    revision,
                    player,
                    visibility,
                    source_callback,
                    now_ms,
                )
            })
            .await
        }
    };

    for text in notices {
        send!(writer, system_line(text));
    }
    if let Some(loaded) = loaded_attacks {
        assistant_default_attack::announce(writer, player, &loaded, now_ms);
    }

    let mut intents: std::collections::VecDeque<_> = intents.into();
    while let Some(intent) = intents.pop_front() {
        #[cfg(test)]
        assistant_scenarios::observe_intent(&world.open(), player, &intent);
        match intent {
            crate::assistant::Intent::Protection { token } => {
                let (followups, mut response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let followups =
                        assistant_protection::execute(&mut port, &token, now_ms).await?;
                    (followups, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut response);
                intents.extend(followups);
            }
            crate::assistant::Intent::CoordinateCompanions { token } => {
                world_job::on_world(world, |job_world| {
                    assistant_companions::apply(&mut *job_world, player, &token);
                })
                .await;
            }
            crate::assistant::Intent::ReleaseCompanions { token } => {
                world_job::on_world(world, |job_world| {
                    assistant_companions::release(&mut *job_world, player, &token);
                })
                .await;
            }
            crate::assistant::Intent::OpenPackage {
                run_id,
                revision: runtime_revision,
                selection,
            } => {
                assistant_auto_open::execute(
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    writer,
                    map_rx,
                    visibility,
                    run_id,
                    runtime_revision,
                    selection,
                )
                .await?;
            }
            crate::assistant::Intent::UseEfficiencyCharm {
                run_id,
                revision: runtime_revision,
                selection,
            } => {
                assistant_efficiency::execute(
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    writer,
                    map_rx,
                    visibility,
                    now_ms,
                    run_id,
                    runtime_revision,
                    selection,
                )
                .await?;
            }
            crate::assistant::Intent::StateChanged { reason, .. } => {
                // A world job (stage 3a-5, `session::world_job`).
                let mut job_out = Out::new();
                let job_result = world_job::on_world(world, |job_world| {
                        let w = &mut *job_world;
                        let writer = &mut job_out;
                        {
                        if let Some(runtime) = w.assistant_runtimes.get(&player.name) {
                            let reason = match reason {
                                Some(crate::assistant::StopReason::UserRequested) => {
                                    xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested
                                }
                                Some(crate::assistant::StopReason::ManualOverride) => {
                                    xlqy3_shared::models::AssistantRuntimeStopReason::ManualOverride
                                }
                                Some(crate::assistant::StopReason::Dead) => {
                                    xlqy3_shared::models::AssistantRuntimeStopReason::Dead
                                }
                                Some(crate::assistant::StopReason::ExclusiveActivity) => {
                                    xlqy3_shared::models::AssistantRuntimeStopReason::ExclusiveActivity
                                }
                                None => xlqy3_shared::models::AssistantRuntimeStopReason::None,
                            };
                            send!(
                                writer,
                                crate::assistant::state_changed(
                                    runtime,
                                    &player.assistant_profile,
                                    reason,
                                    now_ms,
                                )
                            );
                        }
                        }
                })
                .await;
                writer.append(&mut job_out);
                job_result
            }
            ref navigation @ crate::assistant::Intent::NavigateToEntity { .. } => {
                let mut port = assistant_cast::SessionPort {
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                    response: Out::new(),
                };
                assistant_motion::chase(&mut port, navigation, now_ms).await?;
                crate::session::outgoing::push_batch(writer, &mut port.response);
            }
            ref navigation @ crate::assistant::Intent::NavigateToRoam { .. } => {
                let mut port = assistant_cast::SessionPort {
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                    response: Out::new(),
                };
                assistant_motion::roam(&mut port, navigation, now_ms).await?;
                crate::session::outgoing::push_batch(writer, &mut port.response);
            }
            crate::assistant::Intent::CancelNavigation { navigation_id, .. } => {
                let stopped = world_job::run(world, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        assistant_motion::cancel_navigation(player, &mut *w, navigation_id, now_ms)
                    })
                })
                .await;
                if let Some(stopped) = stopped {
                    send!(writer, stopped);
                }
            }
            crate::assistant::Intent::BasicAttack {
                target_entity_id, ..
            } => {
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Attack {
                        target_id: target_entity_id,
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                crate::session::outgoing::push_batch(writer, &mut response);
            }
            crate::assistant::Intent::StandForResourceCounterattack {
                run_id,
                revision: runtime_revision,
            } => {
                let owned = world
                    .lease()
                    .await
                    .assistant_runtimes
                    .get(&player.name)
                    .is_some_and(|runtime| {
                        runtime.run_id == run_id
                            && runtime.revision == runtime_revision
                            && runtime.phase != crate::assistant::Phase::Idle
                    });
                if !owned {
                    continue;
                }
                // Source AutoGet/AutoDig/AutoPeel call DoStand before queueing
                // Magic. The following NavigateToEntity must therefore plan
                // from a fresh NPC_STAND state, not reuse an existing Run.
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Stand {
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        appearance_action: 0,
                        contact_name: String::new(),
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                crate::session::outgoing::push_batch(writer, &mut response);
            }
            crate::assistant::Intent::CancelResourceAction { .. } => {
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Stand {
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        appearance_action: 0,
                        contact_name: String::new(),
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                crate::session::outgoing::push_batch(writer, &mut response);
            }
            crate::assistant::Intent::PrepareCombat { token } => {
                let (followups, mut response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let followups =
                        assistant_cast::prepare_combat(&mut port, world, &token).await?;
                    (followups, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut response);
                intents.extend(followups);
            }
            crate::assistant::Intent::UseSkill {
                action_id,
                target_entity_id,
                skill_id,
                ..
            } => {
                let (ready, mut preparation_response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let ready = assistant_cast::prepare(&mut port).await?;
                    (ready, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut preparation_response);
                if !ready {
                    let mut w = world.lease().await;
                    let observation = assistant_pickup::observe(player, &w, visibility);
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        if let Some(followups) = runtime.support_preparation_failed(
                            action_id,
                            &target_entity_id,
                            now_ms,
                            &observation.player,
                            &observation.targets,
                            &observation.skills,
                        ) {
                            intents.extend(followups);
                        } else {
                            runtime.action_resolved(action_id, false, false, now_ms);
                        }
                    }
                    continue;
                }
                let (target_x, target_y, target_type) = {
                    // A world job (stage 3a-5, `session::world_job`).
                    let job_result = world_job::on_world(world, |job_world| {
                        let w = &mut *job_world;
                        {
                            w.maps
                                .get(&player.map)
                                .and_then(|map| map.find_npc(&target_entity_id))
                                .map(|npc| (npc.x, npc.y, 1))
                                .unwrap_or((player.x, player.y, 0))
                        }
                    })
                    .await;
                    job_result
                };
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::UseSkill {
                        skill_id,
                        skill_name: String::new(),
                        target_type,
                        target_id: target_entity_id,
                        target_x,
                        target_y,
                        client_action_id: action_id,
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                let accepted = assistant_action_was_accepted(&response, action_id);
                crate::session::outgoing::push_batch(writer, &mut response);
                let completed = accepted && player.pending_skill_cast.is_none();
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    {
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            runtime.action_resolved(action_id, accepted, completed, now_ms);
                        }
                    }
                })
                .await;
                job_result
            }
            crate::assistant::Intent::ResourceAction {
                action_id,
                activity,
                target_entity_id,
                ..
            } => {
                let interaction = match activity {
                    crate::assistant::ActivityKind::Gather => Some(EntityInteraction::Gather),
                    crate::assistant::ActivityKind::Mine => Some(EntityInteraction::Dig),
                    crate::assistant::ActivityKind::Skin
                    | crate::assistant::ActivityKind::OpenTreasure => Some(EntityInteraction::Item),
                    crate::assistant::ActivityKind::Pickup
                    | crate::assistant::ActivityKind::Combat => None,
                };
                let accepted = if let Some(interaction) = interaction {
                    // Source AutoGet/AutoDig/AutoPeel all call GetDownMount
                    // before dispatching the ordinary resource command. Reuse
                    // the same authoritative Stand + SetMount preparation as
                    // assistant skill casting so roaming cannot leave the
                    // assistant in an endless mounted invalid-state loop.
                    let (ready, mut preparation_response) = {
                        let mut port = assistant_cast::SessionPort {
                            account,
                            revision,
                            player,
                            world,
                            storage_url,
                            map_rx,
                            visibility,
                            response: Out::new(),
                        };
                        let ready = assistant_cast::prepare(&mut port).await?;
                        (ready, port.response)
                    };
                    crate::session::outgoing::push_batch(writer, &mut preparation_response);
                    if !ready {
                        let mut w = world.lease().await;
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            runtime.action_resolved(action_id, false, false, now_ms);
                        }
                        continue;
                    }
                    let mut response = handle_assistant_command(
                        xlqy3_shared::models::C2sMsg::ResourceAction {
                            npc_id: target_entity_id,
                            interaction,
                        },
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                    )
                    .await?;
                    let accepted = assistant_action_was_accepted(&response, action_id);
                    crate::session::outgoing::push_batch(writer, &mut response);
                    accepted
                } else {
                    false
                };
                let completed = accepted && player.pending_resource_action.is_none();
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    {
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            runtime.action_resolved(action_id, accepted, completed, now_ms);
                        }
                    }
                })
                .await;
                job_result
            }
            crate::assistant::Intent::PickupItem {
                action_id, drop_id, ..
            } => {
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Pickup { drop_id },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                let accepted = assistant_action_was_accepted(&response, action_id);
                crate::session::outgoing::push_batch(writer, &mut response);
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    {
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            runtime.action_resolved(action_id, accepted, accepted, now_ms);
                        }
                    }
                })
                .await;
                job_result
            }
        }
    }

    let (receipts, snapshot) = if let Some(snapshot) = idle_tail_snapshot {
        (
            assistant_statistics::ReceiptDrain::default(),
            Some(snapshot),
        )
    } else {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let w = &mut *job_world;
                let receipts = assistant_statistics::drain_receipts(player, &mut *w);
                if receipts.statistics_changed {
                    w.snapshot_player_nonblocking(account, revision, player);
                }
                let snapshot = w
                    .assistant_runtimes
                    .get(&player.name)
                    .map(|runtime| crate::assistant::snapshot(runtime, &player.assistant_profile));
                (receipts, snapshot)
            })
        })
        .await
    };
    receipts.deliver(writer).await?;
    if let Some(snapshot) = snapshot {
        send!(writer, snapshot);
    }
    Ok(())
}

