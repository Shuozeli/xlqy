use super::*;
use std::path::Path;
use xlqy3_shared::models::ItemSlot;

fn catalogue() -> ItemCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    ItemCatalogue::load(&data).expect("selected items")
}

fn source_pet(items: &ItemCatalogue) -> ItemSlot {
    let name = items
        .definitions()
        .find(|definition| definition.kind.source_id == PET_KIND)
        .expect("source pet")
        .name
        .clone();
    items.new_slot(&name, 1).expect("pet item")
}

fn scroll(items: &ItemCatalogue) -> ItemSlot {
    items.new_slot(FAITH_SCROLL, 1).expect("faith scroll")
}

#[test]
fn pet_death_costs_one_faith_without_a_carried_scroll() {
    // Arrange
    let items = catalogue();
    let mut player = PlayerState::default();
    let mut pet = source_pet(&items);
    pet.pet_faith = 60;
    player.inventory.equip[9] = Some(pet);

    // Act
    let changed = apply_death_faith_loss(&mut player, 20_000);

    // Assert
    assert!(changed);
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_faith, 59);
}

#[test]
fn carried_faith_scroll_waives_the_death_loss_and_is_not_consumed() {
    // Arrange
    let items = catalogue();
    let mut player = PlayerState::default();
    let mut pet = source_pet(&items);
    pet.pet_faith = 60;
    player.inventory.equip[9] = Some(pet);
    player.inventory.bag[3] = Some(scroll(&items));

    // Act
    let changed = apply_death_faith_loss(&mut player, 20_000);

    // Assert
    assert!(!changed);
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_faith, 60);
    assert_eq!(player.inventory.bag[3].as_ref().unwrap().quantity, 1);
}

#[test]
fn death_faith_loss_clamps_at_zero() {
    // Arrange
    let items = catalogue();
    let mut player = PlayerState::default();
    let mut pet = source_pet(&items);
    pet.pet_faith = 0;
    player.inventory.equip[9] = Some(pet);

    // Act
    let changed = apply_death_faith_loss(&mut player, 20_000);

    // Assert
    assert!(!changed);
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_faith, 0);
}

#[test]
fn merchant_relive_revives_every_affordable_dead_carried_pet() {
    // Arrange: level 3, quality 2, class 1 -> 3 * (1 + 2 + 5) = 24 gold;
    // the second, pricier pet is skipped without stopping the walk.
    let items = catalogue();
    let mut cheap = source_pet(&items);
    (
        cheap.pet_level,
        cheap.quality,
        cheap.item_class,
        cheap.pet_life,
    ) = (3, 2, 1, 0);
    let mut dear = cheap.clone();
    dear.pet_level = 100;
    let mut live = cheap.clone();
    live.pet_life = 5;
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(dear);
    player.inventory.bag[1] = Some(cheap);
    player.inventory.bag[2] = Some(live);

    // Act
    let outcome = relive_carried_pets(&mut player, Some(&items)).expect("relive");

    // Assert
    assert_eq!(outcome.gold_spent, 24);
    assert_eq!(outcome.messages, vec!["宠物已经复活"]);
    assert_eq!(player.wallet.gold, 6);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().pet_life, 0);
    let revived = player.inventory.bag[1].as_ref().unwrap();
    let definition = items.definition(&revived.name).unwrap();
    assert_eq!(
        revived.pet_life,
        crate::crafting::source_pet_life_max(
            revived,
            definition,
            Some(crate::pet_mount::test_rules_shared())
        )
    );
    assert_eq!(player.inventory.bag[2].as_ref().unwrap().pet_life, 5);
}

#[test]
fn merchant_tame_raises_each_carried_pet_once_and_stops_when_gold_runs_out() {
    // Arrange: faith 50 costs 100, faith 60 costs 1000.
    let items = catalogue();
    let mut low = source_pet(&items);
    low.pet_faith = 50;
    let mut high = low.clone();
    high.pet_faith = 60;
    let mut done = low.clone();
    done.pet_faith = 100;
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 150,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(done);
    player.inventory.bag[1] = Some(low);
    player.inventory.bag[2] = Some(high);

    // Act
    let outcome = tame_carried_pets(&mut player);

    // Assert
    assert_eq!(outcome.gold_spent, 100);
    assert_eq!(outcome.messages, vec!["金钱不足"]);
    assert_eq!(player.wallet.gold, 50);
    let faith: Vec<_> = (0..3)
        .map(|index| player.inventory.bag[index].as_ref().unwrap().pet_faith)
        .collect();
    assert_eq!(faith, vec![100, 51, 60]);
}

#[test]
fn pet_equip_requirement_follows_pet_level_and_faith_not_stars() {
    // Arrange: the requirement is the pet's own level discounted by faith
    // above 150; stars add nothing (XLQY2 rule, owner 2026-12-07; the
    // original SpcCanEquipItem added two levels per star).
    let items = catalogue();
    let mut pet = source_pet(&items);
    (pet.pet_level, pet.pet_faith, pet.enchant, pet.pet_life) = (40, 50, 0, 1);
    let player = PlayerState {
        progress: xlqy3_shared::models::PlayerProgress {
            level: 39,
            ..Default::default()
        },
        ..PlayerState::default()
    };

    // Act
    let too_strong = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);
    pet.pet_faith = 151;
    let discounted = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);
    pet.enchant = 1;
    let starred = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);

    // Assert
    assert_eq!(
        too_strong,
        Err(crate::equipment::EquipmentError("level-requirement"))
    );
    assert_eq!(discounted, Ok(()));
    assert_eq!(starred, Ok(()));
}

#[test]
fn pet_item_level_never_drops_below_one() {
    // Arrange
    let pet = ItemSlot {
        pet_level: 5,
        pet_faith: 220,
        ..ItemSlot::default()
    };

    // Act
    let level = crate::pets::source_item_level(&pet);

    // Assert
    assert_eq!(level, 1);
}
