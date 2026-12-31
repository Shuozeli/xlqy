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
        "roam-walk-through-test",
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
async fn a_natural_roam_callback_plans_through_a_standing_npc() {
    // Arrange: one source-cell corridor forces every sampled destination
    // beyond the standing NPC, through its cell.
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
        map: "漫游窄道".into(),
        x: 32,
        y: 112,
        life: 100,
        life_max: 100,
        speed: 20,
        entity_state: EntityState::Stand,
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
    let mut visibility =
        SessionVisibility::new(&player.name, &player.map, player.x, player.y, &views);
    let world = crate::world::share(world);
    let mut player = player;
    let mut revision = 0;
    assert!(visibility.source_npc_visible(&player.map, &npc_id));

    // Act: actual 100 ms session ticks admit the first one-second MainLoop.
    let mut plan = None;
    for _ in 0..12 {
        let messages = natural_tick(&mut player, &world, &mut visibility, &mut revision).await;
        plan = messages.into_iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan),
            _ => None,
        });
        if plan.is_some() {
            break;
        }
    }

    // Assert: the NPC still stands, and the route crosses its cell.
    let plan = plan.expect("the first natural RandomMove plans a route");
    let w = world.lease().await;
    let npc = &w.maps[&player.map].npcs[0];
    assert_eq!(npc.state, EntityState::Stand);
    assert!(plan
        .waypoints
        .iter()
        .any(|point| (point.x, point.y) == (npc.x, npc.y)));
    assert!(plan.waypoints.last().unwrap().x > npc.x);
}
