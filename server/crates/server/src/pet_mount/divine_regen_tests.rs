//! 神兽自动回血: a fixed heal per second for a summoned live class-4 pet,
//! clamped to its maximum, never reviving, independent of combat, ordered
//! after committed hits, and published to the HUD as `NpcChanged`.
#![cfg(test)]

use std::collections::HashMap;
use std::path::Path;

use xlqy3_shared::models::{EntityKind, EntityState, ItemSlot, PlayerState, S2cMsg};

use super::divine_regen::{
    heal, is_divine, shows_in_bag, tick_player, DIVINE_PET_REGEN_PER_SECOND,
    INVENTORY_REFRESH_SECONDS,
};
use super::{test_items, PET_SLOT};
use crate::equipment_progression::classes::{ARTIFACT_CLASS, IMMORTAL_CLASS};
use crate::world::{MapInstance, World};

const MAP: &str = "神兽回血图";
const OWNER: &str = "神兽主人";

/// The starter 雪刃虎 as `GiveTaskItem("雪刃虎",4,4,…)` creates it.
fn snow_tiger(item_class: i32) -> ItemSlot {
    let mut pet = test_items().new_slot("雪刃虎", 1).expect("pet");
    pet.pet_level = 80;
    pet.item_class = item_class;
    pet.quality = 4;
    pet
}

fn life_max(pet: &ItemSlot) -> i32 {
    super::spring::pet_life_max(pet, test_items()).expect("pet life max")
}

fn owner_with(pet: ItemSlot) -> PlayerState {
    let mut player = PlayerState {
        name: OWNER.into(),
        map: MAP.into(),
        level: 120,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    player.inventory.equip[PET_SLOT] = Some(pet);
    player
}

fn equipped(player: &PlayerState) -> &ItemSlot {
    player.inventory.equip[PET_SLOT].as_ref().unwrap()
}

/// A world whose map holds `player`'s summoned runtime pet.
fn summoned_world(player: &PlayerState) -> World {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().pets =
        crate::pets::PetCatalogue::load(&data, &world.data.items).expect("pets");
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    assert!(world.sync_owned_pet(player), "pet summoned");
    world
}

fn runtime_pet_hp(world: &World) -> i32 {
    world.maps[MAP]
        .npcs
        .iter()
        .find(|npc| npc.entity_kind == EntityKind::Pet && npc.owner_name == OWNER)
        .expect("runtime pet")
        .hp
}

#[test]
fn the_starter_snow_tiger_is_a_divine_beast_and_lower_classes_are_not() {
    // Arrange
    let divine = snow_tiger(ARTIFACT_CLASS);
    let immortal = snow_tiger(IMMORTAL_CLASS);

    // Act
    let classes = (is_divine(&divine), is_divine(&immortal));

    // Assert
    assert_eq!(classes, (true, false));
}

#[test]
fn a_summoned_divine_beast_at_half_life_gains_the_fixed_amount_per_second_up_to_max() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    let max = life_max(&pet);
    pet.pet_life = max / 2;
    let mut player = owner_with(pet);
    let start = max / 2;

    // Act
    let mut lives = Vec::new();
    for _ in 0..=(max / DIVINE_PET_REGEN_PER_SECOND + 1) {
        tick_player(&mut player, test_items(), true);
        lives.push(equipped(&player).pet_life);
    }

    // Assert
    assert_eq!(lives[0], start + DIVINE_PET_REGEN_PER_SECOND);
    assert_eq!(lives[1], (start + 2 * DIVINE_PET_REGEN_PER_SECOND).min(max));
    assert!(lives.windows(2).all(|pair| pair[1] >= pair[0]));
    assert_eq!(*lives.last().unwrap(), max, "regen stops exactly at max");
}

#[test]
fn a_heal_is_clamped_to_maximum_life() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 10_000 - DIVINE_PET_REGEN_PER_SECOND / 2;

    // Act
    let healed = heal(&mut pet, 10_000, 1);

    // Assert
    assert!(healed);
    assert_eq!(pet.pet_life, 10_000);
}

