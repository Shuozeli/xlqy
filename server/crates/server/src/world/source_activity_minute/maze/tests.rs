use super::*;
use crate::death_scripts::SourceDeathScriptCatalogue;
use crate::world::MapInstance;
use chrono::TimeZone;
use rand::SeedableRng;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::S2cMsg;

const HANGZHOU: &str = "杭州城";

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

/// 2026-11-22 is a Sunday, 2026-11-18 a Wednesday (server-local clock).
fn sunday(hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
    at_day(22, hour, minute, second)
}

fn wednesday(hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
    at_day(18, hour, minute, second)
}

fn at_day(day: u32, hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
    chrono::Local
        .with_ymd_and_hms(2026, 11, day, hour, minute, second)
        .single()
        .expect("unambiguous fixture time")
}

/// Production templates and the process-wide script variable table; the
/// sixteen 八卦 rooms plus 杭州城 as resident maps.
fn maze_world() -> World {
    let data = data_dir();
    let mut world = World::new(
        crate::world::load_npc_templates(&data).expect("source NPC templates"),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.source_death_scripts =
        SourceDeathScriptCatalogue::load(&data).expect("source death scripts");
    for map in WAVE_ROOMS.iter().copied().chain([HANGZHOU]) {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    world
}

fn ghosts(world: &World) -> Vec<(String, u16, u16)> {
    let mut found = world
        .maps
        .iter()
        .flat_map(|(map, instance)| {
            instance
                .npcs
                .iter()
                .filter(|npc| npc.template.name == WAVE_NPC)
                .map(move |npc| (map.clone(), npc.x, npc.y))
        })
        .collect::<Vec<_>>();
    found.sort();
    found
}

fn chat(events: &mut tokio::sync::broadcast::Receiver<S2cMsg>) -> Vec<String> {
    let mut messages = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } = event {
            messages.push(text);
        }
    }
    messages
}

fn rng() -> rand::rngs::SmallRng {
    rand::rngs::SmallRng::seed_from_u64(7)
}

#[test]
fn sunday_pre_opening_picks_the_route_of_the_day_and_announces_it() {
    // Arrange
    let mut world = maze_world();
    let mut events = world.maps[HANGZHOU].observe();

    // Act
    world.run_source_maze_minute_with(sunday(9, 55, 20), &mut rng());

    // Assert
    let route = world.source_script_var(ROUTE_VAR);
    assert!((1..=3).contains(&route), "route {route}");
    let expected = ["今天是天缘日！", "今天是地福日！", "今天是人和日！"][(route - 1) as usize];
    assert_eq!(chat(&mut events), [expected]);
    assert!(ghosts(&world).is_empty());
}

#[test]
fn sunday_ten_oclock_spawns_eighty_red_ghosts_at_the_fixed_mgsg_points() {
    // Arrange
    let mut world = maze_world();
    let mut events = world.maps[HANGZHOU].observe();

    // Act: the first tick inside CheckTime("10:00","10:01") after 10:00:00.
    world.run_source_maze_minute_with(sunday(10, 0, 30), &mut rng());

    // Assert
    let mut expected = WAVE_ROOMS
        .iter()
        .flat_map(|room| {
            WAVE_POINTS
                .iter()
                .map(move |&(x, y)| (room.to_string(), x, y))
        })
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(ghosts(&world).len(), 80);
    assert_eq!(ghosts(&world), expected);
    assert!((1..=3).contains(&world.source_script_var(ROUTE_VAR)));
    assert_eq!(world.source_script_var(WAVE_VAR), 1);
    assert_eq!(world.source_script_var(MAPS_LOADED_VAR), 1);
    let messages = chat(&mut events);
    assert_eq!(
        &messages[1..],
        [
            "黄鹤楼地宫活动开始！快去杭州城找詹天师参加活动吧！",
            "黄鹤楼地宫出现大量红衣鬼魅！",
        ]
    );
}

