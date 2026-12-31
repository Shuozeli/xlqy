use super::*;
use xlqy3_shared::player_log::PlayerLogKind;

/// 暗龙冠 in the worn slot 0 at `star`, with the gems for several tries.
fn world_and_player(star: u8) -> (World, PlayerState) {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = crate::pet_mount::trials_tests::world();
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting");
    let mut player = PlayerState {
        name: "冲星测试者".into(),
        gold: 1_000_000,
        numen: 1_000_000,
        ..PlayerState::default()
    };
    let mut worn = items.new_slot("暗龙冠", 1).expect("equipment");
    // The best grade: the others stop at 3, 5 and 7 stars.
    worn.item_class = 4;
    worn.enchant = star;
    player.inventory.equip[0] = Some(worn);
    player.inventory.bag[0] = Some(items.new_slot("强化宝石", 20).expect("gems"));
    world.data_mut().items = items;
    world.data_mut().crafting = crafting;
    (world, player)
}

fn gems(player: &PlayerState) -> u16 {
    player.inventory.bag[0].as_ref().map_or(0, |gems| gems.quantity)
}

fn star(player: &PlayerState) -> u8 {
    player.inventory.equip[0].as_ref().expect("worn").enchant
}

#[test]
fn an_order_for_another_star_changes_nothing() {
    // Arrange
    let (mut world, mut player) = world_and_player(7);

    // Act: sent while the piece still had six stars.
    let outcome = handle(&mut player, &mut world, "enhance:equip:0:6:暗龙冠", 20_000);

    // Assert
    assert!(!outcome.granted);
    assert_eq!((star(&player), gems(&player)), (7, 20));
}

#[test]
fn an_order_for_another_piece_changes_nothing() {
    // Arrange
    let (mut world, mut player) = world_and_player(7);

    // Act
    let outcome = handle(&mut player, &mut world, "enhance:equip:0:7:玄铁剑", 20_000);

    // Assert
    assert!(!outcome.granted);
    assert_eq!((star(&player), gems(&player)), (7, 20));
}

#[test]
fn an_order_for_the_piece_as_it_is_enhances_and_is_logged() {
    // Arrange
    let (mut world, mut player) = world_and_player(3);

    // Act
    handle(&mut player, &mut world, "enhance:equip:0:3:暗龙冠", 20_000);

    // Assert
    assert!(gems(&player) < 20);
    let entry = player.event_log.entries().last().expect("logged");
    assert!(matches!(
        entry.kind,
        PlayerLogKind::UpgradeSucceeded | PlayerLogKind::UpgradeFailed
    ));
    assert_eq!((entry.before, entry.after), (3, i32::from(star(&player))));
}

#[test]
fn an_older_client_that_names_only_the_place_still_enhances() {
    // Arrange
    let (mut world, mut player) = world_and_player(3);

    // Act
    handle(&mut player, &mut world, "enhance:equip:0", 20_000);

    // Assert
    assert!(gems(&player) < 20);
}

/// The assistant tells the player to do this when the pet is dead.
#[test]
fn a_dead_pet_in_its_place_is_revived_by_the_workshop() {
    // Arrange
    let (mut world, mut player) = world_and_player(0);
    let mut pet = world.data.items.new_slot("雪刃虎", 1).expect("pet");
    pet.pet_life = 0;
    player.inventory.equip[9] = Some(pet);
    let dead_before = crate::pets::services::equipped_pet_is_dead(&player);

    // Act
    let outcome = handle(&mut player, &mut world, "pet_revive:equip:9", 20_000);

    // Assert
    assert!(dead_before && outcome.granted);
    assert!(!crate::pets::services::equipped_pet_is_dead(&player));
}
