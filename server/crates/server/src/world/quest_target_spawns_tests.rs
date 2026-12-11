use super::*;
use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
use crate::task_ir::TaskWorldAction;
use crate::world::{
    load_npc_templates, MapInstance, NpcInstance, SharedWorld, SourceMapNpcCatalogue, World,
};
use rand::SeedableRng;
use xlqy3_shared::models::{EntityState, NpcSpawnOrigin, PlayerState};

const ELING_MAPS: [&str; 3] = ["天台山", "天目山", "雁荡山"];

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn valid_declaration(schema_version: u32, extra_group_field: &str) -> String {
    format!(
        r#"{{
  "format": "xlqy-quest-target-spawns",
  "schema_version": {schema_version},
  "provenance": {{"decision": "test"}},
  "respawn_secs": 60,
  "groups": [{{
    "quest": "妖祸人间", "name": "恶灵", "map": "天台山",
    "source_script": "Task/活动/恶灵出怪.txt", "source_anchor": [12772, 10529],
    "positions": [[13092, 10689]]{extra_group_field}
  }}]
}}"#
    )
}

/// A world holding only `maps`, instantiated from the production catalogue,
/// templates and passability (the full corpus spawn is not needed here).
fn production_world(maps: &[&str]) -> World {
    let data_dir = data_dir();
    let templates = load_npc_templates(&data_dir).expect("load templates");
    let passability = crate::passability::PassabilityMap::load(&data_dir);
    let mut world = World::new(
        templates,
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().source_map_npcs =
        SourceMapNpcCatalogue::load(&data_dir).expect("load catalogue");
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    for map_name in maps {
        let npcs = world
            .data
            .source_map_npcs
            .instantiate_map(
                map_name,
                &world.data.npc_templates,
                &world.data.passability,
                false,
                &mut rng,
            )
            .expect("instantiate map");
        let mut map = MapInstance::new((*map_name).to_string());
        map.npcs = npcs;
        world.maps.insert((*map_name).to_string(), map);
    }
    world
}

fn overlay_npcs<'a>(world: &'a World, map: &str, name: &str) -> Vec<&'a NpcInstance> {
    world.maps[map]
        .npcs
        .iter()
        .filter(|npc| {
            npc.template.name == name && npc.provenance.origin == NpcSpawnOrigin::QuestTargetOverlay
        })
        .collect()
}

fn named_count(world: &World, map: &str, name: &str) -> usize {
    world.maps[map]
        .npcs
        .iter()
        .filter(|npc| npc.template.name == name)
        .count()
}

#[test]
fn production_overlay_validates_with_a_sixty_second_respawn() {
    // Arrange
    let data_dir = data_dir();

    // Act
    let overlay = QuestTargetSpawns::load(&data_dir).expect("validate overlay");

    // Assert
    assert_eq!(overlay.respawn_secs, 60);
    assert_eq!(overlay.count(), 62);
    for name in [
        "恶灵",
        "锤象魔",
        "巨熊怪",
        "青须寒鬼",
        "刀隼",
        "九尾狐",
        "无头魔",
        "雷兽",
        "寒冰尸魔",
        "无头战魔",
        "白虎煞神",
        "凶鬼",
        "魔界守门犬",
        "华仁",
        "华府家丁",
        "虾将",
        "蛙魔",
        "蟾蜍妖",
        "蟹魔将",
    ] {
        assert!(overlay.suppresses_script_spawn(name), "{name}");
    }
    // Boss / event / item-summoned targets stay script-only.
    for name in [
        "邪魔龙神",
        "魔蛟",
        "炎龙",
        "护宝小妖",
        "树虫",
        "赤明",
        "木魔",
    ] {
        assert!(!overlay.suppresses_script_spawn(name), "{name}");
    }
}

#[test]
fn unsupported_schema_version_fails_closed() {
    // Arrange
    let raw = valid_declaration(2, "");

    // Act
    let result = QuestTargetSpawns::parse(&raw);

    // Assert
    assert!(result.is_err());
}

