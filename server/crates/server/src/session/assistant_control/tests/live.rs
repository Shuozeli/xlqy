use super::fixture::Fixture;
use crate::assistant::Phase;
use xlqy3_shared::models::*;

fn accepted(messages: &[S2cMsg]) {
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantControlResult {
            client_request_id: 42,
            kind: AssistantControlResultKind::Accepted,
            ..
        }
    )));
}

#[tokio::test]
async fn accepted_start_and_stop_stand_then_dismount_without_automounting_again() {
    for running in [false, true] {
        // Arrange
        let mut f = Fixture::new(running).await;
        f.mounted().await;
        f.player.entity_state = EntityState::Run;
        f.player.move_running = true;
        f.player.basic_attack_phase = 1;
        f.player.assistant_profile.config.auto_mount = true;
        let msg = f.toggle(running).await;
        let mut map_rx = f.world.lease().await.maps[&f.player.map].observe();
        // Act
        let messages = f.send(msg).await;
        // Assert: dismount would fail if ordinary Stand had not cancelled Run/attack first.
        accepted(&messages);
        assert_eq!(f.player.entity_state, EntityState::Stand);
        assert!(!f.player.move_running);
        assert_eq!(f.player.basic_attack_phase, 0);
        assert!(!f.player.is_mounted());
        assert!(f.player.last_mount_toggle.is_some());
        let w = f.world.lease().await;
        assert_eq!(
            w.assistant_runtimes[&f.player.name].phase == Phase::Idle,
            running
        );
        assert!(!w.online[&f.player.name].is_mounted());
        assert_eq!(w.online[&f.player.name].entity_state, EntityState::Stand);
        let mut broadcasts = Vec::new();
        while let Ok(m) = map_rx.try_recv() {
            broadcasts.push(m);
        }
        let stand = broadcasts
            .iter()
            .position(|m| matches!(m, S2cMsg::PlayerStand { .. }))
            .unwrap();
        let mount = broadcasts
            .iter()
            .position(|m| matches!(m, S2cMsg::NpcChanged { .. }))
            .unwrap();
        assert!(stand < mount);
        assert!(!messages
            .iter()
            .any(|m| matches!(m,S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text=="只能在站立状态上下坐骑")));
    }
}

#[tokio::test]
async fn idle_origin_exchange_run_check_switches_mode_with_same_run_and_pose_chain() {
    // Arrange: Button5Click starts an exchange with RunCheck still unchecked.
    let mut f = Fixture::new(false).await;
    let exchange = f
        .send(C2sMsg::AssistantExchange {
            kind: AssistantExchangeKind::DemonSoul,
            running: true,
        })
        .await;
    assert!(exchange.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            phase: AssistantRuntimePhase::Exchanging,
            ..
        }
    )));
    let (run_id, revision, started_at, next_run_id) = {
        let w = f.world.lease().await;
        let runtime = &w.assistant_runtimes[&f.player.name];
        (
            runtime.run_id,
            runtime.revision,
            runtime.started_at_server_ms,
            w.next_assistant_run_id,
        )
    };
    f.player.exp = 1_234;
    f.player.numen = 55;
    f.world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&f.player.name)
        .unwrap()
        .reset_statistics_baseline(100, 10);
    f.mounted().await;
    f.player.entity_state = EntityState::Run;
    f.player.move_running = true;

    // Act: the source RunCheck click must not stop and restart this run.
    let messages = f
        .send(C2sMsg::AssistantStart {
            client_request_id: 42,
            expected_runtime_revision: revision,
            expected_config_revision: f.player.assistant_profile.config_revision,
        })
        .await;

    // Assert: CAS acceptance, normal mode and GetDownMount's pose chain.
    accepted(&messages);
    assert_eq!(f.player.entity_state, EntityState::Stand);
    assert!(!f.player.is_mounted());
    let w = f.world.lease().await;
    let runtime = &w.assistant_runtimes[&f.player.name];
    assert_eq!(runtime.phase, Phase::Searching);
    assert_eq!(runtime.run_id, run_id);
    assert_eq!(runtime.started_at_server_ms, started_at);
    assert_eq!(runtime.revision, revision + 1);
    assert_eq!(w.next_assistant_run_id, next_run_id);
    assert_eq!(runtime.statistics_baseline_for_test(), (1_234, 55));
    assert!(!w.assistant_exchanges.contains_key(&f.player.name));
}

