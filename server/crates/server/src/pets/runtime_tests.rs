//! `GetPetValue` (GameMain.cpp:12626) projects the equipped pet item into the
//! embedded runtime `m_Pet` with its raw `m_PetLevel`.

use std::collections::HashMap;
use std::path::Path;

use xlqy3_shared::models::{EntityKind, EntityState, PlayerState, S2cMsg};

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
        map: MAP.into(),
        level: 120,
        x: 1_000,
        y: 1_000,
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

#[test]
fn a_pet_revived_behind_its_corpse_respawns_where_it_fell_at_full_life() {
    // Arrange: the equipped pet was killed at (1_200, 1_100); the carried
    // 宠物自动复活卷轴 already restored the item to full life.
    let mut world = pet_world();
    let mut pet = world.data.items.new_slot("雪刃虎", 1).expect("source pet");
    (pet.pet_level, pet.pet_faith, pet.pet_life) = (100, 220, 1);
    let mut player = PlayerState {
        name: "宠物主人".into(),
        map: MAP.into(),
        level: 120,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    player.inventory.equip[9] = Some(pet);
    world.sync_owned_pet(&player);
    {
        let corpse = world
            .maps
            .get_mut(MAP)
            .unwrap()
            .npcs
            .iter_mut()
            .find(|npc| npc.entity_kind == EntityKind::Pet)
            .unwrap();
        (corpse.x, corpse.y, corpse.hp) = (1_200, 1_100, 0);
        corpse.state = EntityState::Dead;
        corpse.owned_target_id = "npc/敌人".into();
    }
    let full = {
        let item = player.inventory.equip[9].as_mut().unwrap();
        let definition = world.data.items.definition(&item.name).unwrap();
        item.pet_life = crate::crafting::source_pet_life_max(
            item,
            definition,
            world.data.items.pet_mount_rules(),
        );
        item.pet_life
    };
    let mut events = world.maps[MAP].observe();

    // Act
    world.sync_owned_pet(&player);

    // Assert
    let pets: Vec<_> = world.maps[MAP]
        .npcs
        .iter()
        .filter(|npc| npc.entity_kind == EntityKind::Pet)
        .collect();
    assert_eq!(pets.len(), 1);
    let revived = pets[0];
    assert_eq!((revived.x, revived.y), (1_200, 1_100));
    assert_eq!(revived.state, EntityState::Stand);
    assert_eq!(revived.hp, full.min(revived.template.life_max));
    assert!(revived.hp > 0);
    assert!(revived.owned_target_id.is_empty());
    let first = events.try_recv().expect("despawn");
    let second = events.try_recv().expect("spawn");
    assert!(matches!(first, S2cMsg::NpcDespawned { ref id } if *id == revived.id));
    assert!(
        matches!(second, S2cMsg::NpcSpawned { ref npc } if npc.id == revived.id && npc.hp > 0)
    );
}
