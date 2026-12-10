use super::chase;
use crate::{
    assistant::{ActivityConfig, ActivityKind, Config, Intent, Phase, Runtime, TargetLease},
    effects::{TIMER_FAINT, TIMER_FIXUP},
    session::assistant_cast::{CommandPort, SessionPort},
    world::{SessionVisibility, World},
};
use std::collections::HashMap;
use xlqy3_shared::models::{C2sMsg, EntityState, NpcTemplate, PendingResourceAction, PlayerState};

fn fixture() -> (crate::world::SharedWorld, PlayerState, String) {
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
    let player = PlayerState {
        name: "DoRunContinuation".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "map".into(),
            x: 96,
            y: 80,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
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
    world.online.insert(player.name.clone(), player.clone());
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    (crate::world::share(world), player, target_id)
}

fn chase_intent(runtime: &Runtime, navigation_id: u64, target_id: &str) -> Intent {
    Intent::NavigateToEntity {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id,
        activity: ActivityKind::Combat,
        target_entity_id: target_id.into(),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    }
}

async fn source_stand(port: &mut SessionPort<'_>) {
    let command = C2sMsg::Stand {
        x: port.player.location.x,
        y: port.player.location.y,
        direction: port.player.location.move_direction,
        appearance_action: 0,
        contact_name: String::new(),
    };
    CommandPort::execute(port, command).await.unwrap();
}

#[tokio::test]
async fn counterattack_stand_while_already_standing_still_clears_an_action() {
    // Arrange: source DoStand is unconditional. Standing is not an early
    // return: it also clears the current delay/progress state before Magic.
    let (world, mut player, _) = fixture();
    player.pending.pending_resource_action = Some(PendingResourceAction::default());
    player.attack.basic_attack_target = "enemy".into();
    player.attack.basic_attack_phase = 1;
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
        account: "dorun-continuation-standing",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    assert_eq!(port.player.actor.entity_state, EntityState::Stand);

    // Act
    source_stand(&mut port).await;

    // Assert: source Stand did work despite the unchanged locomotion state.
    assert_eq!(port.player.actor.entity_state, EntityState::Stand);
    assert!(port.player.pending.pending_resource_action.is_none());
    assert!(port.player.attack.basic_attack_target.is_empty());
    assert_eq!(port.player.attack.basic_attack_phase, 0);
    assert!(!port.response.is_empty());
}

#[tokio::test]
async fn counterattack_stand_forces_a_new_live_dorun_before_the_queued_skill() {
    // Arrange: the same enemy is already being chased. AutoGet's DoStand
    // ends that Run, so the next AutoAttack DoRun must replan from live state.
    let (world, mut player, target_id) = fixture();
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
        account: "dorun-continuation",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    let first = {
        let world = world.lease().await;
        chase_intent(&world.assistant_runtimes[&port.player.name], 1, &target_id)
    };
    chase(&mut port, &first, 1_000).await.unwrap();
    let old_movement_id = world.lease().await.assistant_navigations[&port.player.name].movement_id;
    assert_eq!(port.player.actor.entity_state, EntityState::Run);
    {
        let mut w = world.lease().await;
        w.assistant_navigations.remove(&port.player.name); // CancelNavigation
        let runtime = w.assistant_runtimes.get_mut(&port.player.name).unwrap();
        runtime.pending_navigation_id = Some(2);
        runtime.pending_action_id = Some(3); // Magic queued, not processed
        runtime.phase = Phase::AwaitingAction;
        w.maps.get_mut("map").unwrap().npcs[0].x = 672;
    }

    // Act: the session executes Stand, then a second DoRun against the now
    // moved target. Only afterwards may the queued UseSkill be processed.
    source_stand(&mut port).await;
    assert_eq!(port.player.actor.entity_state, EntityState::Stand);
    let retry = {
        let w = world.lease().await;
        chase_intent(&w.assistant_runtimes[&port.player.name], 2, &target_id)
    };
    chase(&mut port, &retry, 2_000).await.unwrap();

    // Assert: this is a new FindPath, not NPC_RUN's destination-only update;
    // the assistant's queued Magic has not yet mutated player cast state.
    let w = world.lease().await;
    let route = &w.assistant_navigations[&port.player.name];
    assert_eq!(route.navigation_id, 2);
    assert_ne!(route.movement_id, old_movement_id);
    assert_eq!(route.route_destination, (672, 80));
    assert!(route.pending_destination.is_none());
    assert_eq!(port.player.actor.entity_state, EntityState::Run);
    assert!(port.player.cast.pending_skill_cast.is_none());
    assert_eq!(
        w.assistant_runtimes[&port.player.name].pending_action_id,
        Some(3)
    );
}

#[tokio::test]
async fn counterattack_second_dorun_reads_new_root_or_faint_and_leaves_magic_queued() {
    for effect in [TIMER_FIXUP, TIMER_FAINT] {
        // Arrange: a retained combat target had a running route. Root/faint
        // arrives after AutoGet's DoStand but before its second live DoRun.
        let (world, mut player, target_id) = fixture();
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
            account: "dorun-continuation-effect",
            revision: &mut revision,
            player: &mut player,
            world: &world,
            storage_url: "invalid://no-storage",
            map_rx: &mut map_rx,
            visibility: &mut visibility,
            response: crate::session::Out::new(),
        };
        let first = {
            let w = world.lease().await;
            chase_intent(&w.assistant_runtimes[&port.player.name], 1, &target_id)
        };
        chase(&mut port, &first, 1_000).await.unwrap();
        {
            let mut w = world.lease().await;
            w.assistant_navigations.remove(&port.player.name); // CancelNavigation
            let runtime = w.assistant_runtimes.get_mut(&port.player.name).unwrap();
            runtime.pending_navigation_id = Some(2);
            runtime.pending_action_id = Some(3);
            runtime.phase = Phase::AwaitingAction;
        }
        source_stand(&mut port).await;
        port.player.effects.timers[effect] = 1;
        let retry = {
            let w = world.lease().await;
            chase_intent(&w.assistant_runtimes[&port.player.name], 2, &target_id)
        };

        // Act
        chase(&mut port, &retry, 2_000).await.unwrap();

        // Assert: the *new* DoRun rejects; no route is installed, and the
        // later queued Magic retains its own correlation for resolution.
        let w = world.lease().await;
        assert!(
            !w.assistant_navigations.contains_key(&port.player.name),
            "{effect}"
        );
        let runtime = &w.assistant_runtimes[&port.player.name];
        assert_eq!(runtime.pending_navigation_id, None, "{effect}");
        assert_eq!(runtime.pending_action_id, Some(3), "{effect}");
        assert_eq!(
            runtime.statistics.failures.get("navigation-unreachable"),
            Some(&1),
            "{effect}"
        );
        assert_eq!(
            port.player.actor.entity_state,
            EntityState::Stand,
            "{effect}"
        );
    }
}