#[test]
fn a_full_divine_beast_reports_no_change() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = life_max(&pet);
    let mut player = owner_with(pet);

    // Act
    let changed = tick_player(&mut player, test_items(), true);

    // Assert
    assert_eq!(changed, None);
}

#[test]
fn a_non_divine_pet_does_not_regenerate() {
    // Arrange
    let mut pet = snow_tiger(IMMORTAL_CLASS);
    pet.pet_life = 100;
    let mut player = owner_with(pet);

    // Act
    let changed = tick_player(&mut player, test_items(), true);

    // Assert
    assert_eq!(changed, None);
    assert_eq!(equipped(&player).pet_life, 100);
}

#[test]
fn a_dead_divine_beast_is_not_revived() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 0;
    let mut player = owner_with(pet);

    // Act
    let changed = tick_player(&mut player, test_items(), true);

    // Assert
    assert_eq!(changed, None);
    assert_eq!(equipped(&player).pet_life, 0);
}

#[test]
fn an_unsummoned_divine_beast_does_not_regenerate() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 100;
    let mut player = owner_with(pet);

    // Act
    let changed = tick_player(&mut player, test_items(), false);

    // Assert
    assert_eq!(changed, None);
    assert_eq!(equipped(&player).pet_life, 100);
}

#[test]
fn a_divine_beast_in_combat_still_regenerates_and_keeps_its_target() {
    // Arrange: the summoned pet is mid-attack on an enemy.
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 500;
    let mut player = owner_with(pet);
    let mut world = summoned_world(&player);
    {
        let runtime = world
            .maps
            .get_mut(MAP)
            .unwrap()
            .npcs
            .iter_mut()
            .next()
            .unwrap();
        runtime.state = EntityState::Attack;
        runtime.owned_target_id = "entity/npc/敌人".into();
    }
    let (before, after) = tick_player(&mut player, test_items(), true).expect("regen");

    // Act
    let applied = world
        .maps
        .get_mut(MAP)
        .unwrap()
        .set_owned_pet_life(OWNER, before, after);

    // Assert
    assert!(applied);
    let runtime = &world.maps[MAP].npcs[0];
    assert_eq!(runtime.hp, 500 + DIVINE_PET_REGEN_PER_SECOND);
    assert_eq!(runtime.state, EntityState::Attack);
    assert_eq!(runtime.owned_target_id, "entity/npc/敌人");
}

#[test]
fn regen_in_the_same_second_heals_from_the_life_left_after_a_committed_hit() {
    // Arrange: a hit committed 300 damage to both the item and the runtime
    // pet before this second's regen.
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 1_000;
    let mut player = owner_with(pet);
    let mut world = summoned_world(&player);
    player.inventory.equip[PET_SLOT].as_mut().unwrap().pet_life = 700;
    world.maps.get_mut(MAP).unwrap().npcs[0].hp = 700;
    let (before, after) = tick_player(&mut player, test_items(), true).expect("regen");

    // Act
    world
        .maps
        .get_mut(MAP)
        .unwrap()
        .set_owned_pet_life(OWNER, before, after);

    // Assert
    assert_eq!((before, after), (700, 700 + DIVINE_PET_REGEN_PER_SECOND));
    assert_eq!(runtime_pet_hp(&world), 700 + DIVINE_PET_REGEN_PER_SECOND);
}

#[test]
fn a_lethal_hit_in_the_same_second_leaves_the_pet_dead() {
    // Arrange: the hit took the last life before regen ran.
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 150;
    let mut player = owner_with(pet);
    player.inventory.equip[PET_SLOT].as_mut().unwrap().pet_life = 0;

    // Act
    let changed = tick_player(&mut player, test_items(), true);

    // Assert
    assert_eq!(changed, None);
    assert_eq!(equipped(&player).pet_life, 0);
}

