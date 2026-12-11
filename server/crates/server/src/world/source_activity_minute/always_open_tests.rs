//! Remake rule: always-open 七星洞二层 / 花雨洞二层 (user decision 2026-11-19).

use super::*;
use crate::operations::calendar::{EventCalendar, MinuteEvent, EVENTS};
use chrono::{Local, NaiveDate, TimeZone};
use xlqy3_shared::models::{EntityState, NpcSpawnOrigin};

const OPEN_EVENTS: [MinuteEvent; 3] = [
    MinuteEvent::QiXingDong,
    MinuteEvent::HuaYuEvening,
    MinuteEvent::HuaYuNoon,
];

fn always_open_calendar() -> EventCalendar {
    let mut calendar = EventCalendar::default();
    for (rule, info) in calendar.events.iter_mut().zip(EVENTS.iter()) {
        rule.always_open = OPEN_EVENTS.contains(&info.event);
    }
    calendar
}

fn local_ms(hour: u32, minute: u32) -> u64 {
    let date = NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();
    let time = NaiveTime::from_hms_opt(hour, minute, 0).unwrap();
    Local
        .from_local_datetime(&date.and_time(time))
        .earliest()
        .unwrap()
        .timestamp_millis() as u64
}

/// The activity world at `hour:minute` on 2026-11-19 with `calendar`.
fn world_at(hour: u32, minute: u32, calendar: EventCalendar) -> World {
    let mut world = activity_world();
    world.set_simulation_clock(engine_clock::controlled_clock_start_paused(Some(local_ms(
        hour, minute,
    ))));
    world.data_mut().event_calendar = calendar;
    world
}

fn minute_pass(world: &mut World) {
    let now = crate::inventory::source_local_datetime_at(world.simulation_clock.unix_time_ms());
    world.run_source_minute_events(now);
}

/// One source 10-second map lifecycle pass on 七星洞二层 covering `secs`.
fn lifecycle(world: &mut World, secs: u32, rng: &mut rand::rngs::SmallRng) {
    let World { maps, data, .. } = world;
    maps.get_mut(QI_XING_MAP)
        .unwrap()
        .process_source_npc_lifecycle(secs, &data.passability, rng);
}

fn roster_count(world: &World, map: &str) -> usize {
    world.maps[map]
        .npcs
        .iter()
        .filter(|npc| npc.provenance.origin == NpcSpawnOrigin::AlwaysOpenActivity)
        .count()
}

