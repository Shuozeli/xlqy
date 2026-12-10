use super::*;
use crate::death_scripts::{
    SourceDeathScriptCatalogue, SourceScriptClock, SourceScriptEnvironment,
};
use crate::world::{MapInstance, SourceMapNpcCatalogue};
use rand::SeedableRng;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{AscClass, PlayerState, S2cMsg};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn time(hour: u32, minute: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, 0).expect("valid fixture time")
}

/// Production templates, MapList/.npc populations, portal filenames, death
/// scripts and items; only passability is a fully open synthetic grid.
fn activity_world() -> World {
    let data = data_dir();
    let mut passability = crate::passability::PassabilityMap::new();
    for map in [QI_XING_MAP, TRIAL_MAP, HUA_YU_MAP] {
        passability.insert_test_map(map, 200, 500, vec![0; 200 * 500]);
    }
    let mut world = World::new(
        crate::world::load_npc_templates(&data).expect("source NPC templates"),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::load(&data).expect("source mounts"),
    );
    world.data_mut().source_portals =
        crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    world.data_mut().source_map_npcs =
        SourceMapNpcCatalogue::load(&data).expect("source populations");
    world.source_death_scripts =
        SourceDeathScriptCatalogue::load(&data).expect("source death scripts");
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
    for map in [QI_XING_MAP, TRIAL_MAP, HUA_YU_MAP] {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    world
}

fn count(world: &World, map: &str, name: &str) -> usize {
    world.maps[map]
        .npcs
        .iter()
        .filter(|npc| npc.template.name == name)
        .count()
}

fn chat(events: &mut tokio::sync::broadcast::Receiver<S2cMsg>) -> Vec<String> {
    let mut messages = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let S2cMsg::Chat { text, .. } = event {
            messages.push(text);
        }
    }
    messages
}

/// Kill one spawned activity NPC through its real template death script.
fn kill_solo(world: &mut World, map: &str, npc: &str, at: NaiveTime) -> PlayerState {
    kill_solo_with_outcome(world, map, npc, at).0
}

fn kill_solo_with_outcome(
    world: &mut World,
    map: &str,
    npc: &str,
    at: NaiveTime,
) -> (PlayerState, crate::death_scripts::SourceDeathOutcome) {
    let template = world.maps[map]
        .npcs
        .iter()
        .find(|candidate| candidate.template.name == npc)
        .map(|candidate| candidate.template.clone())
        .unwrap_or_else(|| panic!("{npc} was not spawned in {map}"));
    let player = PlayerState {
        name: "活动测试者".into(),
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
        online_names: vec!["活动测试者".into()],
        clock: Some(SourceScriptClock {
            weekday: 3,
            seconds_since_midnight: at.num_seconds_from_midnight(),
        }),
        ..SourceScriptEnvironment::default()
    };
    let mut rng = rand::rngs::SmallRng::seed_from_u64(5);
    let outcome = world.source_death_scripts.execute(
        &template.death_script,
        &template.name,
        "活动测试者",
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
    (players.remove("活动测试者").expect("killer"), outcome)
}

fn granted_exp(outcome: &crate::death_scripts::SourceDeathOutcome) -> i64 {
    outcome
        .operations
        .get("活动测试者")
        .into_iter()
        .flatten()
        .filter_map(|operation| match operation {
            crate::death_scripts::SourcePlayerOperation::AddExp(value) => Some(*value),
            _ => None,
        })
        .sum()
}

fn bag_count(player: &PlayerState, item: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == item)
        .map(|slot| u32::from(slot.quantity))
        .sum()
}

use chrono::Timelike;

#[test]
fn qixingdong_opening_reloads_the_floor_and_spawns_the_artifact_bosses_once() {
    // Arrange
    let mut world = activity_world();
    let mut events = world.maps[QI_XING_MAP].observe();

    // Act
    world.run_source_qixingdong_minute(time(13, 1));
    world.run_source_qixingdong_minute(time(13, 2));

    // Assert
    assert_eq!(count(&world, QI_XING_MAP, "九幽魔君"), 2);
    assert_eq!(count(&world, QI_XING_MAP, "双斧魔将"), 2);
    assert_eq!(count(&world, QI_XING_MAP, "暗翼蝠王"), 60);
    assert_eq!(world.source_script_var("七星洞活动"), 1);
    assert_eq!(chat(&mut events), ["今天13点的七星洞二层活动已经开始了！"]);
}