#[tokio::test]
async fn cooldown_refusal_keeps_the_accepted_toggle_and_actual_mounted_state() {
    for running in [false, true] {
        // Arrange
        let mut f = Fixture::new(running).await;
        f.mounted().await;
        f.player.last_mount_toggle = Some(f.world.lease().await.simulation_clock.now());
        let msg = f.toggle(running).await;
        // Act
        let messages = f.send(msg).await;
        // Assert
        accepted(&messages);
        assert!(f.player.is_mounted());
        assert!(messages
            .iter()
            .any(|m| matches!(m,S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text=="上下坐骑过于频繁")));
        let w = f.world.lease().await;
        assert_eq!(
            w.assistant_runtimes[&f.player.name].phase == Phase::Idle,
            running
        );
        assert!(w.online[&f.player.name].is_mounted());
    }
}

#[tokio::test]
async fn unmounted_sitting_actor_stands_on_both_toggles_without_mount_commands() {
    for running in [false, true] {
        // Arrange
        let mut f = Fixture::new(running).await;
        f.player.entity_state = EntityState::Sit;
        let msg = f.toggle(running).await;
        // Act
        let messages = f.send(msg).await;
        // Assert
        accepted(&messages);
        assert_eq!(f.player.entity_state, EntityState::Stand);
        assert!(f.player.last_mount_toggle.is_none());
        assert!(!messages
            .iter()
            .any(|m| matches!(m, S2cMsg::MountAppearance { .. })));
    }
}

#[tokio::test]
async fn stale_requests_leave_running_pose_and_mount_unchanged() {
    for running in [false, true] {
        // Arrange
        let mut f = Fixture::new(running).await;
        f.mounted().await;
        f.player.entity_state = EntityState::Run;
        f.player.move_running = true;
        let mut msg = f.toggle(running).await;
        match &mut msg {
            C2sMsg::AssistantStart {
                expected_runtime_revision,
                ..
            }
            | C2sMsg::AssistantStop {
                expected_runtime_revision,
                ..
            } => *expected_runtime_revision += 99,
            _ => unreachable!(),
        }
        // Act
        let messages = f.send(msg).await;
        // Assert
        assert!(messages.iter().any(|m| matches!(
            m,
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            }
        )));
        assert_eq!(f.player.entity_state, EntityState::Run);
        assert!(f.player.move_running);
        assert!(f.player.is_mounted());
        assert!(f.player.last_mount_toggle.is_none());
        assert_eq!(
            f.world.lease().await.assistant_runtimes[&f.player.name].phase == Phase::Idle,
            !running
        );
    }
}

#[tokio::test]
async fn dead_actor_cannot_toggle_or_be_stood_up_even_if_one_death_projection_is_stale() {
    for running in [false, true] {
        for dead_flag in [false, true] {
            // Arrange
            let mut f = Fixture::new(running).await;
            f.player.dead = dead_flag;
            f.player.entity_state = if dead_flag {
                EntityState::Stand
            } else {
                EntityState::Dead
            };
            let pose = f.player.entity_state;
            let msg = f.toggle(running).await;
            // Act
            let messages = f.send(msg).await;
            // Assert
            assert!(
                matches!(messages.as_slice(),[S2cMsg::AssistantControlResult {kind:AssistantControlResultKind::CapabilityDenied,reason,..}] if reason=="actor-dead")
            );
            assert_eq!(f.player.entity_state, pose);
            assert_eq!(
                f.world.lease().await.assistant_runtimes[&f.player.name].phase == Phase::Idle,
                !running
            );
        }
    }
}

