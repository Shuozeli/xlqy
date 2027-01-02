use super::*;

pub(crate) fn resolve_entity_navigation_target(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    intent: &Intent,
) -> Result<(u16, u16), &'static str> {
    let Intent::NavigateToEntity {
        target_entity_id, ..
    } = intent
    else {
        return Err("not-navigation-intent");
    };
    sight::where_is(world, player, target_entity_id).ok_or("target-lost")
}

pub(crate) fn build_entity_navigation(
    player: &xlqy3_shared::models::PlayerState,
    path: Option<crate::passability::SourcePath>,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    target_pos: (u16, u16),
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        target_entity_id,
        desired_range_x,
        desired_range_y,
        desired_distance,
        ..
    } = intent
    else {
        return Err("not-navigation-intent");
    };
    let (target_x, target_y) = target_pos;
    let path = path
        .filter(|path| !path.waypoints.is_empty())
        .ok_or("navigation-unreachable")?;
    let speed = u16::from(crate::movement::authoritative_speed(player));
    if speed == 0 {
        return Err("movement-disabled");
    }
    let direction = crate::movement::source_direction_from_vector(
        i32::from(path.waypoints[0].0) - i32::from(player.x),
        i32::from(path.waypoints[0].1) - i32::from(player.y),
    );
    let execution = NavigationExecution {
        movement_id,
        reaffirm_seq: 0,
        navigation_id: *navigation_id,
        run_id: *run_id,
        runtime_revision: *revision,
        map_id: player.map.clone(),
        target_entity_id: target_entity_id.clone(),
        route_destination: (target_x, target_y),
        pending_destination: None,
        fixed_destination: None,
        desired_range_x: *desired_range_x,
        desired_range_y: *desired_range_y,
        desired_distance: *desired_distance,
        waypoints: path.waypoints.clone(),
        waypoint_index: 0,
        last_accepted_checkpoint: crate::movement::source_server_position(player),
        last_advanced_at_ms: now_ms,
        speed,
        presentation_replan: None,
        next_route: None,
    };
    let plan = S2cMsg::ActorMotionPlan {
        plan: xlqy3_shared::models::ActorMotionPlan {
            movement_id,
            actor_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            server_started_at_ms: now_ms,
            from: xlqy3_shared::models::MovePoint {
                x: player.x,
                y: player.y,
            },
            waypoints: path
                .waypoints
                .into_iter()
                .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                .collect(),
            speed,
            direction,
            mounted: player.is_mounted(),
            source: xlqy3_shared::models::MotionPlanSource::Assistant,
            run_id: *run_id,
            assistant_runtime_revision: *revision,
            requested_destination: Some(xlqy3_shared::models::MovePoint {
                x: target_x,
                y: target_y,
            }),
        },
    };
    Ok((execution, plan))
}

/// Tests of the walk itself plan its route on the spot.
#[cfg(test)]
pub(super) fn route_now(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    to: (u16, u16),
) -> Option<crate::passability::SourcePath> {
    crate::world::route_planning::RouteQuestion {
        map: player.map.clone(),
        from: (player.x, player.y),
        to,
        over_low: player.is_mounted(),
    }
    .answer(&world.data.passability)
}

#[cfg(test)]
pub(crate) fn plan_navigation(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let target_pos = resolve_entity_navigation_target(player, world, intent)?;
    build_entity_navigation(
        player,
        route_now(player, world, target_pos),
        intent,
        movement_id,
        now_ms,
        target_pos,
    )
}

pub(crate) fn sample_roam_navigation_destination(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    intent: &Intent,
) -> Result<(u16, u16), &'static str> {
    let Intent::NavigateToRoam {
        run_id, revision, ..
    } = intent
    else {
        return Err("not-roam-intent");
    };
    use rand::SeedableRng;
    let runtime = world
        .assistant_runtimes
        .get(&player.name)
        .ok_or("assistant-runtime-missing")?;
    if runtime.phase == Phase::Idle || runtime.run_id != *run_id || runtime.revision != *revision {
        return Err("stale-assistant-roam");
    }
    let deterministic_seed = world.debug_random_seed.filter(|_| {
        !matches!(
            player.entity_state,
            xlqy3_shared::models::EntityState::Run | xlqy3_shared::models::EntityState::MountedRun
        )
    });
    let mut rng = if let Some(seed) = deterministic_seed {
        let counter = world.debug_random_counter;
        world.debug_random_counter = counter.wrapping_add(1);
        rand::rngs::SmallRng::seed_from_u64(seed.wrapping_add(counter))
    } else {
        rand::rngs::SmallRng::from_entropy()
    };
    roaming::destination(player, world, *run_id, *revision, &mut rng)
}