#[test]
fn qixingdong_close_window_rearms_the_evening_opening() {
    // Arrange
    let mut world = activity_world();
    world.run_source_qixingdong_minute(time(13, 1));

    // Act
    world.run_source_qixingdong_minute(time(14, 3));

    // Assert
    assert_eq!(world.source_script_var("七星洞活动"), 0);
    world.run_source_qixingdong_minute(time(20, 4));
    assert_eq!(world.source_script_var("七星洞活动"), 1);
}

#[test]
fn qixingdong_inclusive_pre_start_boundary_only_announces() {
    // Arrange
    let mut world = activity_world();
    let mut events = world.maps[QI_XING_MAP].observe();

    // Act: CheckTime("12:59","13:00") is inclusive and returns first.
    world.run_source_qixingdong_minute(time(13, 0));

    // Assert
    assert_eq!(count(&world, QI_XING_MAP, "九幽魔君"), 0);
    assert_eq!(world.source_script_var("七星洞活动"), 0);
    assert_eq!(
        chat(&mut events),
        ["今天13点的七星洞二层活动还有1分钟就要开始了！"]
    );
}

#[test]
fn nine_nether_lord_solo_kill_in_window_grants_one_bound_artifact_fragment() {
    // Arrange
    let mut world = activity_world();
    world.run_source_qixingdong_minute(time(20, 1));

    // Act
    let (killer, outcome) =
        kill_solo_with_outcome(&mut world, QI_XING_MAP, "九幽魔君", time(20, 30));

    // Assert
    assert_eq!(bag_count(&killer, "神器碎片"), 1);
    assert!(killer
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|slot| slot.name == "神器碎片" && slot.bound));
    assert_eq!(granted_exp(&outcome), 100_000);
}

#[test]
fn nine_nether_lord_kill_outside_the_activity_hours_grants_nothing() {
    // Arrange
    let mut world = activity_world();
    world.run_source_qixingdong_minute(time(13, 1));

    // Act
    let killer = kill_solo(&mut world, QI_XING_MAP, "九幽魔君", time(15, 0));

    // Assert
    assert_eq!(bag_count(&killer, "神器碎片"), 0);
}

#[test]
fn trial_opening_spawns_the_ancient_beast_and_two_guardians_once() {
    // Arrange
    let mut world = activity_world();
    let mut events = world.maps[TRIAL_MAP].observe();

    // Act
    world.run_source_trial_minute(time(12, 0));
    world.run_source_trial_minute(time(12, 5));

    // Assert
    assert_eq!(count(&world, TRIAL_MAP, "远古神兽"), 1);
    assert_eq!(count(&world, TRIAL_MAP, "守护兽"), 2);
    assert_eq!(
        chat(&mut events),
        [
            "远古神兽惊现试炼幻境！",
            "12点至13点的试炼幻境经验双倍时间开始了！"
        ]
    );
}

#[test]
fn trial_guard_resets_after_the_window_so_the_evening_beast_appears() {
    // Arrange
    let mut world = activity_world();
    world.run_source_trial_minute(time(12, 0));
    world.run_source_trial_minute(time(12, 12));

    // Act
    world.run_source_trial_minute(time(20, 1));

    // Assert
    assert_eq!(count(&world, TRIAL_MAP, "远古神兽"), 2);
}

#[test]
fn spawned_ancient_beast_solo_kill_grants_trial_stone_and_earth_key() {
    // Arrange
    let mut world = activity_world();
    world.run_source_trial_minute(time(20, 0));

    // Act
    let killer = kill_solo(&mut world, TRIAL_MAP, "远古神兽", time(20, 20));

    // Assert
    assert_eq!(bag_count(&killer, "试炼石"), 1);
    assert_eq!(bag_count(&killer, "土宝箱钥匙"), 1);
    // Source 元神 50 + 500,000 capped EXP converted (满级经验转元神).
    assert_eq!(killer.progress.numen, 50 + 5);
    assert_eq!(killer.standing.fame, 10);
}