#[tokio::test]
async fn rejected_duplicate_or_stale_run_does_not_stand_or_dismount() {
    for case in 0..3 {
        // Arrange
        let running = case != 0;
        let mut f = Fixture::new(running).await;
        f.mounted().await;
        f.player.entity_state = EntityState::Run;
        f.player.move_running = true;
        let (msg, kind) = match case {
            0 => (f.toggle(true).await, AssistantControlResultKind::NotRunning),
            1 => (
                f.toggle(false).await,
                AssistantControlResultKind::AlreadyRunning,
            ),
            _ => {
                let mut msg = f.toggle(true).await;
                if let C2sMsg::AssistantStop { run_id, .. } = &mut msg {
                    *run_id += 10;
                }
                (msg, AssistantControlResultKind::StaleRun)
            }
        };
        // Act
        let messages = f.send(msg).await;
        // Assert
        assert!(messages
            .iter()
            .any(|m| matches!(m,S2cMsg::AssistantControlResult{kind:actual,..} if *actual==kind)));
        assert!(f.player.is_mounted());
        assert!(f.player.move_running);
        assert_eq!(f.player.entity_state, EntityState::Run);
        assert!(f.player.last_mount_toggle.is_none());
    }
}

#[tokio::test]
async fn ground_run_checkpoint_and_route_end_stand_preserve_the_assistant_run() {
    // Arrange: Assistant has already sampled a roaming destination and owns
    // a physical Run path. A later source ground click must not toggle it off.
    let mut f = Fixture::new(true).await;
    f.player.entity_state = EntityState::Run;
    f.player.move_running = true;
    let (run_id, revision, old_waypoints) = {
        let mut world = f.world.lease().await;
        let path = world
            .data
            .passability
            .find_source_path(&f.player.map, 100, 100, 1_800, 1_000, false)
            .unwrap();
        let runtime = world.assistant_runtimes.get_mut(&f.player.name).unwrap();
        runtime.pending_navigation_id = Some(33);
        runtime.remember_roam_destination_for_test((1_800, 1_000));
        let (run_id, revision) = (runtime.run_id, runtime.revision);
        let old_waypoints = path.waypoints.clone();
        world.assistant_navigations.insert(
            f.player.name.clone(),
            crate::assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id,
                runtime_revision: revision,
                map_id: f.player.map.clone(),
                target_entity_id: String::new(),
                route_destination: (1_800, 1_000),
                pending_destination: None,
                fixed_destination: Some(path.effective_end),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: path.waypoints,
                waypoint_index: 0,
                last_accepted_checkpoint: (f.player.x, f.player.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
        (run_id, revision, old_waypoints)
    };
    // The source client is between two Pos packets when it clicks again.
    f.player.x = 105;

    // Act: these are the source's DoRun, RecvSpcPos, and route-end DoStand.
    let speed = crate::movement::authoritative_speed(&f.player);
    let run = f
        .send(C2sMsg::Run {
            x: 100,
            y: 100,
            dest_x: 1_500,
            dest_y: 900,
            speed,
        })
        .await;

    // Assert: DoRun only defers a new destination, preserving the old route.
    assert_eq!(
        (f.player.move_run_start_x, f.player.move_run_start_y),
        (100, 100)
    );
    assert!(!run.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    )));
    {
        let world = f.world.lease().await;
        let runtime = &world.assistant_runtimes[&f.player.name];
        let route = &world.assistant_navigations[&f.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
        assert_ne!(runtime.phase, Phase::Idle);
        assert_eq!(route.movement_id, 55);
        assert_eq!(route.waypoints, old_waypoints);
        assert_eq!(route.pending_destination, Some((1_500, 900)));
        assert_eq!(route.last_accepted_checkpoint, (100, 100));
    }

    // Act / Assert: a position checkpoint is not a new user intent.
    let checkpoint = f
        .send(C2sMsg::Move {
            dest_x: 110,
            dest_y: 100,
        })
        .await;
    assert!(checkpoint
        .iter()
        .any(|message| matches!(message, S2cMsg::MoveResult { accepted: true, .. })));
    {
        let world = f.world.lease().await;
        assert_eq!(world.assistant_runtimes[&f.player.name].run_id, run_id);
        assert_eq!(world.assistant_runtimes[&f.player.name].revision, revision);
        assert_eq!(world.assistant_navigations[&f.player.name].movement_id, 55);
        assert_eq!(
            world.assistant_navigations[&f.player.name].last_accepted_checkpoint,
            (110, 100)
        );
    }

    // Act / Assert: source DoStand ends this route, not the Assistant.
    let stand = f
        .send(C2sMsg::Stand {
            x: 110,
            y: 100,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await;
    assert!(stand.iter().any(|message| matches!(
        message,
        S2cMsg::ActorMotionStopped {
            movement_id: 55,
            reason: MotionStopReason::ActorStateChanged,
            ..
        }
    )));
    {
        let world = f.world.lease().await;
        let runtime = &world.assistant_runtimes[&f.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
        assert_ne!(runtime.phase, Phase::Idle);
        assert!(!world.assistant_navigations.contains_key(&f.player.name));
    }

    // Act / Assert: only explicit AssistantStop revokes this run.
    let stop_command = f.toggle(true).await;
    let stopped = f.send(stop_command).await;
    assert!(stopped.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::UserRequested,
            ..
        }
    )));
    assert_eq!(
        f.world.lease().await.assistant_runtimes[&f.player.name].phase,
        Phase::Idle
    );
}

#[tokio::test]
async fn applying_chat_settings_keeps_live_combat_route_and_cached_target() {
    // Arrange: A is the source-cached combat target and owns the live route;
    // B has become nearer. Editing chat text cannot change either decision.
    let mut f = Fixture::new(true).await;
    f.player.entity_state = EntityState::Run;
    f.player.move_running = true;
    f.player.assistant_profile.config.activities = vec![StoredAssistantActivityConfig {
        kind: StoredAssistantActivityKind::Combat,
        enabled: true,
        filter: Default::default(),
    }];
    let (target_a, run_id, revision) = {
        let mut w = f.world.lease().await;
        for (id, name) in [("combat-a", "强盗"), ("combat-b", "山狼")] {
            w.data_mut().npc_templates.insert(
                id.into(),
                NpcTemplate {
                    name: name.into(),
                    entity_kind: EntityKind::Enemy,
                    interaction: EntityInteraction::PassiveAttack,
                    source_action: 1,
                    life_max: 100,
                    ..Default::default()
                }
                .into(),
            );
        }
        w.spawn_map(
            &f.player.map,
            &[
                ("combat-a".into(), 1, 1_500, 100),
                ("combat-b".into(), 1, 600, 100),
            ],
        );
        let target_a = w.maps[&f.player.map].npcs[0].id.clone();
        let path = w
            .data
            .passability
            .find_source_path(&f.player.map, 100, 100, 1_500, 100, false)
            .unwrap();
        let runtime = w.assistant_runtimes.get_mut(&f.player.name).unwrap();
        runtime.config =
            Some(crate::assistant::Config::try_from(&f.player.assistant_profile.config).unwrap());
        runtime.phase = Phase::Pursuing;
        runtime.target = Some(crate::assistant::TargetLease {
            entity_id: target_a.clone(),
            activity: crate::assistant::ActivityKind::Combat,
            acquired_at_ms: 1_000_000,
            last_observed_at_ms: 1_000_000,
        });
        runtime.pending_navigation_id = Some(33);
        let (run_id, revision) = (runtime.run_id, runtime.revision);
        w.assistant_navigations.insert(
            f.player.name.clone(),
            crate::assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id,
                runtime_revision: revision,
                map_id: f.player.map.clone(),
                target_entity_id: target_a.clone(),
                route_destination: (1_500, 100),
                pending_destination: None,
                fixed_destination: Some(path.effective_end),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: Some(400),
                waypoints: path.waypoints,
                waypoint_index: 0,
                last_accepted_checkpoint: (f.player.x, f.player.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
        (target_a, run_id, revision)
    };
    let mut edited = f.player.assistant_profile.config.clone();
    edited.chat.lines.push("你好".into());
    let config_revision = f.player.assistant_profile.config_revision;

    // Act: the ordinary Apply button sends this accepted config command while
    // the same Assistant run and source movement are still in progress.
    let messages = f
        .send(C2sMsg::AssistantUpdateConfig {
            client_request_id: 42,
            run_id,
            expected_runtime_revision: revision,
            expected_config_revision: config_revision,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: edited,
        })
        .await;

    // Assert: config CAS advances, while the source target and route do not.
    accepted(&messages);
    assert!(
        !messages.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                reason: MotionStopReason::Replanned,
                ..
            }
        )),
        "{messages:?}"
    );
    assert_eq!(
        f.player.assistant_profile.config_revision,
        config_revision + 1
    );
    let w = f.world.lease().await;
    let runtime = &w.assistant_runtimes[&f.player.name];
    assert_eq!(
        (runtime.run_id, runtime.revision, runtime.phase),
        (run_id, revision, Phase::Pursuing)
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, target_a);
    assert_eq!(runtime.pending_navigation_id, Some(33));
    assert_eq!(w.assistant_navigations[&f.player.name].movement_id, 55);
    assert!(f.player.move_running);
}