pub(crate) fn build_roam_navigation(
    player: &xlqy3_shared::models::PlayerState,
    path: Option<crate::passability::SourcePath>,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    destination: (u16, u16),
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let Intent::NavigateToRoam {
        run_id,
        revision,
        navigation_id,
        ..
    } = intent
    else {
        return Err("not-roam-intent");
    };
    let path = path
        .filter(|path| !path.waypoints.is_empty())
        .ok_or("navigation-unreachable")?;
    let speed = u16::from(crate::movement::authoritative_speed(player));
    if speed == 0 {
        return Err("movement-disabled");
    }
    let direction = crate::movement::source_direction_from_vector(
        i32::from(path.waypoints[0].0) - i32::from(player.x),
        i32::from(path.waypoints[0].1) - i32::from(player.y),
    );
    let execution = NavigationExecution {
        movement_id,
        reaffirm_seq: 0,
        navigation_id: *navigation_id,
        run_id: *run_id,
        runtime_revision: *revision,
        map_id: player.map.clone(),
        target_entity_id: String::new(),
        route_destination: destination,
        pending_destination: None,
        // RandomMove remembers the raw sampled point separately. DoRun follows
        // the source path's effective endpoint (a cell centre, possibly detoured
        // from a blocked destination), not the unattainable raw pixel point.
        fixed_destination: Some(path.effective_end),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
        waypoints: path.waypoints.clone(),
        waypoint_index: 0,
        last_accepted_checkpoint: crate::movement::source_server_position(player),
        last_advanced_at_ms: now_ms,
        speed,
        presentation_replan: None,
        next_route: None,
    };
    let plan = S2cMsg::ActorMotionPlan {
        plan: xlqy3_shared::models::ActorMotionPlan {
            movement_id,
            actor_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            server_started_at_ms: now_ms,
            from: xlqy3_shared::models::MovePoint {
                x: player.x,
                y: player.y,
            },
            waypoints: path
                .waypoints
                .into_iter()
                .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                .collect(),
            speed,
            direction,
            mounted: player.is_mounted(),
            source: xlqy3_shared::models::MotionPlanSource::Assistant,
            run_id: *run_id,
            assistant_runtime_revision: *revision,
            requested_destination: Some(xlqy3_shared::models::MovePoint {
                x: destination.0,
                y: destination.1,
            }),
        },
    };
    Ok((execution, plan))
}

#[cfg(test)]
pub(crate) fn plan_roam_navigation(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let destination = sample_roam_navigation_destination(player, world, intent)?;
    build_roam_navigation(
        player,
        route_now(player, world, destination),
        intent,
        movement_id,
        now_ms,
        destination,
    )
}