#[test]
fn spawned_trial_guardian_solo_kill_grants_one_trial_stone() {
    // Arrange
    let mut world = activity_world();
    world.run_source_trial_minute(time(20, 0));

    // Act
    let killer = kill_solo(&mut world, TRIAL_MAP, "守护兽", time(20, 20));

    // Assert
    assert_eq!(bag_count(&killer, "试炼石"), 1);
    // Source 元神 20 + 200,000 capped EXP converted (满级经验转元神).
    assert_eq!(killer.progress.numen, 20 + 2);
}

#[test]
fn hua_yu_evening_opening_reloads_and_spawns_every_source_boss_row() {
    // Arrange
    let mut world = activity_world();

    // Act
    world.run_source_hua_yu_evening_minute(time(20, 9));

    // Assert
    for (name, expected) in HUA_YU_EVENING_BOSSES {
        assert_eq!(
            count(&world, HUA_YU_MAP, name),
            *expected as usize,
            "{name}"
        );
    }
    assert_eq!(count(&world, HUA_YU_MAP, "骷髅武士"), 50);
    assert_eq!(world.source_script_var("神器活动"), 1);
}

#[test]
fn hua_yu_evening_close_frees_the_floor() {
    // Arrange
    let mut world = activity_world();
    world.run_source_hua_yu_evening_minute(time(20, 1));

    // Act
    world.run_source_hua_yu_evening_minute(time(22, 1));

    // Assert
    assert!(world.maps[HUA_YU_MAP].npcs.is_empty());
    assert_eq!(world.source_script_var("神器活动"), 0);
}

#[test]
fn hua_yu_noon_opening_spawns_the_skeleton_general_list_once() {
    // Arrange
    let mut world = activity_world();

    // Act
    world.run_source_hua_yu_noon_minute(time(13, 1));
    world.run_source_hua_yu_noon_minute(time(13, 1));

    // Assert
    for (name, expected) in HUA_YU_NOON_BOSSES {
        assert_eq!(
            count(&world, HUA_YU_MAP, name),
            *expected as usize,
            "{name}"
        );
    }
}

#[test]
fn hua_yu_noon_close_frees_the_floor_while_generals_remain() {
    // Arrange
    let mut world = activity_world();
    world.run_source_hua_yu_noon_minute(time(13, 1));

    // Act: 13:59-14:00 is the inclusive warning minute, so close at 14:01.
    world.run_source_hua_yu_noon_minute(time(14, 1));

    // Assert
    assert!(world.maps[HUA_YU_MAP].npcs.is_empty());
}

#[test]
fn hua_yu_artifact_bosses_grant_their_source_fragments_to_a_solo_killer() {
    // Arrange
    let mut world = activity_world();
    world.run_source_hua_yu_evening_minute(time(20, 1));
    let cases = [
        ("幽冥鬼王", "神器碎片"),
        ("冥界夜叉", "神器碎片"),
        ("异域修罗", "70级神器碎片"),
        ("赤角仙", "70级仙器碎片"),
    ];

    for (boss, fragment) in cases {
        // Act
        let killer = kill_solo(&mut world, HUA_YU_MAP, boss, time(20, 40));

        // Assert
        assert_eq!(bag_count(&killer, fragment), 1, "{boss}");
        assert_eq!(bag_count(&killer, "补天神石"), 1, "{boss}");
    }
}

#[test]
fn skeleton_general_noon_kill_grants_one_magic_soul() {
    // Arrange
    let mut world = activity_world();
    world.run_source_hua_yu_noon_minute(time(13, 1));

    // Act
    let killer = kill_solo(&mut world, HUA_YU_MAP, "骷髅战将", time(13, 30));

    // Assert
    assert_eq!(bag_count(&killer, "魔魄"), 1);
}

#[path = "always_open_tests.rs"]
mod always_open_tests;