#[tokio::test]
async fn stop_cancels_the_real_navigation_and_later_ticks_cannot_keep_walking() {
    // Arrange
    let mut f = Fixture::new(true).await;
    f.player.entity_state = EntityState::Run;
    f.player.move_running = true;
    {
        let mut w = f.world.lease().await;
        let path = w
            .data
            .passability
            .find_source_path(&f.player.map, 100, 100, 1800, 1000, false)
            .unwrap();
        let r = w.assistant_runtimes.get_mut(&f.player.name).unwrap();
        r.pending_navigation_id = Some(33);
        let (run_id, runtime_revision) = (r.run_id, r.revision);
        w.assistant_navigations.insert(
            f.player.name.clone(),
            crate::assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id,
                runtime_revision,
                map_id: f.player.map.clone(),
                target_entity_id: String::new(),
                route_destination: (1_800, 1_000),
                pending_destination: None,
                fixed_destination: Some(path.effective_end),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: path.waypoints,
                waypoint_index: 0,
                last_accepted_checkpoint: (f.player.x, f.player.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
    }
    let msg = f.toggle(true).await;
    // Act
    let messages = f.send(msg).await;
    // Assert
    accepted(&messages);
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::ActorMotionStopped {
            movement_id: 55,
            ..
        }
    )));
    assert!(!f
        .world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&f.player.name));
    assert!(!f.player.move_running);
    assert_eq!(f.player.entity_state, EntityState::Stand);
    f.world
        .lease()
        .await
        .simulation_clock
        .advance(std::time::Duration::from_secs(1))
        .unwrap();
    let mut visibility = crate::world::SessionVisibility::new(
        &f.player.name,
        &f.player.map,
        f.player.x,
        f.player.y,
        &[],
    );
    crate::session::handle_assistant_tick(
        "control-test",
        &mut f.revision,
        &mut f.player,
        &f.world,
        "invalid://native-world-without-storage",
        &mut crate::session::Out::new(),
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    assert_eq!((f.player.x, f.player.y), (100, 100));
    assert_eq!(
        f.world.lease().await.assistant_runtimes[&f.player.name].phase,
        Phase::Idle
    );
}