/// Kill through the real death script with the environment combat builds.
fn kill_on_map(world: &mut World, map: &str, npc: &str, at: NaiveTime) -> PlayerState {
    let template = world.maps[map]
        .npcs
        .iter()
        .find(|candidate| candidate.template.name == npc)
        .map(|candidate| candidate.template.clone())
        .unwrap_or_else(|| panic!("{npc} is not on {map}"));
    let player = PlayerState {
        name: "挂机测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: map.into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 90,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            asc_class: AscClass::Third,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut players = HashMap::from([(player.name.clone(), player)]);
    let environment = SourceScriptEnvironment {
        online_names: vec!["挂机测试者".into()],
        clock: Some(SourceScriptClock {
            weekday: 4,
            seconds_since_midnight: at.num_seconds_from_midnight(),
        }),
        time_windows_always_open: world.source_map_always_open(map),
        ..SourceScriptEnvironment::default()
    };
    let mut rng = rand::rngs::SmallRng::seed_from_u64(9);
    let outcome = world.source_death_scripts.execute(
        &template.death_script,
        &template.name,
        "挂机测试者",
        &mut players,
        &environment,
        &world.data.items,
        20_000,
        &mut rng,
    );
    assert!(
        outcome.runtime_errors.is_empty(),
        "{:?}",
        outcome.runtime_errors
    );
    players.remove("挂机测试者").expect("killer")
}

#[test]
fn at_three_am_both_caves_hold_their_activity_monsters() {
    // Arrange
    let mut world = world_at(3, 0, always_open_calendar());

    // Act
    minute_pass(&mut world);

    // Assert
    assert_eq!(count(&world, QI_XING_MAP, "九幽魔君"), 2);
    assert_eq!(count(&world, QI_XING_MAP, "双斧魔将"), 2);
    assert_eq!(count(&world, HUA_YU_MAP, "骷髅战将"), 100);
    assert_eq!(count(&world, HUA_YU_MAP, "幽冥鹰王"), 20);
    assert_eq!(count(&world, HUA_YU_MAP, "幽冥鬼王"), 1);
    // 万年树妖: 2 at 20:00, 1 at 13:00 -> the larger wave.
    assert_eq!(count(&world, HUA_YU_MAP, "万年树妖"), 2);
    let roster = world.maps[QI_XING_MAP]
        .npcs
        .iter()
        .chain(world.maps[HUA_YU_MAP].npcs.iter());
    for npc in roster {
        assert_eq!(npc.provenance.origin, NpcSpawnOrigin::AlwaysOpenActivity);
        assert_eq!(
            npc.template.source_type, 0,
            "{} respawns",
            npc.template.name
        );
        assert_eq!(
            npc.temporary_lifetime_secs, 0,
            "{} never expires",
            npc.template.name
        );
        assert!(npc.hp > 0);
    }
    // The timed procedures did not run.
    assert_eq!(world.source_script_var("七星洞活动"), 0);
    assert_eq!(world.source_script_var("神器活动"), 0);
}

#[test]
fn repeated_minute_passes_keep_the_population_capped() {
    // Arrange
    let mut world = world_at(13, 1, always_open_calendar());
    minute_pass(&mut world);
    let before = (
        roster_count(&world, QI_XING_MAP),
        roster_count(&world, HUA_YU_MAP),
    );

    // Act
    for _ in 0..5 {
        minute_pass(&mut world);
    }

    // Assert
    let after = (
        roster_count(&world, QI_XING_MAP),
        roster_count(&world, HUA_YU_MAP),
    );
    assert_eq!(after, before);
    assert_eq!(before, (4, 151));
}

#[test]
fn a_killed_roster_boss_respawns_after_its_template_relive_time() {
    // Arrange
    let mut world = world_at(3, 0, always_open_calendar());
    minute_pass(&mut world);
    let map = world.maps.get_mut(QI_XING_MAP).unwrap();
    let boss = map
        .npcs
        .iter_mut()
        .find(|npc| npc.template.name == "九幽魔君")
        .unwrap();
    let boss_id = boss.id.clone();
    let relive = boss.template.respawn_secs;
    (boss.hp, boss.state, boss.relive_timer) = (0, EntityState::Dead, relive);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(3);
    lifecycle(&mut world, relive - 10, &mut rng);
    minute_pass(&mut world);
    let alive_before = |world: &World| {
        world.maps[QI_XING_MAP]
            .npcs
            .iter()
            .find(|npc| npc.id == boss_id)
            .map(|npc| npc.hp > 0)
    };
    let still_dead = alive_before(&world);

    // Act
    lifecycle(&mut world, 10, &mut rng);

    // Assert
    assert_eq!(still_dead, Some(false), "no early respawn or duplicate");
    assert_eq!(alive_before(&world), Some(true));
    assert_eq!(count(&world, QI_XING_MAP, "九幽魔君"), 2);
}

#[test]
fn kills_at_three_am_pay_the_windowed_rewards() {
    // Arrange
    let mut world = world_at(3, 0, always_open_calendar());
    minute_pass(&mut world);

    // Act
    let lord = kill_on_map(&mut world, QI_XING_MAP, "九幽魔君", time(3, 0));
    let skeleton = kill_on_map(&mut world, HUA_YU_MAP, "骷髅战将", time(3, 0));

    // Assert
    assert_eq!(bag_count(&lord, "神器碎片"), 1);
    assert_eq!(bag_count(&skeleton, "魔魄"), 1);
}

#[test]
fn a_skeleton_kill_does_not_add_a_script_copy_on_an_open_map() {
    // Arrange
    let mut world = world_at(3, 0, always_open_calendar());
    minute_pass(&mut world);
    let intent = crate::death_scripts::SourceSpawnIntent {
        npc_name: "骷髅战将".into(),
        count: 1,
        location: crate::death_scripts::SourceSpawnLocation::RandomMap {
            map_id: HUA_YU_MAP.into(),
        },
    };

    // Act
    world.spawn_source_script_npcs(&intent, &mut rand::rngs::SmallRng::seed_from_u64(1));

    // Assert
    assert_eq!(count(&world, HUA_YU_MAP, "骷髅战将"), 100);
}

#[test]
fn the_entry_scripts_are_open_only_while_the_flag_is_on() {
    // Arrange
    let open = world_at(3, 0, always_open_calendar());
    let closed = world_at(3, 0, EventCalendar::default());

    // Act
    let open_scripts = open.always_open_entry_scripts();
    let closed_scripts = closed.always_open_entry_scripts();

    // Assert
    assert!(open_scripts.contains(&r"task\物品\七宝卷轴.txt".to_string()));
    assert!(open_scripts.contains(&r"task\物品\七宝神仙图.txt".to_string()));
    assert!(open_scripts.contains(&r"task\宝洞\传送.txt".to_string()));
    assert!(open_scripts.contains(&r"task\物品\七星符.txt".to_string()));
    assert!(closed_scripts.is_empty());
    assert!(open.source_map_always_open(QI_XING_MAP) && open.source_map_always_open(HUA_YU_MAP));
    assert!(!closed.source_map_always_open(QI_XING_MAP));
}

#[test]
fn with_the_flag_off_the_caves_stay_closed_at_three_am_and_kills_pay_nothing() {
    // Arrange
    let mut world = world_at(3, 0, EventCalendar::default());
    minute_pass(&mut world);
    world.run_source_qixingdong_minute(time(13, 1));

    // Act
    let killer = kill_on_map(&mut world, QI_XING_MAP, "九幽魔君", time(3, 0));

    // Assert
    assert_eq!(roster_count(&world, QI_XING_MAP), 0);
    assert_eq!(roster_count(&world, HUA_YU_MAP), 0);
    assert_eq!(bag_count(&killer, "神器碎片"), 0);
}

#[test]
fn with_the_flag_off_the_source_window_opens_at_one_pm() {
    // Arrange
    let mut world = world_at(13, 1, EventCalendar::default());

    // Act
    minute_pass(&mut world);

    // Assert: the original QiXingDong / NewShen procedures ran.
    assert_eq!(world.source_script_var("七星洞活动"), 1);
    assert_eq!(count(&world, QI_XING_MAP, "九幽魔君"), 2);
    assert_eq!(count(&world, HUA_YU_MAP, "骷髅战将"), 100);
    assert_eq!(roster_count(&world, QI_XING_MAP), 0);
    assert!(world.maps[QI_XING_MAP]
        .npcs
        .iter()
        .filter(|npc| npc.template.name == "九幽魔君")
        .all(|npc| npc.template.source_type == 1));
}

#[test]
fn clearing_the_flag_removes_the_roster_on_the_next_minute() {
    // Arrange
    let mut world = world_at(3, 0, always_open_calendar());
    minute_pass(&mut world);
    world.data_mut().event_calendar = EventCalendar::default();

    // Act
    minute_pass(&mut world);

    // Assert
    assert_eq!(roster_count(&world, QI_XING_MAP), 0);
    assert_eq!(roster_count(&world, HUA_YU_MAP), 0);
}