pub(super) fn accept_assistant_waypoint_checkpoint(
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    frame_ms: u64,
    last_accepted_checkpoint: (u16, u16),
) -> bool {
    // Production sessions initialize this window on connection. Direct
    // navigation tests without a session only exercise the path cursor.
    if player.move_window_started.is_none()
        || !player.move_running
        || !matches!(
            player.entity_state,
            xlqy3_shared::models::EntityState::Run | xlqy3_shared::models::EntityState::MountedRun
        )
    {
        return true;
    }
    // A delayed Assistant tick can simulate several 40 ms OnRun frames at
    // once. Check each reached waypoint in its own source timer interval,
    // rather than assigning every packet to the tick's final interval.
    let clock_now = world.simulation_clock.now();
    let clock_ms = world.simulation_clock.unix_time_ms();
    let frame_at = clock_now
        .checked_sub(Duration::from_millis(clock_ms.saturating_sub(frame_ms)))
        .unwrap_or(clock_now);
    crate::movement::refresh_checkpoint_window(player, frame_at);
    // Web actor coordinates track every rendered source frame. RecvSpcPos
    // compares the waypoint with the server's *last accepted* position, not
    // with the actor's already-rendered waypoint (which would give delta 0).
    match crate::movement::source_checkpoint_decision_from(
        player,
        last_accepted_checkpoint,
        player.x,
        player.y,
    ) {
        crate::movement::SourceCheckpointDecision::Accepted => {
            crate::movement::record_checkpoint(player);
            true
        }
        crate::movement::SourceCheckpointDecision::RollbackTooFar
        | crate::movement::SourceCheckpointDecision::RollbackTooFast => {
            crate::movement::rollback_to_run_start(player);
            false
        }
        crate::movement::SourceCheckpointDecision::Ignored => false,
    }
}

