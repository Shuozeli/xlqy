use super::{chase, source_run::allowed};
use crate::effects::{TIMER_FAINT, TIMER_FIXUP};
use crate::{
    assistant::{ActivityConfig, ActivityKind, Config, Intent, Phase, Runtime, TargetLease},
    session::assistant_cast::SessionPort,
    world::{SessionVisibility, World},
};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use xlqy3_shared::models::*;

#[test]
fn source_run_rejects_root_faint_jump_and_death_but_not_attack_or_gather_pose() {
    for (state, effect, dead, expected) in [
        (EntityState::Stand, Some(TIMER_FIXUP), false, false),
        (EntityState::Stand, Some(TIMER_FAINT), false, false),
        (EntityState::Jump, None, false, false),
        (EntityState::Dead, None, false, false),
        (EntityState::Stand, None, true, false),
        (EntityState::Attack, None, false, true),
        (EntityState::Gather, None, false, true),
        (EntityState::Dig, None, false, true),
    ] {
        // Arrange
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                entity_state: state,
                dead: dead,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(index) = effect {
            player.effects.timers[index] = 1;
        }
        let now = Instant::now();
        // Act
        let actual = allowed(&player, now);
        // Assert
        assert_eq!(actual, expected, "{state:?} {effect:?}");
    }
}

#[test]
fn charging_can_be_cancelled_but_release_animation_cannot_be_moved() {
    // Arrange
    let now = Instant::now();
    let mut player = PlayerState {
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Magic,
            ..Default::default()
        },
        ..Default::default()
    };
    player.cast.pending_skill_cast = Some(PendingSkillCast {
        skill_id: "技能".into(),
        client_action_id: 1,
        learned_level: 1,
        target_type: 0,
        target_id: String::new(),
        target_x: 0,
        target_y: 0,
        map_id: String::new(),
        actor_x: 0,
        actor_y: 0,
        direction: 0,
        geometry_seed: 0,
        ready_at: now + Duration::from_secs(1),
    });
    // Act
    let charging = allowed(&player, now);
    let releasing = allowed(&player, now + Duration::from_secs(1));
    player.cast.pending_skill_cast = None;
    let no_charge_timer = allowed(&player, now);
    // Assert
    assert!(charging);
    assert!(!releasing && !no_charge_timer);
}