async fn interpolated_assistant_route() -> Fixture {
    let mut f = Fixture::new(true).await;
    {
        let mut world = f.world.lease().await;
        let epoch = world.simulation_clock.now();
        world.movement_timer_epoch = epoch;
        crate::movement::reset_runtime(&mut f.player, epoch, epoch);
        assert_eq!(
            crate::movement::begin_run(&mut f.player, 5),
            crate::movement::RunStart::Started
        );
        f.player.entity_state = EntityState::Run;
        f.player.move_checkpoints = 5;
        world
            .assistant_runtimes
            .get_mut(&f.player.name)
            .unwrap()
            .pending_navigation_id = Some(33);
        let runtime = &world.assistant_runtimes[&f.player.name];
        let (run_id, runtime_revision) = (runtime.run_id, runtime.revision);
        world.assistant_navigations.insert(
            f.player.name.clone(),
            crate::assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id,
                runtime_revision,
                map_id: f.player.map.clone(),
                target_entity_id: String::new(),
                route_destination: (224, 112),
                pending_destination: None,
                fixed_destination: Some((224, 112)),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: vec![(160, 112), (224, 112)],
                waypoint_index: 0,
                last_accepted_checkpoint: (100, 100),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
    }
    // One source frame was rendered, but no NM_SPC_POS was sent yet.
    f.player.x = 110;
    f.player.y = 105;
    f
}

#[tokio::test]
async fn resource_counterattack_route_cancellation_carries_the_source_checkpoint() {
    // Arrange: AutoGet's CancelNavigation precedes DoStand and the fresh
    // AutoAttack DoRun. The rendered actor is between accepted Pos packets.
    let mut f = interpolated_assistant_route().await;
    let mut peer = f.world.lease().await.maps[&f.player.map].observe();

    // Act: execute the same correlated cancellation used by that intent.
    let stopped = {
        let mut world = f.world.lease().await;
        crate::session::assistant_motion::cancel_navigation(
            &mut f.player,
            &mut world,
            33,
            1_000_000,
        )
    };

    // Assert: the typed route closes for peers, while server movement authority
    // stays at the last accepted Pos even though raw Stand/Run report the frame.
    assert!(matches!(
        stopped,
        Some(S2cMsg::ActorMotionStopped {
            movement_id: 55,
            ..
        })
    ));
    assert_eq!(
        crate::movement::source_server_position(&f.player),
        (100, 100)
    );
    assert!(
        std::iter::from_fn(|| peer.try_recv().ok()).any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: 55,
                ..
            }
        ))
    );
    let _ = f
        .send(C2sMsg::Stand {
            x: 110,
            y: 105,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await;
    let _ = f
        .send(C2sMsg::Run {
            x: 110,
            y: 105,
            dest_x: 300,
            dest_y: 105,
            speed: 5,
        })
        .await;
    assert_eq!(
        (f.player.move_run_start_x, f.player.move_run_start_y),
        (100, 100)
    );
    assert!(std::iter::from_fn(|| peer.try_recv().ok())
        .any(|message| matches!(message, S2cMsg::PlayerRun { x: 110, y: 105, .. })));
}

#[tokio::test]
async fn protection_retire_carries_source_checkpoint_into_the_next_run() {
    // Arrange: protection's ordinary Stand has changed pose, but its route
    // owner still needs to retire the typed plan after that command returns.
    let mut f = interpolated_assistant_route().await;
    let mut peer = f.world.lease().await.maps[&f.player.map].observe();
    let (run_id, runtime_revision) = {
        let world = f.world.lease().await;
        let runtime = &world.assistant_runtimes[&f.player.name];
        (runtime.run_id, runtime.revision)
    };
    f.player.entity_state = EntityState::Stand;
    f.player.move_running = false;
    let mut map_rx = None;
    let mut visibility = crate::world::SessionVisibility::new(
        &f.player.name,
        &f.player.map,
        f.player.x,
        f.player.y,
        &[],
    );
    let mut port = crate::session::assistant_cast::SessionPort {
        account: "control-test",
        revision: &mut f.revision,
        player: &mut f.player,
        world: &f.world,
        storage_url: "invalid://native-world-without-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    crate::session::assistant_motion::retire(&mut port, run_id, runtime_revision, 1_000_000)
        .await
        .unwrap();

    // Assert
    assert_eq!(
        crate::movement::source_server_position(port.player),
        (100, 100)
    );
    assert!(
        std::iter::from_fn(|| peer.try_recv().ok()).any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: 55,
                ..
            }
        ))
    );
    drop(port);
    let _ = f
        .send(C2sMsg::Run {
            x: 110,
            y: 105,
            dest_x: 300,
            dest_y: 105,
            speed: 5,
        })
        .await;
    assert_eq!(
        (f.player.move_run_start_x, f.player.move_run_start_y),
        (100, 100)
    );
    assert!(std::iter::from_fn(|| peer.try_recv().ok())
        .any(|message| matches!(message, S2cMsg::PlayerRun { x: 110, y: 105, .. })));
}