pub(crate) fn advance_navigation(
    execution: &mut NavigationExecution,
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    now_ms: u64,
) -> NavigationAdvance {
    if player.map != execution.map_id {
        return NavigationAdvance::MapChanged;
    }
    let (mut target_x, mut target_y) = if let Some(destination) = execution.fixed_destination {
        destination
    } else {
        let Some(position) = sight::where_is(world, player, &execution.target_entity_id) else {
            return NavigationAdvance::TargetLost;
        };
        position
    };
    // A DoRun received during NPC_RUN does not end the old route merely
    // because its previous endpoint is reached. OnRun first consumes the
    // deferred destination at the next non-terminal waypoint.
    let at_current_waypoint =
        execution.waypoints.get(execution.waypoint_index) == Some(&(player.x, player.y));
    if !at_current_waypoint
        && execution.pending_destination.is_none()
        && navigation_in_range(execution, player.x, player.y, target_x, target_y)
    {
        return NavigationAdvance::Reached;
    }

    // KmNpc::OnRun reads m_Speed on every source frame. A retained assistant
    // path may outlive a speed effect or equipment change, so its start speed
    // is not a movement authority after planning.
    execution.speed = u16::from(crate::movement::authoritative_speed(player));
    let elapsed_ms = now_ms.saturating_sub(execution.last_advanced_at_ms);
    let frames = (elapsed_ms / 40).min(25);
    if frames == 0 {
        return NavigationAdvance::Progress;
    }
    let batch_started_at_ms = execution.last_advanced_at_ms;
    execution.last_advanced_at_ms = execution
        .last_advanced_at_ms
        .saturating_add(frames.saturating_mul(40));
    let x_step = execution.speed.saturating_mul(2);
    let y_step = execution.speed;
    for frame in 0..frames {
        let mut consumed_nonterminal_node = false;
        let mut replanned_this_frame = false;
        let Some(&(mut waypoint_x, mut waypoint_y)) =
            execution.waypoints.get(execution.waypoint_index)
        else {
            // KmNpc::OnRun ends a completed path with DoStand. A moving target
            // or adjusted source endpoint is not evidence of an obstacle.
            return if execution.waypoints.last() == Some(&(player.x, player.y)) {
                NavigationAdvance::RouteFinished
            } else {
                NavigationAdvance::Blocked
            };
        };
        // KmNpc::OnRun checks the live destination cell before advancing a
        // frame. Only the map can block it; nobody occupies a cell.
        if !world.data.passability.is_passable(
            &player.map,
            waypoint_x,
            waypoint_y,
            player.is_mounted(),
        ) {
            return NavigationAdvance::Blocked;
        }
        if (player.x, player.y) == (waypoint_x, waypoint_y) {
            let frame_ms =
                batch_started_at_ms.saturating_add(frame.saturating_add(1).saturating_mul(40));
            if !accept_assistant_waypoint_checkpoint(
                player,
                world,
                frame_ms,
                execution.last_accepted_checkpoint,
            ) {
                return NavigationAdvance::CheckpointRejected;
            }
            execution.last_accepted_checkpoint = (player.x, player.y);
            if execution.pending_destination.is_none()
                && navigation_in_range(execution, player.x, player.y, target_x, target_y)
            {
                return NavigationAdvance::Reached;
            }
            execution.waypoint_index = execution.waypoint_index.saturating_add(1);
            if execution.waypoint_index == execution.waypoints.len() {
                return NavigationAdvance::RouteFinished;
            }
            // OnRun checks a newly selected terminal node before FindPath,
            // even for mounted actors. A nonterminal node is checked at the
            // beginning of the next source frame, not before this frame's step.
            if execution.waypoint_index + 1 == execution.waypoints.len() {
                let (terminal_x, terminal_y) = execution.waypoints[execution.waypoint_index];
                if !world
                    .data
                    .passability
                    .is_passable(&player.map, terminal_x, terminal_y, false)
                {
                    return NavigationAdvance::Blocked;
                }
            }
            if let Some(destination) = execution.pending_destination {
                let question = RouteQuestion {
                    map: player.map.clone(),
                    from: (player.x, player.y),
                    to: destination,
                    over_low: player.is_mounted(),
                };
                // Not ready yet: walk on along the old route, and ask again
                // from the waypoint after this one.
                if let Ok(path) = NextRoute::take(
                    &mut execution.next_route,
                    &question,
                    &world.data.passability,
                ) {
                    execution.pending_destination = None;
                    let Some(path) = path else {
                        return NavigationAdvance::Blocked;
                    };
                    execution.route_destination = destination;
                    if execution.fixed_destination.is_some() {
                        execution.fixed_destination = Some(path.effective_end);
                        (target_x, target_y) = path.effective_end;
                    }
                    execution.waypoints = path.waypoints;
                    execution.waypoint_index = 0;
                    let direction = crate::movement::source_direction_from_vector(
                        i32::from(execution.waypoints[0].0) - i32::from(player.x),
                        i32::from(execution.waypoints[0].1) - i32::from(player.y),
                    );
                    execution.presentation_replan = Some(NavigationReplan {
                        from: (player.x, player.y),
                        server_started_at_ms: batch_started_at_ms
                            .saturating_add(frame.saturating_mul(40)),
                        direction,
                        waypoints: execution.waypoints.clone(),
                    });
                    replanned_this_frame = true;
                }
            }
            // KmNpc::OnRun consumes the node (and any deferred FindPath),
            // then moves toward the new node in this same source frame.
            // Continuing the frame loop here adds an idle 40 ms per node.
            (waypoint_x, waypoint_y) = execution.waypoints[execution.waypoint_index];
            // A fresh FindPath already validated a route from this origin,
            // which may be off-centre. Only the retained old-path boundary
            // needs the delayed nonterminal obstacle check below.
            consumed_nonterminal_node =
                !replanned_this_frame && execution.waypoint_index + 1 < execution.waypoints.len();
        }
        player.move_direction = crate::movement::source_direction_from_vector(
            i32::from(waypoint_x) - i32::from(player.x),
            i32::from(waypoint_y) - i32::from(player.y),
        );
        let next_x = approach(player.x, waypoint_x, x_step);
        let next_y = approach(player.y, waypoint_y, y_step);
        // Like KmNpc::OnRun, this cursor is server-authored. Keep the next
        // waypoint in the collision check so a legal diagonal vertex or an
        // off-centre departure is not rejected as an unrelated wall crossing.
        let step_passable = if consumed_nonterminal_node {
            // Source checks the newly selected nonterminal waypoint on the
            // NEXT frame. This partial step must still follow a validated
            // adjacent source node and stay in passable actual cells.
            let (cell_w, cell_h) = (
                crate::passability::CELL_WIDTH,
                crate::passability::CELL_HEIGHT,
            );
            player.x % cell_w == cell_w / 2
                && player.y % cell_h == cell_h / 2
                && waypoint_x % cell_w == cell_w / 2
                && waypoint_y % cell_h == cell_h / 2
                && (player.x / cell_w).abs_diff(waypoint_x / cell_w) <= 1
                && (player.y / cell_h).abs_diff(waypoint_y / cell_h) <= 1
                && world.data.passability.is_segment_passable(
                    &player.map,
                    player.x,
                    player.y,
                    next_x,
                    next_y,
                    player.is_mounted(),
                )
        } else {
            world.data.passability.is_source_route_step_passable(
                &player.map,
                (player.x, player.y),
                (next_x, next_y),
                (waypoint_x, waypoint_y),
                player.is_mounted(),
            )
        };
        if !step_passable {
            return NavigationAdvance::Blocked;
        }
        player.x = next_x;
        player.y = next_y;
        player.move_running = true;
        player.move_run_dest = Some((waypoint_x, waypoint_y));
        player.entity_state = if player.is_mounted() {
            xlqy3_shared::models::EntityState::MountedRun
        } else {
            xlqy3_shared::models::EntityState::Run
        };
        if execution.pending_destination.is_none()
            && (player.x, player.y) != (waypoint_x, waypoint_y)
            && navigation_in_range(execution, player.x, player.y, target_x, target_y)
        {
            return NavigationAdvance::Reached;
        }
    }
    NavigationAdvance::Progress
}

