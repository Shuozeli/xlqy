//! Repairs cost 钱; a worn-down item spends its tier's 修器包 instead.

use super::*;
use xlqy3_shared::models::ItemSlot;

const KIT: &str = "钨金修器包";
const WEAPON: usize = 7;
const ARMOUR: usize = 5;

/// A 宝器 with `wear` of 100 durability left.
fn treasure(wear: i32) -> ItemSlot {
    ItemSlot {
        name: "试修剑".into(),
        kind: 6,
        item_class: 2,
        wear,
        wear_max: 100,
        quantity: 1,
        ..ItemSlot::default()
    }
}

fn hero(gold: u64) -> PlayerState {
    PlayerState {
        name: "修器人".into(),
        gold,
        ..PlayerState::default()
    }
}

fn give_kits(player: &mut PlayerState, count: u64) {
    player.inventory.bag[0] = Some(ItemSlot {
        name: KIT.into(),
        kind: 10,
        quantity: count as u16,
        ..ItemSlot::default()
    });
}

fn kits_left(player: &PlayerState) -> u64 {
    world_bag::count_bag_item(&player.inventory, KIT)
}

#[test]
fn a_worn_down_item_spends_a_kit_and_no_money() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut player = hero(0);
    player.inventory.equip[WEAPON] = Some(treasure(50));
    give_kits(&mut player, 2);

    // Act
    let said = service.money_repair_equipped_and_bag(&mut player, None);

    // Assert
    assert_eq!(said.unwrap(), "已修理 1 件装备，消耗 0 钱、1 个修器包");
    assert_eq!(player.inventory.equip[WEAPON].as_ref().unwrap().wear, 100);
    assert_eq!(kits_left(&player), 1);
}

#[test]
fn a_kit_bought_from_a_stall_is_used_too() {
    // Arrange: a traded kit lies in the ordinary bag.
    let mut service = V3RuntimeService::without_storage();
    let mut player = hero(0);
    player.inventory.equip[WEAPON] = Some(treasure(0));
    give_kits(&mut player, 1);

    // Act
    let said = service.money_repair_equipped_and_bag(&mut player, None);

    // Assert
    assert!(said.is_ok(), "{said:?}");
    assert_eq!(kits_left(&player), 0);
    assert!(player.inventory.bag[0].is_none());
}

#[test]
fn a_scratched_item_costs_money_and_keeps_the_kit() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut player = hero(100_000);
    player.inventory.equip[WEAPON] = Some(treasure(51));
    give_kits(&mut player, 1);

    // Act
    service
        .money_repair_equipped_and_bag(&mut player, None)
        .unwrap();

    // Assert
    assert!(player.gold < 100_000);
    assert_eq!(kits_left(&player), 1);
}

#[test]
fn a_repair_the_player_cannot_pay_spends_nothing() {
    // Arrange: one kit, two worn-down items, no money for the second.
    let mut service = V3RuntimeService::without_storage();
    let mut player = hero(0);
    player.inventory.equip[WEAPON] = Some(treasure(10));
    player.inventory.equip[ARMOUR] = Some(treasure(10));
    give_kits(&mut player, 1);

    // Act
    let said = service.money_repair_equipped_and_bag(&mut player, None);

    // Assert
    assert!(said.is_err());
    assert_eq!(player.inventory.equip[WEAPON].as_ref().unwrap().wear, 10);
    assert_eq!(kits_left(&player), 1);
}
