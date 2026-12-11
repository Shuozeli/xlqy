//! `GetPetValue` (GameMain.cpp:12626) projects the equipped pet item into the
//! embedded runtime `m_Pet` with its raw `m_PetLevel`.

use std::collections::HashMap;
use std::path::Path;

use xlqy3_shared::models::{EntityKind, PlayerState};

use crate::world::{MapInstance, World};

const MAP: &str = "宠物等级图";

fn pet_world() -> World {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().pets = super::PetCatalogue::load(&data, &world.data.items).expect("pets");
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world
}

#[test]
fn runtime_pet_keeps_its_raw_level_when_faith_exceeds_150() {
    // Arrange: faith 220 lowers only the item's equip level (100 - 70).
    let mut world = pet_world();
    let mut pet = world.data.items.new_slot("雪刃虎", 1).expect("source pet");
    (pet.pet_level, pet.pet_faith, pet.pet_life) = (100, 220, 1);
    let mut player = PlayerState {
        name: "宠物主人".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 120,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.equip[9] = Some(pet);

    // Act
    let spawned = world.sync_owned_pet(&player);

    // Assert
    assert!(spawned);
    let runtime = world.maps[MAP]
        .npcs
        .iter()
        .find(|npc| npc.entity_kind == EntityKind::Pet)
        .expect("runtime pet");
    assert_eq!(runtime.template.level, 100);
}
