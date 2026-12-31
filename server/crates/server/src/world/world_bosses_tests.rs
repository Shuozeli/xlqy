use super::super::near_refresh_traffic_tests::production_world;
use super::*;

fn every_boss_map() -> World {
    let config = crate::v3_config::current();
    let bosses = &config.world_bosses;
    let maps: Vec<&str> = bosses.places().map(|boss| boss.map_name).collect();
    let mut world = production_world(&maps);
    for (name, map) in &mut world.maps {
        World::apply_v3_map_difficulty_scaling(name, &mut map.npcs);
        map.populated = true;
    }
    world
}

#[test]
fn every_world_boss_is_the_strongest_of_its_map_and_can_be_attacked() {
    // Arrange
    let mut world = every_boss_map();

    // Act: the first tick lets every boss appear but the mount bosses, which
    // wait for their hour.
    world.tick_v3_world();
    world.v3.mount_bosses_are_due();
    world.tick_v3_world();

    // Assert
    let declared = crate::v3_config::current().world_bosses.places().count();
    assert_eq!(world.v3.bosses.len(), declared);
    for boss in world.v3.bosses.values() {
        let npcs = &world.maps[&boss.map_name].npcs;
        let id = format!("v3_boss_{}", boss.boss_id);
        let npc = npcs.iter().find(|npc| npc.id == id).expect("on its map");
        assert_eq!([npc.x, npc.y].map(i32::from), boss.coord, "{}", boss.name);
        assert_eq!(npc.hp, npc.template.life_max);
        assert!(matches!(npc.interaction, PassiveAttack | ActiveAttack));
        for other in npcs.iter().filter(|other| is_ordinary(other)) {
            let (strong, weak) = (&npc.template, &other.template);
            assert!(strong.life_max >= 20 * weak.life_max, "{} {}", boss.name, weak.name);
            assert!(strong.phys_atk > weak.phys_atk, "{} {}", boss.name, weak.name);
            assert!(strong.phys_def > weak.phys_def, "{} {}", boss.name, weak.name);
            // On 泰山 everything has the level of its original, 115.
            assert!(strong.level >= weak.level, "{} {}", boss.name, weak.name);
        }
    }
}

#[test]
fn a_mount_boss_has_the_figure_that_is_declared_for_it() {
    // Arrange
    let mut world = every_boss_map();
    world.tick_v3_world();
    world.v3.mount_bosses_are_due();

    // Act
    world.tick_v3_world();

    // Assert
    let config = crate::v3_config::current();
    for boss in &config.world_bosses.mount_bosses {
        let npcs = &world.maps[&boss.map_name].npcs;
        let kin = npcs.iter().find(|npc| npc.template.name == boss.looks_like).expect("lives there");
        let npc = npcs.iter().find(|npc| npc.template.name == boss.name).expect("on its map");
        assert_eq!(npc.chr_file, kin.chr_file, "{}", boss.name);
    }
}

#[test]
fn a_living_boss_keeps_its_wounds_and_a_new_one_has_all_its_life() {
    // Arrange
    let mut world = every_boss_map();
    world.tick_v3_world();
    let life = |world: &World| {
        let npcs = &world.maps["桐柏山"].npcs;
        let boss = npcs.iter().filter(|npc| npc.id.starts_with("v3_boss_"));
        boss.map(|npc| npc.hp).collect::<Vec<_>>()
    };
    let wound = |world: &mut World, hp: i32| {
        let npcs = &mut world.maps.get_mut("桐柏山").unwrap().npcs;
        let boss = npcs.iter_mut().find(|npc| npc.id.starts_with("v3_boss_"));
        boss.unwrap().hp = hp;
    };
    let full = life(&world);

    // Act
    wound(&mut world, 5);
    world.sync_v3_world_bosses_on_map("桐柏山");
    let wounded = life(&world);
    wound(&mut world, 0);
    world.sync_v3_world_bosses_on_map("桐柏山");

    // Assert
    assert_eq!(wounded, [5]);
    assert_eq!(life(&world), full);
}

/// The bosses that stand or lie on 洞庭湖.
fn bosses_of_the_lake(world: &World) -> Vec<&NpcInstance> {
    world.maps["洞庭湖"].npcs.iter().filter(|npc| is_world_boss(npc)).collect()
}

