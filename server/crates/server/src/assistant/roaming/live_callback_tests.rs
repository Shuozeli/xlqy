//! A source-timed RandomMove callback must read the connection's *current*
//! client-obstacle projection, not the NPC pose from an earlier plan.

use crate::{
    assistant::{Config, Runtime},
    passability::{PassabilityMap, MAP_OBST},
    session::handle_assistant_tick,
    world::{npc_view, SessionVisibility, SharedWorld, World},
};
use engine_clock::controlled_clock_at;
use rand::{rngs::SmallRng, SeedableRng};
use std::{collections::HashMap, time::Duration};
use xlqy3_shared::models::{EntityState, NpcTemplate, PlayerState, S2cMsg};

const START_MS: u64 = 1_000_000;

async fn natural_tick(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
    revision: &mut i64,
) -> Vec<S2cMsg> {
    world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(100))
        .unwrap();
    let mut bytes = crate::session::Out::new();
    handle_assistant_tick(
        "roam-live-occupancy-test",
        revision,
        player,
        world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        visibility,
    )
    .await
    .unwrap();
    let messages = crate::session::outgoing::game_messages(&bytes);
    messages
}

#[tokio::test]
async fn same_visible_npc_vacates_its_cell_before_next_natural_roam_callback() {
    // Arrange: one source-cell corridor forces every sampled destination
    // beyond the standing NPC through its occupied on-foot cell. Both fresh
    // RandomMove samples are selected from deterministic seeds in that range.
    let mut passability = PassabilityMap::new();
    let mut cells = vec![MAP_OBST; 16 * 4];
    for x in 0..16 {
        cells[3 * 16 + x] = 0;
    }
    passability.insert_test_map("漫游窄道", 16, 4, cells);
    let seed = (0..1_000)
        .find(|seed| {
            [*seed, *seed + 1].into_iter().all(|candidate| {
                let mut rng = SmallRng::seed_from_u64(candidate);
                passability
                    .sample_assistant_destination("漫游窄道", &mut rng)
                    .is_some_and(|(x, y)| x > 224 && y < 128)
            })
        })
        .expect("a pair of far, in-bounds source samples");
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.simulation_clock = controlled_clock_at(START_MS);
    world.simulation_clock.pause().unwrap();
    world.debug_random_seed = Some(seed);
    world.data_mut().npc_templates.insert(
        "站立路障".into(),
        NpcTemplate {
            name: "站立路障".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("漫游窄道", &[("站立路障".into(), 1, 224, 112)]);
    let npc_id = world.maps["漫游窄道"].npcs[0].id.clone();
    let player = PlayerState {
        name: "漫游测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "漫游窄道".into(),
            x: 32,
            y: 112,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 20,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            START_MS,
        )
        .unwrap();
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world.online.insert(player.name.clone(), player.clone());
    let views = world.maps["漫游窄道"]
        .npcs
        .iter()
        .map(npc_view)
        .collect::<Vec<_>>();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &views,
    );
    let world = crate::world::share(world);
    let mut player = player;
    let mut revision = 0;
    assert!(visibility.source_npc_visible(&player.location.map, &npc_id));

    // Act: actual 100 ms session ticks admit the first one-second MainLoop.
    // Standing occupies the source cell. The NPC then changes Stand -> Run
    // without moving, and only ordinary ticks admit the next MainLoop.
    let mut first_plan = None;
    for _ in 0..12 {
        let messages = natural_tick(&mut player, &world, &mut visibility, &mut revision).await;
        if let Some(plan) = messages.into_iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan),
            _ => None,
        }) {
            first_plan = Some(plan);
            break;
        }
    }
    let first_plan =
        first_plan.expect("first natural RandomMove creates a blocked-before-NPC route");
    let first_route = world.lease().await.assistant_navigations[&player.name].clone();
    let initial_npc_position = {
        let mut w = world.lease().await;
        let npc = &mut w.maps.get_mut(&player.location.map).unwrap().npcs[0];
        let position = (npc.x, npc.y);
        npc.state = EntityState::Run;
        position
    };
    let mut second_plan = None;
    for _ in 0..30 {
        let messages = natural_tick(&mut player, &world, &mut visibility, &mut revision).await;
        if let Some(plan) = messages.into_iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan),
            _ => None,
        }) {
            second_plan = Some(plan);
            break;
        }
    }
    let second_plan = second_plan.expect("next admitted RandomMove replans after route end");

    // Assert: no debug AI step, direct planner call, actor displacement, or
    // Assistant restart is involved. The same introduced NPC vacated only by
    // changing pose, and the new source path crosses its former obstacle cell.
    let w = world.lease().await;
    let second_route = &w.assistant_navigations[&player.name];
    let same_npc = &w.maps[&player.location.map].npcs[0];
    assert_eq!(same_npc.id, npc_id);
    assert_eq!((same_npc.x, same_npc.y), initial_npc_position);
    assert_eq!(same_npc.state, EntityState::Run);
    assert!(visibility.source_npc_visible(&player.location.map, &npc_id));
    assert_eq!(first_route.fixed_destination, Some((160, 112)));
    assert!(!first_route.waypoints.contains(&initial_npc_position));
    assert_eq!(
        first_plan.waypoints.last().map(|point| (point.x, point.y)),
        Some((160, 112))
    );
    assert!(second_route.waypoints.contains(&initial_npc_position));
    assert!(second_route.fixed_destination.unwrap().0 > initial_npc_position.0);
    assert!(second_plan
        .waypoints
        .iter()
        .any(|point| (point.x, point.y) == initial_npc_position));
    assert_eq!(first_route.run_id, 7);
    assert_eq!(second_route.run_id, 7);
    assert_eq!(w.assistant_runtimes[&player.name].run_id, 7);
    assert_eq!(w.debug_random_counter, 2);
}
