use super::fixture::Fixture;
use crate::assistant::{NavigationExecution, Phase, StopReason};
use xlqy3_shared::models::*;

async fn equip_mount(f: &mut Fixture, mounted: bool) {
    let w = f.world.lease().await;
    f.player.inventory.equip[8] = Some(w.data.items.new_slot("浮云", 1).unwrap());
    f.player.mount_active = mounted;
    w.data.mounts.synchronize_player(&mut f.player);
    assert_eq!(f.player.is_mounted(), mounted);
}

async fn add_danger(f: &mut Fixture, chasing: bool) {
    let mut w = f.world.lease().await;
    w.data_mut().npc_templates.insert(
        "危险怪".into(),
        NpcTemplate {
            name: "危险怪".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    w.spawn_map(&f.player.location.map, &[("危险怪".into(), 1, 800, 100)]);
    let npc = &mut w.maps.get_mut(&f.player.location.map).unwrap().npcs[0];
    if chasing {
        npc.target_kind = NpcTargetKind::Player;
        npc.target_player = f.player.name.clone();
    }
    let view = crate::world::npc_view(npc);
    drop(w);
    f.introduce_npc(view);
}

#[tokio::test]
async fn real_nearby_gold_npc_escapes_before_low_life_sit_and_issues_a_real_motion_plan() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.escape.enabled = true;
    f.player.assistant_profile.config.escape.green = true;
    add_danger(&mut f, false).await; // No pursuit required by GetBossNpc.
    f.step(0).await;
    let entry = f.step(1000).await;
    assert!(entry.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Escaping,
            ..
        }
    )));
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    let before = (f.player.location.x, f.player.location.y);
    // Act
    let moved = f.step(1000).await;
    let after_command = (f.player.location.x, f.player.location.y);
    f.step(100).await;
    // Assert
    assert_eq!(
        after_command, before,
        "Run does not teleport to its endpoint"
    );
    assert!(moved
        .iter()
        .any(|m| matches!(m, S2cMsg::ActorMotionPlan { .. })));
    assert_ne!((f.player.location.x, f.player.location.y), before);
    assert_eq!(f.player.actor.entity_state, EntityState::Run);
}

#[tokio::test]
async fn fresh_random_move_automounts_via_normal_handler_and_publishes_actual_mount_state() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.meditation.enabled = false;
    f.player.assistant_profile.config.auto_mount = true;
    equip_mount(&mut f, false).await;
    f.step(0).await;
    // Act
    let messages = f.step(1000).await;
    // Assert
    assert!(f.player.is_mounted());
    assert!(f.player.conn.last_mount_toggle.is_some());
    assert!(f.world.lease().await.online[&f.player.name].mount_active);
    assert!(messages
        .iter()
        .any(|m| matches!(m, S2cMsg::ActorMotionPlan { plan } if plan.mounted)));
}

#[tokio::test]
async fn refused_automount_keeps_real_on_foot_movement_and_reports_normal_cooldown() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.meditation.enabled = false;
    f.player.assistant_profile.config.auto_mount = true;
    equip_mount(&mut f, false).await;
    f.step(0).await;
    let now = f.world.lease().await.simulation_clock.now();
    f.player.conn.last_mount_toggle = Some(now + std::time::Duration::from_millis(500));
    // Act
    let messages = f.step(1000).await;
    // Assert
    assert!(!f.player.is_mounted());
    assert!(messages
        .iter()
        .any(|m| matches!(m, S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁")));
    assert!(messages
        .iter()
        .any(|m| matches!(m, S2cMsg::ActorMotionPlan { plan } if !plan.mounted)));
}

#[tokio::test]
async fn sitting_dismount_fallback_does_not_immediately_remount_or_sit_in_same_callback() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.auto_mount = true;
    equip_mount(&mut f, true).await;
    f.step(0).await;
    f.step(1000).await;
    // Act
    let messages = f.step(1000).await;
    let fallback_pose = f.player.actor.entity_state;
    let was_mounted = f.player.is_mounted();
    f.step(1000).await;
    // Assert
    assert!(!was_mounted);
    assert_eq!(fallback_pose, EntityState::Run);
    assert!(!messages
        .iter()
        .any(|m| matches!(m, S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁")));
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
    assert!(!f.player.is_mounted());
}

#[tokio::test]
async fn faint_blocks_escape_movement_in_the_real_session_without_fabricating_a_plan() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.escape.enabled = true;
    f.player.assistant_profile.config.escape.gold = true;
    f.player.effects.timers[crate::effects::TIMER_FAINT] = 2;
    add_danger(&mut f, false).await;
    f.step(0).await;
    f.step(1000).await;
    // Act
    let messages = f.step(1000).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert!(!f.player.motion.move_running);
    assert!(!messages
        .iter()
        .any(|m| matches!(m, S2cMsg::ActorMotionPlan { .. })));
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Escaping,
            ..
        }
    )));
}