pub(super) fn navigation_in_range(execution: &NavigationExecution, x: u16, y: u16, tx: u16, ty: u16) -> bool {
    if let Some(distance) = execution.desired_distance {
        source_distance_in_range(x, y, tx, ty, distance)
    } else {
        within_rect(
            x,
            y,
            tx,
            ty,
            execution.desired_range_x,
            execution.desired_range_y,
        )
    }
}

pub(super) fn approach(current: u16, target: u16, step: u16) -> u16 {
    if current < target {
        current.saturating_add(step).min(target)
    } else {
        current.saturating_sub(step).max(target)
    }
}

pub fn motion_stopped(
    execution: &NavigationExecution,
    player: &xlqy3_shared::models::PlayerState,
    now_ms: u64,
    reason: xlqy3_shared::models::MotionStopReason,
) -> S2cMsg {
    S2cMsg::ActorMotionStopped {
        movement_id: execution.movement_id,
        actor_id: crate::world::player_entity_id(&player.name),
        map_id: execution.map_id.clone(),
        server_time_ms: now_ms,
        position: xlqy3_shared::models::MovePoint {
            x: player.x,
            y: player.y,
        },
        direction: player.move_direction,
        reason,
    }
}

/// Replace the owner's immutable interpolation plan when source OnRun finally
/// consumes a destination deferred by DoRun. The authoritative route already
/// changed; this only projects that exact boundary to the browser.
pub fn motion_replanned(
    execution: &mut NavigationExecution,
    player: &xlqy3_shared::models::PlayerState,
    movement_id: u64,
) -> Option<[S2cMsg; 2]> {
    let replan = execution.presentation_replan.take()?;
    let old_movement_id = execution.movement_id;
    execution.movement_id = movement_id;
    execution.reaffirm_seq = 0;
    let actor_id = crate::world::player_entity_id(&player.name);
    let position = xlqy3_shared::models::MovePoint {
        x: replan.from.0,
        y: replan.from.1,
    };
    Some([
        S2cMsg::ActorMotionStopped {
            movement_id: old_movement_id,
            actor_id: actor_id.clone(),
            map_id: execution.map_id.clone(),
            server_time_ms: replan.server_started_at_ms,
            position: position.clone(),
            direction: replan.direction,
            reason: xlqy3_shared::models::MotionStopReason::Replanned,
        },
        S2cMsg::ActorMotionPlan {
            plan: xlqy3_shared::models::ActorMotionPlan {
                movement_id,
                actor_id,
                map_id: execution.map_id.clone(),
                server_started_at_ms: replan.server_started_at_ms,
                from: position,
                waypoints: replan
                    .waypoints
                    .into_iter()
                    .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                    .collect(),
                speed: execution.speed,
                direction: replan.direction,
                mounted: player.is_mounted(),
                source: xlqy3_shared::models::MotionPlanSource::Assistant,
                run_id: execution.run_id,
                assistant_runtime_revision: execution.runtime_revision,
                requested_destination: Some(xlqy3_shared::models::MovePoint {
                    x: execution.route_destination.0,
                    y: execution.route_destination.1,
                }),
            },
        },
    ])
}