/// Kills the boss of 洞庭湖 the way a lethal hit does.
fn kill_the_boss_of_the_lake(world: &mut World) {
    let npcs = &mut world.maps.get_mut("洞庭湖").unwrap().npcs;
    let npc = npcs.iter_mut().find(|npc| is_world_boss(npc)).unwrap();
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = npc.template.respawn_secs;
    let boss = world.v3.bosses.values_mut().find(|boss| boss.map_name == "洞庭湖");
    boss.unwrap().alive = false;
}

/// Two minutes of the ten-second pass over the monsters of 洞庭湖.
fn two_minutes_on_the_lake(world: &mut World) {
    let map = world.maps.get_mut("洞庭湖").unwrap();
    for _ in 0..12 {
        map.process_source_npc_lifecycle(10, &world.data.passability, &mut rand::thread_rng());
    }
}

#[test]
fn a_dead_boss_does_not_come_back_like_an_ordinary_monster() {
    // Arrange
    let mut world = every_boss_map();
    world.tick_v3_world();
    kill_the_boss_of_the_lake(&mut world);

    // Act
    two_minutes_on_the_lake(&mut world);

    // Assert
    assert!(bosses_of_the_lake(&world).is_empty());
}

#[test]
fn the_next_boss_stands_where_the_broadcast_says() {
    // Arrange
    let mut world = every_boss_map();
    world.tick_v3_world();
    kill_the_boss_of_the_lake(&mut world);
    two_minutes_on_the_lake(&mut world);
    let place = [2_976, 13_008];
    let boss = world.v3.bosses.values_mut().find(|boss| boss.map_name == "洞庭湖").unwrap();
    (boss.alive, boss.coord) = (true, place);

    // Act
    world.sync_v3_world_bosses_on_map("洞庭湖");

    // Assert
    let bosses = bosses_of_the_lake(&world);
    let places: Vec<_> = bosses.iter().map(|npc| [npc.x, npc.y].map(i32::from)).collect();
    assert_eq!(places, [place]);
}

#[test]
fn a_living_boss_stays_on_its_map() {
    // Arrange
    let mut world = every_boss_map();
    world.tick_v3_world();
    let before: Vec<_> = bosses_of_the_lake(&world).iter().map(|npc| (npc.x, npc.y, npc.hp)).collect();

    // Act
    two_minutes_on_the_lake(&mut world);

    // Assert
    let after: Vec<_> = bosses_of_the_lake(&world).iter().map(|npc| (npc.x, npc.y, npc.hp)).collect();
    assert_eq!(before.len(), 1);
    assert_eq!(after, before);
}

/// Cells of `map` that a rider can reach from `start` (洞庭湖 has islands).
fn ridden_from(world: &World, map: &str, start: (u16, u16)) -> std::collections::HashSet<(u16, u16)> {
    let open = |cell: (u16, u16)| {
        world.data.passability.is_passable(map, cell.0 * 64 + 32, cell.1 * 32 + 16, true)
    };
    let mut seen = std::collections::HashSet::new();
    let mut queue = vec![(start.0 / 64, start.1 / 32)];
    while let Some((x, y)) = queue.pop() {
        if x >= 1000 || y >= 1000 || !open((x, y)) || !seen.insert((x, y)) {
            continue;
        }
        let near = [(x + 1, y), (x, y + 1), (x.wrapping_sub(1), y), (x, y.wrapping_sub(1))];
        queue.extend(near);
    }
    seen
}

#[test]
fn a_rider_reaches_every_boss_place_from_most_of_its_map() {
    // Arrange
    let world = every_boss_map();
    let bosses = &crate::v3_config::current().world_bosses;

    for boss in bosses.places() {
        let map = boss.map_name;
        for point in boss.spawn_points {
            // Act
            let cells = ridden_from(&world, map, (point[0] as u16, point[1] as u16));

            // Assert: most of the map's own monsters can be reached too.
            let npcs = world.maps[map].npcs.iter().filter(|npc| is_ordinary(npc));
            let (mut same, mut all) = (0, 0);
            for npc in npcs {
                all += 1;
                same += usize::from(cells.contains(&(npc.x / 64, npc.y / 32)));
            }
            assert!(same * 2 > all, "{map} {point:?}: {same} of {all}");
        }
    }
}
