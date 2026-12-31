//! A 3.0 action must not undo what the world did to the same player.
//!
//! The session holds a copy of its player. Combat, the tick and other players
//! change the live one (`World::online`) at any time, so the copy may be old
//! when a 3.0 action starts. An action therefore runs on the live player.

use std::collections::HashMap;

use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::v3::codec::{V3ActionKind, V3EquipFilterWire};

use super::{v3::handle_v3_action, Out};
use crate::world::{SharedWorld, World};

const NAME: &str = "并发甲";
/// `item_money_repair_cost` of the half-worn 法器 below.
const REPAIR_COST: u64 = 3_000;

fn worn_weapon() -> ItemSlot {
    ItemSlot {
        name: "幽冥剑".into(),
        kind: 6,
        item_class: 1,
        wear: 50,
        wear_max: 100,
        quantity: 1,
        ..Default::default()
    }
}

fn hero() -> PlayerState {
    let mut player = PlayerState {
        name: NAME.into(),
        map: "杭州城".into(),
        gold: 200_000,
        ..Default::default()
    };
    player.inventory.equip[7] = Some(worn_weapon());
    player
}

async fn world_with(player: &PlayerState) -> SharedWorld {
    let shared = crate::world::share(World::new(
        HashMap::new(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    ));
    shared
        .lease()
        .await
        .online
        .insert(player.name.clone(), player.clone());
    shared
}

async fn repair_all(player: &mut PlayerState, world: &SharedWorld) {
    run(player, world, V3ActionKind::MaterialRepair, "all").await;
}

async fn run(player: &mut PlayerState, world: &SharedWorld, action: V3ActionKind, param: &str) {
    handle_v3_action(
        player,
        world,
        &mut Out::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        action,
        param.into(),
        0,
        0,
        0,
        0,
        V3EquipFilterWire::default(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn gold_earned_after_the_session_copy_was_taken_survives_a_repair() {
    // Arrange
    let mut session_copy = hero();
    let world = world_with(&session_copy).await;
    world.lease().await.online.get_mut(NAME).unwrap().gold += 50_000;

    // Act
    repair_all(&mut session_copy, &world).await;

    // Assert
    let live = world.lease().await.online[NAME].clone();
    assert_eq!(live.gold, 250_000 - REPAIR_COST);
    assert_eq!(live.inventory.equip[7].as_ref().unwrap().wear, 100);
    assert_eq!(session_copy.gold, live.gold);
}

#[tokio::test]
async fn an_item_handed_over_meanwhile_does_not_come_back_with_a_repair() {
    // Arrange
    let mut session_copy = hero();
    session_copy.inventory.bag[0] = Some(ItemSlot {
        name: "强化宝石".into(),
        quantity: 9,
        ..Default::default()
    });
    let world = world_with(&session_copy).await;
    world
        .lease()
        .await
        .online
        .get_mut(NAME)
        .unwrap()
        .inventory
        .bag[0] = None;

    // Act
    repair_all(&mut session_copy, &world).await;

    // Assert
    let live = world.lease().await.online[NAME].clone();
    assert!(live.inventory.bag[0].is_none(), "the traded item came back");
    assert_eq!(live.gold, 200_000 - REPAIR_COST);
}

#[tokio::test]
async fn a_refused_teleport_returns_the_fee_and_keeps_gold_earned_meanwhile() {
    // Arrange: this world has no maps, so every destination is refused.
    let mut session_copy = hero();
    let world = world_with(&session_copy).await;
    world.lease().await.online.get_mut(NAME).unwrap().gold += 50_000;

    // Act
    run(
        &mut session_copy,
        &world,
        V3ActionKind::SecretRealmTravel,
        "huayu_2f",
    )
    .await;

    // Assert
    let live = world.lease().await;
    assert_eq!(live.online[NAME].gold, 250_000);
    assert_eq!(live.online[NAME].map, "杭州城");
    assert_eq!(session_copy.gold, 250_000);
}

#[tokio::test]
async fn combat_rewards_and_repairs_at_the_same_time_lose_nothing() {
    // Arrange
    const ROUNDS: u64 = 400;
    let mut session_copy = hero();
    session_copy.gold = 10_000_000;
    let world = world_with(&session_copy).await;
    let rewards = {
        let world = world.clone();
        tokio::spawn(async move {
            for _ in 0..ROUNDS {
                world.lease().await.online.get_mut(NAME).unwrap().gold += 7;
                tokio::task::yield_now().await;
            }
        })
    };

    // Act
    for _ in 0..ROUNDS {
        world
            .lease()
            .await
            .online
            .get_mut(NAME)
            .unwrap()
            .inventory
            .equip[7]
            .as_mut()
            .unwrap()
            .wear = 50;
        repair_all(&mut session_copy, &world).await;
        tokio::task::yield_now().await;
    }
    rewards.await.unwrap();

    // Assert
    let live = world.lease().await.online[NAME].clone();
    assert_eq!(live.gold, 10_000_000 + ROUNDS * 7 - ROUNDS * REPAIR_COST);
}