#[tokio::test]
async fn root_or_death_during_an_existing_run_retires_motion_before_any_further_step() {
    for dead in [false, true] {
        // Arrange
        let mut f = Fixture::new().await;
        f.player.assistant_profile.config.meditation.enabled = false;
        f.step(0).await;
        let started = f.step(1000).await;
        assert!(started
            .iter()
            .any(|m| matches!(m, S2cMsg::ActorMotionPlan { .. })));
        let position = (f.player.location.x, f.player.location.y);
        if dead {
            f.player.actor.dead = true;
            f.player.actor.entity_state = EntityState::Dead;
        } else {
            f.player.effects.timers[crate::effects::TIMER_FIXUP] = 3;
        }
        // Act
        let stopped = f.step(100).await;
        // Assert
        assert_eq!((f.player.location.x, f.player.location.y), position);
        assert_eq!(
            f.player.actor.entity_state,
            if dead {
                EntityState::Dead
            } else {
                EntityState::Stand
            }
        );
        assert!(!f
            .world
            .lease()
            .await
            .assistant_navigations
            .contains_key(&f.player.name));
        assert!(stopped
            .iter()
            .any(|m| matches!(m, S2cMsg::ActorMotionStopped { .. })));
        assert!(!stopped
            .iter()
            .any(|m| matches!(m, S2cMsg::ActorMotionPlan { .. })));
    }
}

#[tokio::test]
async fn ordinary_run_cancels_old_attack_without_a_second_legacy_teleport_presentation() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.assistant_profile.config.meditation.enabled = false;
    f.player.attack.basic_attack_phase = 1;
    f.player.actor.entity_state = EntityState::Attack;
    let mut receiver = f.world.lease().await.maps[&f.player.location.map].observe();
    f.step(0).await;
    // Act
    let messages = f.step(1000).await;
    let mut broadcast = vec![];
    while let Ok(message) = receiver.try_recv() {
        broadcast.push(message);
    }
    // Assert
    assert_eq!(
        f.player.attack.basic_attack_phase,
        crate::session::BASIC_ATTACK_IDLE
    );
    assert_eq!(f.player.actor.entity_state, EntityState::Run);
    assert!(messages
        .iter()
        .any(|m| matches!(m, S2cMsg::ActorMotionPlan { .. })));
    assert!(!broadcast
        .iter()
        .any(|m| matches!(m, S2cMsg::PlayerRun { .. })));
}

#[tokio::test]
async fn main_loop_entry_and_real_sit_are_separate_callbacks_with_no_instant_heal() {
    // Arrange
    let mut f = Fixture::new().await;
    f.step(0).await;
    let entry = f.step(1000).await;
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert!(entry.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Meditating,
            ..
        }
    )));
    f.step(100).await;
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    // Act
    let messages = f.step(900).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
    assert_eq!(f.player.pools.life, 10);
    assert!(!f.player.motion.move_running);
    assert_eq!(
        f.world.lease().await.online[&f.player.name]
            .actor
            .entity_state,
        EntityState::Sit
    );
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Meditating,
            ..
        }
    )));
}

