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
fn summon_all_14_v3_mythic_pets_from_infinite_vault_with_drawable_sprites() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let _ = crate::v3_config::init_global(data.join("v3"));
    let mut world = pet_world();
    let now_ms = 1_800_000_000_000u64;
    let mut player = PlayerState {
        name: "万兽宗师".into(),
        map: MAP.into(),
        level: 95,
        x: 1_200,
        y: 1_200,
        ..PlayerState::default()
    };
    world.v3.lock().ensure_player_record(&player);

    let all_14 = [
        "红斗篷",
        "极品红斗篷",
        "冬之仙子",
        "启娴仙子",
        "雪刃虎",
        "齐天大圣",
        "金猪",
        "高乐",
        "极品高乐",
        "冬之幻灵",
        "启娴幻灵",
        "噬炎鸟",
        "冥光狼",
        "从从",
    ];
    let mut pet_uids = Vec::new();
    for pet_name in all_14 {
        let uid = world
            .v3
            .lock()
            .players
            .get_mut(&player.name)
            .unwrap()
            .bag
            .add_item(pet_name, 8, 1, false, 0, 0, vec![]);
        pet_uids.push((pet_name, uid));
    }

    for (idx, (pet_name, uid)) in pet_uids.iter().enumerate() {
        let items = std::sync::Arc::clone(&world.data);
        let (st, changed) =
            world
                .v3
                .lock()
                .handle_summon_v3_pet(&mut player, &items.items, now_ms, *uid, "");
        assert!(st.ok && changed, "summoning {pet_name} failed: {}", st.message);
        assert!(
            st.message.contains("已召唤") && st.message.contains(pet_name),
            "msg={}",
            st.message
        );
        assert_eq!(
            player.inventory.equip[9].as_ref().map(|p| p.name.as_str()),
            Some(*pet_name)
        );
        assert!(
            world.sync_owned_pet(&player),
            "sync_owned_pet must spawn live entity for {pet_name}"
        );
        let live_pet = world.maps[MAP]
            .npcs
            .iter()
            .find(|npc| npc.entity_kind == EntityKind::Pet)
            .expect("live pet on map");
        assert_eq!(live_pet.template.name, *pet_name);
        assert!(
            !live_pet.template.chr_file.eq_ignore_ascii_case("/char/动物/105.chr"),
            "{pet_name} must use a drawable chr_file, got {}",
            live_pet.template.chr_file
        );
        if idx > 0 {
            let prev_name = all_14[idx - 1];
            assert!(
                world
                    .v3
                    .lock()
                    .players
                    .get(&player.name)
                    .unwrap()
                    .bag
                    .count_item(prev_name)
                    >= 1,
                "previous pet {prev_name} must swap back to ∞ 无限仓库"
            );
        }
    }
}
