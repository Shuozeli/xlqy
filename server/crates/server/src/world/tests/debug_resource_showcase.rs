use super::*;

#[test]
fn focused_resource_showcase_preserves_the_selected_source_index() {
    // Arrange
    let names = vec!["莲花".to_string(), "紫参".to_string(), "灵芝".to_string()];

    // Act
    let selected = World::debug_resource_showcase_selection(&names, 1, false).unwrap();

    // Assert
    assert_eq!(selected, vec![(1, "紫参".to_string())]);
}

#[test]
fn full_resource_showcase_keeps_the_complete_source_order() {
    // Arrange
    let names = vec!["莲花".to_string(), "紫参".to_string(), "灵芝".to_string()];

    // Act
    let selected = World::debug_resource_showcase_selection(&names, 2, true).unwrap();

    // Assert
    assert_eq!(
        selected,
        vec![
            (0, "莲花".to_string()),
            (1, "紫参".to_string()),
            (2, "灵芝".to_string()),
        ]
    );
}

#[test]
fn resource_showcase_rejects_an_unknown_source_index_before_mutation() {
    // Arrange
    let names = vec!["莲花".to_string()];

    // Act
    let result = World::debug_resource_showcase_selection(&names, 1, false);

    // Assert
    assert!(result.is_err());
}

#[test]
fn focused_resource_can_be_placed_at_the_authoritative_origin_for_scheduler_tests() {
    // Arrange: the continuous Assistant may already be roaming when the next
    // resource category replaces the previous fixture.
    let direction = 7;

    // Act
    let offset = World::debug_resource_showcase_focus_offset(direction, true).unwrap();

    // Assert: an origin fixture cannot accidentally land across a nearby wall
    // while the ordinary directional showcase remains a separate mode.
    assert_eq!(offset, (0, 0));
}

#[test]
fn resource_showcase_replacement_preserves_player_owned_actors() {
    // Arrange
    let kinds = [
        EntityKind::FriendlyNpc,
        EntityKind::TaskObject,
        EntityKind::Enemy,
        EntityKind::Pet,
        EntityKind::Summon,
    ];

    // Act
    let replaced = kinds.map(World::debug_resource_showcase_replaces);

    // Assert
    assert_eq!(replaced, [true, true, true, false, false]);
}

#[test]
fn resource_showcase_clear_removes_only_fixture_rows() {
    // Arrange
    let mut world = validation_world();
    let fixture = instance("莲花", "npc-spawn/debug-resource-showcase/gather/000");
    let ordinary = instance("新手指导员", "npc-spawn/test/guide");
    let mut pet = instance("雪刃虎", "owned-pet");
    pet.id = "entity/pet/测试者".into();
    pet.entity_kind = EntityKind::Pet;
    pet.owner_name = "测试者".into();
    let mut summon = instance("土魔", "owned-summon");
    summon.id = "entity/summon/测试者".into();
    summon.entity_kind = EntityKind::Summon;
    summon.owner_name = "测试者".into();
    let mut map = MapInstance::new("测试地图".into());
    map.npcs = vec![fixture, ordinary, pet, summon];
    world.maps.insert("测试地图".into(), map);

    // Act
    let outcome = world.clear_debug_resource_showcase("测试地图").unwrap();

    // Assert
    assert_eq!(outcome.maps, ["测试地图"]);
    assert_eq!(outcome.removed, 1);
    assert_eq!(outcome.spawned, 0);
    let ids = world.maps["测试地图"]
        .npcs
        .iter()
        .map(|npc| npc.id.as_str())
        .collect::<HashSet<_>>();
    assert!(!ids.contains("entity/npc-spawn/debug-resource-showcase/gather/000"));
    assert!(ids.contains("entity/npc-spawn/test/guide"));
    assert!(ids.contains("entity/pet/测试者"));
    assert!(ids.contains("entity/summon/测试者"));
}

#[test]
fn debug_source_restore_replaces_fixture_rows_and_preserves_owned_actors() {
    // Arrange
    let mut world = validation_world();
    let mut guide_template = template("新手指导员");
    guide_template.template_id = "npc-template/test/guide".into();
    guide_template.entity_kind = EntityKind::FriendlyNpc;
    guide_template.interaction = EntityInteraction::Talk;
    guide_template.chr_file = "/char/test/guide.chr".into();
    world
        .data_mut()
        .npc_templates
        .insert(guide_template.template_id.clone(), guide_template.into());
    world.data_mut().source_map_npcs.fixed.insert(
        "测试地图".into(),
        vec![SpawnEntry {
            template_id: "npc-template/test/guide".into(),
            spawn_id: "npc-spawn/test/guide".into(),
            entity_kind: EntityKind::FriendlyNpc,
            chr_file: "/char/test/guide.chr".into(),
            direction: 6,
            interaction: EntityInteraction::Talk,
            source_action: 0,
            anchor_x: 0,
            anchor_y: 0,
            has_anchor: false,
            home_x: 160,
            home_y: 80,
            source_file: "test/guide.npc".into(),
            source_section: 1,
            name: "新手指导员".into(),
            x: 160,
            y: 80,
            map_name: "测试地图".into(),
        }],
    );
    let mut fixture = instance("莲花", "npc-spawn/debug-resource-showcase/gather/000");
    fixture.entity_kind = EntityKind::FriendlyNpc;
    fixture.interaction = EntityInteraction::Gather;
    let mut pet = instance("雪刃虎", "owned-pet");
    pet.id = "entity/pet/测试者".into();
    pet.entity_kind = EntityKind::Pet;
    pet.owner_name = "测试者".into();
    let mut map = MapInstance::new("测试地图".into());
    map.npcs = vec![fixture, pet];
    world.maps.insert("测试地图".into(), map);

    // Act
    let outcome = world.restore_debug_source_map("测试地图").unwrap();

    // Assert
    assert_eq!(outcome.maps, ["测试地图"]);
    assert_eq!(outcome.removed, 1);
    assert_eq!(outcome.spawned, 1);
    let npcs = &world.maps["测试地图"].npcs;
    assert_eq!(npcs.len(), 2);
    assert!(npcs.iter().any(|npc| npc.id == "entity/pet/测试者"));
    assert!(npcs.iter().any(|npc| {
        npc.spawn_id == "npc-spawn/test/guide"
            && npc.template.name == "新手指导员"
            && npc.interaction == EntityInteraction::Talk
            && (npc.x, npc.y) == (160, 80)
    }));
    assert!(!npcs.iter().any(|npc| npc
        .spawn_id
        .starts_with("npc-spawn/debug-resource-showcase/")));
}