#[tokio::test]
async fn rejected_client_checkpoint_retires_the_owned_route_at_the_rollback_origin() {
    // Arrange: an accepted waypoint moved source authority ahead of the old
    // Run start; a later invalid client Pos must roll back the original client.
    let mut f = interpolated_assistant_route().await;
    f.player.x = 170;
    f.player.y = 100;
    {
        let mut world = f.world.lease().await;
        world
            .assistant_navigations
            .get_mut(&f.player.name)
            .unwrap()
            .last_accepted_checkpoint = (160, 100);
    }
    let mut peer = f.world.lease().await.maps[&f.player.map].observe();

    // Act: an impassable checkpoint on an owned assistant route is rejected
    // and rolls back to the authoritative origin while retiring the route.
    let messages = f
        .send(C2sMsg::Move {
            dest_x: u16::MAX,
            dest_y: u16::MAX,
        })
        .await;

    // Assert: the correction ends the typed route just as source RecvSpcPos
    // triggers the original client's DoStand; the Assistant run remains live.
    assert!(matches!(
        messages.first(),
        Some(S2cMsg::MoveResult {
            x: 160,
            y: 100,
            accepted: false,
        })
    ));
    assert_eq!((f.player.x, f.player.y), (160, 100));
    assert_eq!(f.player.entity_state, EntityState::Stand);
    assert!(!f.player.move_running);
    {
        let world = f.world.lease().await;
        assert!(!world.assistant_navigations.contains_key(&f.player.name));
        assert_ne!(world.assistant_runtimes[&f.player.name].phase, Phase::Idle);
    }
    let peer_messages: Vec<_> = std::iter::from_fn(|| peer.try_recv().ok()).collect();
    assert!(peer_messages.iter().any(|message| matches!(
        message,
        S2cMsg::ActorMotionStopped {
            movement_id: 55,
            ..
        }
    )));
    assert!(peer_messages
        .iter()
        .any(|message| matches!(message, S2cMsg::PlayerStand { x: 160, y: 100, .. })));
}