#[test]
fn a_stale_regen_does_not_overwrite_a_runtime_life_that_moved() {
    // Arrange: the runtime pet took a hit after the regen read its life.
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 1_000;
    let player = owner_with(pet);
    let mut world = summoned_world(&player);
    world.maps.get_mut(MAP).unwrap().npcs[0].hp = 600;

    // Act
    let applied = world.maps.get_mut(MAP).unwrap().set_owned_pet_life(
        OWNER,
        1_000,
        1_000 + DIVINE_PET_REGEN_PER_SECOND,
    );

    // Assert
    assert!(!applied);
    assert_eq!(runtime_pet_hp(&world), 600);
}

#[test]
fn the_hud_receives_the_regenerated_life_as_npc_changed() {
    // Arrange
    let mut pet = snow_tiger(ARTIFACT_CLASS);
    pet.pet_life = 1_000;
    let mut player = owner_with(pet);
    let mut world = summoned_world(&player);
    let max = life_max(equipped(&player));
    let mut events = world.maps[MAP].observe();
    let (before, after) = tick_player(&mut player, test_items(), true).expect("regen");

    // Act
    world
        .maps
        .get_mut(MAP)
        .unwrap()
        .set_owned_pet_life(OWNER, before, after);

    // Assert
    let S2cMsg::NpcChanged { npc } = events.try_recv().expect("pet life broadcast") else {
        panic!("expected NpcChanged");
    };
    assert_eq!(npc.entity_kind, EntityKind::Pet);
    assert_eq!(npc.hp, 1_000 + DIVINE_PET_REGEN_PER_SECOND);
    assert_eq!(npc.hp_max, max);
}

/// Prints the max life of typical 神兽 at their usual levels (run with
/// `--nocapture`); asserts only that each is positive.
#[test]
fn typical_divine_beast_max_life() {
    // Arrange
    let cases: [(&str, u8); 4] = [
        ("雪刃虎", 1),
        ("雪刃虎", 60),
        ("雪刃虎", 80),
        ("雪刃虎", 160),
    ];

    // Act
    let lives: Vec<(String, u8, i32)> = cases
        .iter()
        .filter_map(|(name, level)| {
            let mut pet = test_items().new_slot(name, 1).ok()?;
            pet.pet_level = *level;
            pet.item_class = ARTIFACT_CLASS;
            pet.quality = 4;
            Some(((*name).to_string(), *level, life_max(&pet)))
        })
        .collect();

    let starter = crate::starter_pack::open::starter_pet(test_items()).expect("starter pet");
    let starter_max = life_max(&starter);

    // Assert
    assert!(is_divine(&starter), "the starter 雪刃虎 is a 神兽");
    assert_eq!(starter.pet_life, starter_max, "the starter pet starts full");
    println!(
        "starter 雪刃虎 L{} {}星: max {starter_max}, full heal {}s",
        starter.pet_level,
        starter.enchant,
        (starter_max + DIVINE_PET_REGEN_PER_SECOND - 1) / DIVINE_PET_REGEN_PER_SECOND
    );
    for (name, level, life) in &lives {
        println!(
            "{name} L{level}: max {life}, full heal {}s",
            (life + DIVINE_PET_REGEN_PER_SECOND - 1) / DIVINE_PET_REGEN_PER_SECOND
        );
        assert!(*life > 0);
    }
}

#[test]
fn the_bag_is_sent_every_few_seconds_and_when_the_pet_is_full() {
    // Arrange
    let mut hurt = snow_tiger(ARTIFACT_CLASS);
    let max = life_max(&hurt);
    hurt.pet_life = 1;
    let mut full = hurt.clone();
    full.pet_life = max;
    let mut hurt = owner_with(hurt);
    let mut full = owner_with(full);

    // Act
    let sent = |player: &mut PlayerState| {
        (1..=2 * INVENTORY_REFRESH_SECONDS)
            .filter(|second| {
                player.online_time_secs = *second;
                shows_in_bag(player, test_items())
            })
            .count()
    };
    let (while_hurt, when_full) = (sent(&mut hurt), sent(&mut full));

    // Assert
    assert_eq!(while_hurt, 2);
    assert_eq!(when_full, 2 * INVENTORY_REFRESH_SECONDS as usize);
}