#[tokio::test]
async fn confirmed_stand_and_sit_retire_old_navigation_before_later_movement_ticks() {
    // Arrange: a real path is in progress when low life requests meditation.
    let mut f = Fixture::new().await;
    f.step(0).await;
    {
        let mut w = f.world.lease().await;
        let path = w
            .data
            .passability
            .find_source_path(&f.player.location.map, 100, 100, 1800, 1000, false)
            .unwrap();
        w.assistant_navigations.insert(
            f.player.name.clone(),
            NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id: 7,
                runtime_revision: 1,
                map_id: f.player.location.map.clone(),
                target_entity_id: String::new(),
                route_destination: (1_800, 1_000),
                pending_destination: None,
                fixed_destination: Some(path.effective_end),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: path.waypoints,
                waypoint_index: 0,
                last_accepted_checkpoint: (f.player.location.x, f.player.location.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
            },
        );
        w.assistant_runtimes
            .get_mut(&f.player.name)
            .unwrap()
            .pending_navigation_id = Some(33);
    }
    f.player.motion.move_running = true;
    f.player.actor.entity_state = EntityState::Run;
    f.step(1000).await; // AutoSit entry leaves old motion alone until OnSiting.
    assert!(f
        .world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&f.player.name));
    // Act
    let stopped = f.step(1000).await;
    let seated_position = (f.player.location.x, f.player.location.y);
    f.step(1000).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
    assert_eq!((f.player.location.x, f.player.location.y), seated_position);
    assert!(!f
        .world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&f.player.name));
    assert_eq!(
        f.world.lease().await.assistant_runtimes[&f.player.name].pending_navigation_id,
        None
    );
    assert!(stopped.iter().any(|m| matches!(
        m,
        S2cMsg::ActorMotionStopped {
            movement_id: 55,
            ..
        }
    )));
}

#[tokio::test]
async fn normal_effect_ticks_restore_life_and_main_loop_returns_to_normal_without_forced_stand() {
    // Arrange
    let mut f = Fixture::new().await;
    f.step(0).await;
    f.step(1000).await;
    f.step(1000).await;
    // Act: normal healing engine and real MainLoop, no direct health assignment.
    let mut messages = vec![];
    // 2% of the 100 maximum per second: 45 ticks from 10 to full.
    for _ in 0..45 {
        crate::effects::tick_player_effects(
            &mut f.player,
            &crate::skills::SkillCatalogue::default(),
            1,
        );
        messages = f.step(1000).await;
    }
    // Assert
    assert_eq!(f.player.pools.life, 100);
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Searching,
            ..
        }
    )));
}

#[tokio::test]
async fn rejected_sit_cannot_fake_pose_and_clearing_faint_allows_later_retry() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.effects.timers[crate::effects::TIMER_FAINT] = 3;
    f.step(0).await;
    f.step(1000).await;
    f.step(1000).await;
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert_eq!(f.player.pools.life, 10);
    f.player.effects.timers[crate::effects::TIMER_FAINT] = 0;
    // Act
    f.step(1000).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
}

#[tokio::test]
async fn death_does_not_sit_and_stop_does_not_reactivate_protection() {
    // Arrange
    let mut f = Fixture::new().await;
    f.step(0).await;
    f.step(1000).await;
    f.player.actor.dead = true;
    f.player.actor.entity_state = EntityState::Dead;
    f.step(1000).await;
    assert_eq!(f.player.actor.entity_state, EntityState::Dead);
    f.world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&f.player.name)
        .unwrap()
        .stop(StopReason::UserRequested);
    f.player.actor.dead = false;
    f.player.actor.entity_state = EntityState::Stand;
    // Act
    f.step(1000).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert_eq!(
        f.world.lease().await.assistant_runtimes[&f.player.name].phase,
        Phase::Idle
    );
}