#[test]
fn ten_oclock_wave_is_spawned_once_per_window() {
    // Arrange
    let mut world = maze_world();
    world.run_source_maze_minute_with(sunday(10, 0, 30), &mut rng());

    // Act
    world.run_source_maze_minute_with(sunday(10, 2, 30), &mut rng());

    // Assert
    assert_eq!(ghosts(&world).len(), 80);
    assert_eq!(world.source_script_var(WAVE_VAR), 1);
}

#[test]
fn noon_and_two_oclock_waves_follow_the_ten_oclock_wave() {
    // Arrange
    let mut world = maze_world();
    world.run_source_maze_minute_with(sunday(10, 0, 30), &mut rng());
    world.run_source_maze_minute_with(sunday(12, 1, 0), &mut rng());

    // Act
    world.run_source_maze_minute_with(sunday(14, 1, 0), &mut rng());

    // Assert
    assert_eq!(ghosts(&world).len(), 240);
    assert_eq!(world.source_script_var(WAVE_VAR), 3);
}

#[test]
fn inclusive_ten_oclock_boundary_only_warns() {
    // Arrange
    let mut world = maze_world();
    let mut events = world.maps[HANGZHOU].observe();

    // Act: CheckTime("9:59","10:00") is inclusive and returns first.
    world.run_source_maze_minute_with(sunday(10, 0, 0), &mut rng());

    // Assert
    assert!(ghosts(&world).is_empty());
    assert_eq!(
        chat(&mut events)[1..],
        ["黄鹤楼地宫活动还有1分钟就开始啦！"]
    );
}

#[test]
fn weekday_ten_oclock_sets_no_route_and_spawns_nothing() {
    // Arrange
    let mut world = maze_world();
    let mut events = world.maps[HANGZHOU].observe();

    // Act
    world.run_source_maze_minute_with(wednesday(10, 0, 30), &mut rng());

    // Assert
    assert_eq!(world.source_script_var(ROUTE_VAR), 0);
    assert_eq!(world.source_script_var(WAVE_VAR), 0);
    assert!(ghosts(&world).is_empty());
    assert!(chat(&mut events).is_empty());
}

#[test]
fn saturday_ten_oclock_spawns_nothing() {
    // Arrange
    let mut world = maze_world();

    // Act
    world.run_source_maze_minute_with(at_day(21, 10, 0, 30), &mut rng());

    // Assert
    assert_eq!(world.source_script_var(ROUTE_VAR), 0);
    assert!(ghosts(&world).is_empty());
}

#[test]
fn closing_window_resets_route_waves_boss_and_ranking() {
    // Arrange
    let mut world = maze_world();
    world.run_source_maze_minute_with(sunday(10, 0, 30), &mut rng());
    world.set_source_script_var("迷宫出怪", 2);
    world.set_source_script_var("迷宫排名", 4);

    // Act
    world.run_source_maze_minute_with(sunday(16, 1, 0), &mut rng());

    // Assert
    for name in [ROUTE_VAR, WAVE_VAR, "迷宫出怪", "迷宫排名"] {
        assert_eq!(world.source_script_var(name), 0, "{name}");
    }
}

#[test]
fn closing_broadcasts_keep_the_route_until_after_sixteen_hundred() {
    // Arrange
    let mut world = maze_world();
    world.run_source_maze_minute_with(sunday(10, 0, 30), &mut rng());
    let route = world.source_script_var(ROUTE_VAR);
    let mut events = world.maps[HANGZHOU].observe();

    // Act: CheckTime("15:59","16:00") is inclusive and returns first.
    world.run_source_maze_minute_with(sunday(16, 0, 0), &mut rng());

    // Assert
    assert_eq!(world.source_script_var(ROUTE_VAR), route);
    assert_eq!(chat(&mut events), ["今天的黄鹤楼地宫活动已经结束！"]);
}