#[test]
fn unknown_group_field_fails_closed() {
    // Arrange
    let raw = valid_declaration(1, r#", "behavior": 2"#);

    // Act
    let result = QuestTargetSpawns::parse(&raw);

    // Assert
    assert!(result.is_err());
}

#[test]
fn duplicate_map_and_name_group_fails_closed() {
    // Arrange
    let one = valid_declaration(1, "");
    let group_start = one.find("{\n    \"quest\"").unwrap();
    let group_end = one.rfind('}').unwrap();
    let group_end = one[..group_end].rfind(']').unwrap();
    let group = &one[group_start..group_end];
    let raw = one.replacen(group, &format!("{group},{group}"), 1);

    // Act
    let result = QuestTargetSpawns::parse(&raw);

    // Assert
    let error = result.expect_err("duplicate group is refused");
    assert!(format!("{error:#}").contains("declared twice"));
}

#[test]
fn eling_is_a_fixed_spawn_beside_each_mountain_xiongtu() {
    // Arrange / Act
    let world = production_world(&ELING_MAPS);

    // Assert
    let xiongtu = [(12772, 10529), (13791, 6798), (16542, 15486)];
    for (map, (ax, ay)) in ELING_MAPS.iter().zip(xiongtu) {
        let eling = overlay_npcs(&world, map, "恶灵");
        assert!((3..=5).contains(&eling.len()), "{map}: {}", eling.len());
        for npc in eling {
            assert_eq!(npc.template.respawn_secs, 60);
            assert!(npc.template.fixed_position);
            assert_eq!(npc.template.source_type, 0);
            assert_eq!((npc.home_x, npc.home_y), (npc.x, npc.y));
            let distance = f64::from(i32::from(npc.x) - ax).hypot(f64::from(i32::from(npc.y) - ay));
            assert!(distance <= 700.0, "{map} 恶灵 is {distance}px from 凶徒");
            assert!(world.data.passability.is_passable(map, npc.x, npc.y, false));
        }
    }
}

#[test]
fn killed_eling_respawns_at_its_home_after_sixty_seconds() {
    // Arrange: the source death path in combat.rs.
    let mut world = production_world(&["天台山"]);
    let passability = std::mem::replace(
        &mut world.data_mut().passability,
        crate::passability::PassabilityMap::new(),
    );
    let map = world.maps.get_mut("天台山").unwrap();
    let index = map
        .npcs
        .iter()
        .position(|npc| npc.provenance.origin == NpcSpawnOrigin::QuestTargetOverlay)
        .unwrap();
    let id = map.npcs[index].id.clone();
    let home = (map.npcs[index].home_x, map.npcs[index].home_y);
    {
        let npc = &mut map.npcs[index];
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = npc.template.respawn_secs;
    }
    let mut rng = rand::rngs::StdRng::seed_from_u64(3);
    map.process_source_npc_lifecycle(59, &passability, &mut rng);
    assert_eq!(map.find_npc(&id).unwrap().state, EntityState::Dead);

    // Act
    map.process_source_npc_lifecycle(1, &passability, &mut rng);

    // Assert
    let npc = map.find_npc(&id).expect("fixed spawn is never deleted");
    assert_eq!(npc.state, EntityState::Stand);
    assert_eq!(npc.hp, npc.template.life_max);
    assert_eq!((npc.x, npc.y), home);
}

#[test]
fn chuixiangmo_is_fixed_beside_the_yipaiyi_helper_coordinate() {
    // Arrange / Act
    let world = production_world(&["巫山秘道"]);

    // Assert: Task/主线任务/一拍一.txt AddPosNpc("锤象魔",8631,4598)
    let spawns = overlay_npcs(&world, "巫山秘道", "锤象魔");
    assert_eq!(spawns.len(), 4);
    assert!(spawns.iter().any(|npc| (npc.x, npc.y) == (9030, 4800)));
    for npc in spawns {
        let distance = f64::from(i32::from(npc.x) - 8631).hypot(f64::from(i32::from(npc.y) - 4598));
        assert!(
            distance <= 700.0,
            "锤象魔 is {distance}px from the helper point"
        );
        assert_eq!(npc.provenance.source_file, "Task/主线任务/一拍一.txt");
    }
}

#[test]
fn task_script_add_and_delete_npc_leave_the_fixed_spawns_alone() {
    // Arrange: 恶灵出怪.txt runs DeleteNpc("恶灵") then AddNpc("恶灵").
    let mut world = production_world(&["天台山"]);
    let before = named_count(&world, "天台山", "恶灵");
    let around = SourceSpawnLocation::AroundPlayer {
        map_id: "天台山".into(),
        x: 12772,
        y: 10529,
    };

    // Act
    world.publish_task_world_actions(vec![
        TaskWorldAction::DeleteNpcs {
            map_id: "天台山".into(),
            npc_name: "恶灵".into(),
        },
        TaskWorldAction::Spawn(SourceSpawnIntent {
            npc_name: "恶灵".into(),
            count: 1,
            location: around,
        }),
        TaskWorldAction::Spawn(SourceSpawnIntent {
            npc_name: "恶灵".into(),
            count: 1,
            location: SourceSpawnLocation::FixedMap {
                map_id: "天台山".into(),
                x: 12772,
                y: 10529,
            },
        }),
    ]);

    // Assert
    assert_eq!(before, 4);
    assert_eq!(named_count(&world, "天台山", "恶灵"), before);
    assert_eq!(overlay_npcs(&world, "天台山", "恶灵").len(), before);
}

#[test]
fn task_script_add_npc_of_an_unlisted_name_still_spawns_a_temporary_copy() {
    // Arrange
    let mut world = production_world(&["江陵府"]);
    let before = named_count(&world, "江陵府", "夜叉");

    // Act
    world.publish_task_world_actions(vec![TaskWorldAction::Spawn(SourceSpawnIntent {
        npc_name: "夜叉".into(),
        count: 1,
        location: SourceSpawnLocation::FixedMap {
            map_id: "江陵府".into(),
            x: 11825,
            y: 12724,
        },
    })]);

    // Assert
    assert_eq!(named_count(&world, "江陵府", "夜叉"), before + 1);
}

#[tokio::test]
async fn killing_a_fixed_spawn_completes_the_kill_count_step() {
    // Arrange: 一拍两散 step 7 waits for GetKillNum($锤象魔) >= 4.
    let mut world = production_world(&["巫山秘道"]);
    let (target_id, x, y) = {
        let map = world.maps.get_mut("巫山秘道").unwrap();
        let npc = map
            .npcs
            .iter_mut()
            .find(|npc| {
                npc.template.name == "锤象魔"
                    && npc.provenance.origin == NpcSpawnOrigin::QuestTargetOverlay
            })
            .unwrap();
        npc.hp = 1;
        (npc.id.clone(), npc.x, npc.y)
    };
    let mut player = PlayerState {
        name: "测试魔道".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "巫山秘道".into(),
            x: x.saturating_sub(40),
            y: y,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 10_000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 10_000,
            phys_atk: 30_000,
            accuracy: 100_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player
        .quests
        .task_state
        .source_kill_counts
        .insert("锤象魔".into(), 3);
    let world: SharedWorld = crate::world::share(world);

    // Act
    let mut result = None;
    for _ in 0..20 {
        // Each iteration is an independent first hit (no source wait).
        player.attack.basic_attack_cycle_started = None;
        player.attack.basic_attack_action_until = None;
        player.attack.basic_attack_deadline = None;
        result = crate::combat::process_attack(
            &target_id,
            &mut player,
            &world,
            xlqy3_shared::models::ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();
        if player.quests.task_state.source_kill_counts.get("锤象魔") == Some(&4) {
            break;
        }
    }

    // Assert
    assert!(result.is_some());
    assert_eq!(
        player.quests.task_state.source_kill_counts.get("锤象魔"),
        Some(&4)
    );
    let world = world.lease().await;
    let npc = world.maps["巫山秘道"]
        .find_npc(&target_id)
        .expect("a killed fixed spawn waits to respawn instead of being deleted");
    assert_eq!(npc.state, EntityState::Dead);
    assert_eq!(npc.relive_timer, 60);
}

#[test]
fn every_overlay_spawn_is_a_placement_in_its_typed_map_frame() {
    // Arrange: quest-log NPC links and the assistant 任务 page read the map
    // frame placements (`xlqy-map-compiler --enrich-quest-targets`).
    use xlqy3_shared::proto::wrapper::xlqy3::proto as p;
    let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
        return;
    };
    let overlay = QuestTargetSpawns::load(&data_dir()).expect("validate overlay");
    let catalogue = crate::map_transport::MapCatalogue::load(&assets).expect("load typed maps");

    for (map, spawns) in &overlay.by_map {
        // Act
        let bytes = catalogue.frame(map).expect("overlay map has a typed frame");
        let resource = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)
            .unwrap()
            .msg_as_s2c_map_resource()
            .unwrap();
        let placements: Vec<(String, i32, i32, p::MapNpcBehavior)> = resource
            .npc_placements()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row.name().unwrap().to_owned(),
                    row.x(),
                    row.y(),
                    row.behavior(),
                )
            })
            .collect();

        // Assert
        for spawn in spawns {
            assert!(
                placements.contains(&(
                    spawn.name.clone(),
                    i32::from(spawn.x),
                    i32::from(spawn.y),
                    p::MapNpcBehavior::ActiveEnemy
                )),
                "{map}: {} at ({},{}) missing from the map frame",
                spawn.name,
                spawn.x,
                spawn.y
            );
        }
    }
}
