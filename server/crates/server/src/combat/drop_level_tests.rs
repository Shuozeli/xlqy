//! What a monster of the original game leaves on a map with a highest level.
#![cfg(test)]

use super::*;

/// Clothes for level 60, and what stands for them up to level 48.
const HIGH: &str = "武圣战甲";
const KILLER: &str = "猎手";

/// The piece twice, from the monster's own table and for a task, and
/// something else; all of it certain.
fn drops() -> crate::loot::SourceDropCatalogue {
    let json = format!(
        r#"{{"schema_version":1,"drop_sections":[{{"name":"首领","rows":[
            {{"item_name":"{HIGH}","denominator":1}},
            {{"item_name":"妖骨","denominator":1}}]}}],
          "task_sections":[{{"name":"首领","rows":[
            {{"task_name":"测试任务","item_name":"{HIGH}","denominator":1}}]}}],
          "task_completion":[{{"task_name":"测试任务","completion":10}}]}}"#
    );
    crate::loot::SourceDropCatalogue::from_json(&json).expect("a drop table")
}

/// The names on the ground after the monster died on this map.
async fn left_on(map: &str) -> Vec<String> {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("the items");
    let lines = crate::equipment_lines::EquipmentLineCatalogue::load(&data, &items).unwrap();
    let gear = crate::v3_service::GearTable::new(&items, &lines);
    world.v3 = crate::v3_service::V3RuntimeService::without_storage().with_gear(gear);
    world.data_mut().items = items;
    world.source_drops = drops();
    world
        .maps
        .insert(map.into(), crate::world::MapInstance::new(map.into()));
    let world = crate::world::share(world);
    let publication = AttackPublication {
        map_id: map.into(),
        target_id: "npc/boss".into(),
        public_events: Vec::new(),
        remote_rewards: Vec::new(),
        deferred_drop_rolls: vec![DeferredDropRoll {
            drop_section: "首领".into(),
            npc_name: "首领".into(),
            min_drop_count: 5,
            max_drop_count: 5,
            npc_class: 0,
            contributor: KILLER.into(),
            task_vars: HashMap::from([("task_测试任务".to_string(), 1)]),
        }],
        drop_x: 1_000,
        drop_y: 1_000,
        rollback_npc: None,
        source_script_before: None,
        source_world_messages: Vec::new(),
        source_spawns: Vec::new(),
        source_logs: Vec::new(),
        source_runtime_errors: Vec::new(),
    };
    publication.publish(&world).await;
    let world = world.lease().await;
    let ground = world.maps[map].floor_items.iter();
    let mut names: Vec<String> = ground.map(|floor| floor.item.name.clone()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn on_a_map_without_a_limit_the_piece_of_the_table_falls() {
    // Act
    let left = left_on("桐柏山").await;

    // Assert
    assert_eq!(left, ["妖骨", HIGH, HIGH]);
}

#[tokio::test]
async fn a_piece_above_the_limit_falls_as_the_one_below_but_not_for_a_task() {
    // Act
    let left = left_on("泰山").await;

    // Assert
    let items = crate::pet_mount::test_items();
    let levels = left.iter().map(|name| items.definition(name).unwrap());
    let mut levels: Vec<i32> = levels.map(|item| item.requirements.level).collect();
    levels.sort_unstable();
    assert_eq!(levels, [0, 40, 60], "{left:?}");
}