#[tokio::test]
async fn manual_stand_between_waypoints_keeps_the_next_run_origin_authoritative() {
    // Arrange: RecvSpcStand ignores the reported frame coordinate; peers
    // receive that raw frame while the source server retains its last Pos.
    let mut f = interpolated_assistant_route().await;
    let mut peer = f.world.lease().await.maps[&f.player.map].observe();
    let stop = f
        .send(C2sMsg::Stand {
            x: 110,
            y: 105,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await;
    assert!(stop.iter().any(|message| matches!(
        message,
        S2cMsg::ActorMotionStopped {
            movement_id: 55,
            ..
        }
    )));
    assert!(!f
        .world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&f.player.name));
    let stand_events: Vec<_> = std::iter::from_fn(|| peer.try_recv().ok()).collect();
    assert!(stand_events
        .iter()
        .any(|event| matches!(event, S2cMsg::PlayerStand { x: 110, y: 105, .. })));

    // Act: a new source Run reports the same local frame to peers.
    let run = f
        .send(C2sMsg::Run {
            x: 110,
            y: 105,
            dest_x: 300,
            dest_y: 105,
            speed: 5,
        })
        .await;

    // Assert: only the source server's last accepted Pos becomes the new
    // rollback origin; DoRun neither resets this second's speed budget nor
    // rewrites the raw near-peer Run packet's x/y.
    assert!(!run.iter().any(|message| matches!(
        message,
        S2cMsg::MoveResult {
            accepted: false,
            ..
        }
    )));
    assert_eq!(
        (f.player.move_run_start_x, f.player.move_run_start_y),
        (100, 100)
    );
    assert_eq!(f.player.move_checkpoints, 5);
    let world = f.world.lease().await;
    assert_eq!(world.online[&f.player.name].move_run_start_x, 100);
    assert_eq!(world.online[&f.player.name].move_checkpoints, 5);
    drop(world);
    assert!(std::iter::from_fn(|| peer.try_recv().ok())
        .any(|event| matches!(event, S2cMsg::PlayerRun { x: 110, y: 105, .. })));
}

#[tokio::test]
async fn assistant_stop_between_waypoints_keeps_the_next_run_origin_authoritative() {
    // Arrange: accepted AssistantStop removes the physical route before its
    // ordinary synthetic DoStand, so the checkpoint must survive that removal.
    let mut f = interpolated_assistant_route().await;
    let mut peer = f.world.lease().await.maps[&f.player.map].observe();
    let stop_command = f.toggle(true).await;
    let stop = f.send(stop_command).await;
    accepted(&stop);
    assert!(!f
        .world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&f.player.name));
    let stand_events: Vec<_> = std::iter::from_fn(|| peer.try_recv().ok()).collect();
    assert!(stand_events
        .iter()
        .any(|event| matches!(event, S2cMsg::PlayerStand { x: 110, y: 105, .. })));

    // Act
    let run = f
        .send(C2sMsg::Run {
            x: 110,
            y: 105,
            dest_x: 300,
            dest_y: 105,
            speed: 5,
        })
        .await;

    // Assert: stopping Assistant does not promote a rendered partial frame
    // to server authority or grant a fresh same-second checkpoint budget.
    assert!(!run.iter().any(|message| matches!(
        message,
        S2cMsg::MoveResult {
            accepted: false,
            ..
        }
    )));
    assert_eq!(
        (f.player.move_run_start_x, f.player.move_run_start_y),
        (100, 100)
    );
    assert_eq!(f.player.move_checkpoints, 5);
    let world = f.world.lease().await;
    assert_eq!(world.online[&f.player.name].move_run_start_x, 100);
    assert_eq!(world.online[&f.player.name].move_checkpoints, 5);
    drop(world);
    assert!(std::iter::from_fn(|| peer.try_recv().ok())
        .any(|event| matches!(event, S2cMsg::PlayerRun { x: 110, y: 105, .. })));
}

#[tokio::test]
async fn snapshot_request_always_returns_latest_authoritative_config_and_runtime() {
    for running in [false, true] {
        // Arrange: server-side profile changes (e.g. another session or backend mutation).
        let mut f = Fixture::new(running).await;
        f.player.assistant_profile.config_revision = 9;
        f.player.assistant_profile.config.auto_team = true;
        f.player.assistant_profile.config.auto_capture = true;

        // Act: client opens the Assistant window and sends an unconditional pull.
        let messages = f
            .send(C2sMsg::AssistantSnapshotRequest {
                client_request_id: 77,
            })
            .await;

        // Assert: server always answers with an authoritative S2cAssistantSnapshot
        // carrying the latest config, runtime state, and refreshed statistics.
        assert!(messages.iter().any(|m| matches!(
            m,
            S2cMsg::AssistantSnapshot {
                config_revision: 9,
                validated_config,
                run_checkbox_checked,
                ..
            } if validated_config.auto_team
                && validated_config.auto_capture
                && *run_checkbox_checked == running
        )));
    }
}