#[tokio::test]
async fn repeated_dorun_while_running_defers_destination_without_restarting_the_route() {
    // Arrange: a real assistant chase owns one live route and the enemy moves
    // before the next admitted source MainLoop callback.
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("map", 32, 16, vec![0; 512]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        NpcTemplate {
            name: "enemy".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("map", &[("enemy".into(), 1, 480, 80)]);
    let target_id = world.maps["map"].npcs[0].id.clone();
    let mut player = PlayerState {
        name: "DoRunParity".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "map".into(),
            x: 96,
            y: 80,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 2,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start(
            7,
            0,
            Config {
                activities: vec![ActivityConfig {
                    kind: ActivityKind::Combat,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
        )
        .unwrap();
    runtime.phase = Phase::Pursuing;
    runtime.pending_navigation_id = Some(1);
    runtime.target = Some(TargetLease {
        entity_id: target_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let intent = Intent::NavigateToEntity {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id: 1,
        activity: ActivityKind::Combat,
        target_entity_id: target_id,
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    };
    world.online.insert(player.name.clone(), player.clone());
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let world = crate::world::share(world);
    let mut revision = 0;
    let mut map_rx = None;
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    let mut port = SessionPort {
        account: "dorun-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    chase(&mut port, &intent, 1_000).await.unwrap();
    assert!(!port.response.is_empty());
    let (movement_id, waypoints, run_start) = {
        let world = world.lease().await;
        let route = &world.assistant_navigations[&port.player.name];
        (
            route.movement_id,
            route.waypoints.clone(),
            (
                port.player.motion.move_run_start_x,
                port.player.motion.move_run_start_y,
            ),
        )
    };
    world.lease().await.maps.get_mut("map").unwrap().npcs[0].x = 672;
    let mut map_events = world.lease().await.maps["map"].observe();
    port.player.location.x = 128;
    world
        .lease()
        .await
        .online
        .get_mut(&port.player.name)
        .unwrap()
        .location
        .x = 128;
    port.response.clear();

    // Act: the same navigation identity receives the new live target point.
    chase(&mut port, &intent, 2_000).await.unwrap();

    // Assert: KmNpc::DoRun while NPC_RUN does not call FindPath or ChangeState.
    // Its accepted RecvSpcRun still refreshes the rollback origin from the
    // last accepted Pos, not this unreported client frame, and rebroadcasts
    // the raw destination to peers on every callback.
    assert!(port.response.is_empty());
    assert_eq!(run_start, (96, 80));
    assert_eq!(
        (
            port.player.motion.move_run_start_x,
            port.player.motion.move_run_start_y
        ),
        (96, 80)
    );
    let event = map_events.try_recv().expect("reaffirm map packet");
    assert!(matches!(event, S2cMsg::ActorRunReaffirmed { reaffirmed }
        if reaffirmed.movement_id == movement_id
            && reaffirmed.reaffirm_seq == 1
            && (reaffirmed.position.x, reaffirmed.position.y) == (128, 80)
            && (reaffirmed.destination.x, reaffirmed.destination.y) == (672, 80)));
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(route.movement_id, movement_id);
    assert_eq!(route.waypoints, waypoints);
    assert_eq!(route.pending_destination, Some((672, 80)));
}

#[tokio::test]
async fn first_entity_chase_relays_its_plan_to_distant_same_map_teammates_only() {
    // Arrange: combat DoRun uses the same source Run relay as random roaming.
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("map", 32, 16, vec![0; 32 * 16]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        NpcTemplate {
            name: "enemy".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("map", &[("enemy".into(), 1, 480, 80)]);
    let mut player = PlayerState {
        name: "追击者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "map".into(),
            x: 96,
            y: 80,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 2,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start(
            7,
            0,
            Config {
                activities: vec![ActivityConfig {
                    kind: ActivityKind::Combat,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
        )
        .unwrap();
    runtime.phase = Phase::Pursuing;
    runtime.pending_navigation_id = Some(1);
    let intent = Intent::NavigateToEntity {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id: 1,
        activity: ActivityKind::Combat,
        target_entity_id: world.maps["map"].npcs[0].id.clone(),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    };
    world.online.insert(player.name.clone(), player.clone());
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world.parties.create(&player).expect("source party");
    let mut receivers = Vec::new();
    for (name, map, teammate) in [
        ("远队友", "map", true),
        ("异图队友", "别图", true),
        ("远非队友", "map", false),
    ] {
        let peer = PlayerState {
            name: name.into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map.into(),
                x: 5_000,
                y: 80,
                ..Default::default()
            },
            ..Default::default()
        };
        if teammate {
            world
                .parties
                .accept_invite(&player.name, &peer)
                .expect("existing teammate");
        }
        world.online.insert(name.into(), peer);
        let (sender, receiver) = mpsc::unbounded_channel();
        world.mailboxes.messages.attach(name.into(), sender);
        receivers.push(receiver);
    }
    let (mut same_map, mut other_map, mut nonteam) = (
        receivers.remove(0),
        receivers.remove(0),
        receivers.remove(0),
    );
    let world = crate::world::share(world);
    let mut revision = 0;
    let mut map_rx = None;
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    let mut port = SessionPort {
        account: "first-entity-chase-team-relay",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    chase(&mut port, &intent, 1_000).await.unwrap();

    // Assert
    let movement_id = world.lease().await.assistant_navigations[&port.player.name].movement_id;
    assert!(!port.response.is_empty());
    assert!(
        matches!(same_map.try_recv(), Ok(S2cMsg::ActorMotionPlan { plan })
        if plan.movement_id == movement_id && plan.actor_id == "entity/player/追击者")
    );
    assert!(same_map.try_recv().is_err());
    assert!(other_map.try_recv().is_err());
    assert!(nonteam.try_recv().is_err());
}
