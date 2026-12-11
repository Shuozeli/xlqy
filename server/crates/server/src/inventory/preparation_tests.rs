//! Source `KmEquip::UseItem` 符 preparation gate (Equip.cpp:653-666).

use std::path::Path;

use xlqy3_shared::models::{EntityState, ItemContainer, PlayerState};

use super::{use_item, InventoryError};
use crate::items::ItemCatalogue;

fn catalogue() -> ItemCatalogue {
    ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
        .expect("source items")
}

fn player_with_talisman(catalogue: &ItemCatalogue, state: EntityState) -> PlayerState {
    let mut player = PlayerState::default();
    player.actor.entity_state = state;
    player.inventory.bag[0] = Some(catalogue.new_slot("土地符", 1).unwrap());
    player
}

#[test]
fn talisman_preparation_is_rejected_while_sitting() {
    // Arrange
    let catalogue = catalogue();
    let mut player = player_with_talisman(&catalogue, EntityState::Sit);

    // Act
    let outcome = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000);

    // Assert
    assert_eq!(outcome, Err(InventoryError("item-use-requires-stand")));
    assert!(player.inventory.bag[0].is_some());
    assert!(player.pending.pending_item_use.is_none());
}

#[test]
fn talisman_preparation_is_rejected_while_running() {
    // Arrange
    let catalogue = catalogue();
    let mut player = player_with_talisman(&catalogue, EntityState::Run);

    // Act
    let outcome = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000);

    // Assert
    assert_eq!(outcome, Err(InventoryError("item-use-requires-stand")));
}

#[test]
fn standing_talisman_use_requests_the_four_second_preparation() {
    // Arrange
    let catalogue = catalogue();
    let mut player = player_with_talisman(&catalogue, EntityState::Stand);

    // Act
    let intent = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000)
        .expect("standing talisman use")
        .script
        .expect("script intent");

    // Assert
    assert_eq!(intent.delay_ticks, 4);
}

#[test]
fn immediate_task_items_do_not_require_standing() {
    // Arrange
    let catalogue = catalogue();
    let mut player = PlayerState::default();
    player.actor.entity_state = EntityState::Sit;
    player.inventory.bag[0] = Some(catalogue.new_slot("优质树苗", 1).unwrap());

    // Act
    let intent = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000)
        .expect("immediate task item")
        .script
        .expect("script intent");

    // Assert
    assert_eq!(intent.delay_ticks, 0);
}
