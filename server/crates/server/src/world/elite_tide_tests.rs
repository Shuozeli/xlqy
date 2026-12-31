use super::super::near_refresh_traffic_tests::production_world;
use super::*;

const MAP: &str = "桐柏山";
const TEN_SECONDS: u64 = 10_000;

/// A moment at which the tide of `MAP` begins (`true`) or another map's does.
fn window(on_map: bool) -> u64 {
    let window_ms = 90 * 60_000;
    let starts = (20_000..21_000).map(|index| index * window_ms);
    starts.into_iter().find(|start| current(*start).is_map_active(MAP) == on_map).unwrap()
}

/// Minutes until a monster of `class`, killed at `start`, stands again.
fn minutes_dead(class: u8, start: u64) -> u64 {
    let mut world = production_world(&[MAP]);
    let map = world.maps.get_mut(MAP).unwrap();
    let npc = map.npcs.iter_mut().find(|npc| {
        npc.entity_kind == EntityKind::Enemy && npc.template.source_class == class
    });
    let npc = npc.unwrap();
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = npc.template.respawn_secs;
    let id = npc.id.clone();
    let mut now = start;
    while map.npcs.iter().any(|npc| npc.id == id && npc.state == EntityState::Dead) {
        now += TEN_SECONDS;
        map.hasten_dead_elites(&current(now), now, 10);
        map.process_source_npc_lifecycle(10, &world.data.passability, &mut rand::thread_rng());
    }
    (now - start) / 60_000
}

#[test]
fn a_green_elite_rests_a_fifth_less_in_the_tide() {
    // Arrange
    let (tide, calm) = (window(true), window(false));

    // Act
    let minutes = [minutes_dead(1, tide), minutes_dead(1, calm)];

    // Assert: 60 minutes at 1.25 times the speed are 48.
    assert_eq!(minutes, [48, 60]);
}

#[test]
fn ordinary_monsters_keep_their_time_in_the_tide() {
    // Act
    let minutes = minutes_dead(0, window(true));

    // Assert
    assert_eq!(minutes, 1);
}

#[tokio::test]
async fn the_world_tick_hastens_elites_of_the_tide() {
    // Arrange
    let mut world = production_world(&[MAP]);
    let clock = engine_clock::controlled_clock_at(window(true) + TEN_SECONDS);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    let npc = world.maps.get_mut(MAP).unwrap().npcs.iter_mut();
    let npc = npc.into_iter().find(|npc| npc.template.source_class == 1).unwrap();
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = 3_600;
    let id = npc.id.clone();
    let world = crate::world::share(world);

    // Act: the lifecycle pass is every tenth tick.
    for _ in 0..10 {
        crate::world::tick_once(&world).await;
    }

    // Assert: ten seconds and the two whole ones gained.
    let world = world.lease().await;
    assert_eq!(world.maps[MAP].find_npc(&id).unwrap().relive_timer, 3_588);
}
