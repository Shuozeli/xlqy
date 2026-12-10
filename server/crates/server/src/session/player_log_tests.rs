//! 日志 hooks inside session transactions: kill rewards, shops and the
//! committed item-receipt drain.

use super::*;
use crate::{passability::PassabilityMap, world::World};
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogKind};

fn shared_world() -> SharedWorld {
    crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ))
}

fn reward(kill_credit: bool) -> crate::world::CombatReward {
    crate::world::CombatReward {
        target_player: "猎手".into(),
        map_id: "杭州城".into(),
        npc_name: "野猪".into(),
        pet_exp_calls: Vec::new(),
        exp: 25,
        numen: 0,
        favor: 0,
        honor: 0,
        kill_credit,
        fetch_on_kill: false,
        script_operations: Vec::new(),
        script_messages: Vec::new(),
        message: String::new(),
    }
}

fn hunter() -> PlayerState {
    PlayerState {
        name: "猎手".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 5,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn kill_reward_logs_the_monster_and_its_experience() {
    // Arrange
    let world = shared_world();
    let mut player = hunter();
    let mut revision = 0;

    // Act
    advance_combat_reward("acct", &mut revision, &mut player, &world, "", reward(true))
        .await
        .expect("reward");

    // Assert
    let entry = player.event_log.entries().next().expect("kill entry");
    assert_eq!(entry.kind, PlayerLogKind::Kill);
    assert_eq!(entry.cat, PlayerLogCategory::Combat);
    assert_eq!(entry.place, "杭州城");
    assert_eq!(entry.text(), "击败了野猪，经验+25");
}

#[tokio::test]
async fn shared_experience_without_kill_credit_is_not_a_kill() {
    // Arrange
    let world = shared_world();
    let mut player = hunter();
    let mut revision = 0;

    // Act
    advance_combat_reward(
        "acct",
        &mut revision,
        &mut player,
        &world,
        "",
        reward(false),
    )
    .await
    .expect("reward");

    // Assert
    assert!(player.event_log.is_empty());
}

#[test]
fn shop_purchase_logs_price_and_covers_its_item_receipt() {
    // Arrange
    let mut player = hunter();
    crate::inventory::record_source_item_receipt(&mut player.inventory, "金创药", 5);
    let transaction = crate::shop::ShopTransaction {
        shop_id: "药店".into(),
        item_name: "金创药".into(),
        quantity: 5,
        currency: ShopCurrency::Gold,
        unit_price: 20,
        total_price: 100,
        gold: 900,
        store_gold: 0,
        item_gold: 0,
    };

    // Act
    record_shop_log(&mut player, &transaction, true);
    crate::player_log::log_pending_receipts(&mut player);

    // Assert
    let texts: Vec<_> = player
        .event_log
        .entries()
        .map(|entry| entry.text())
        .collect();
    assert_eq!(texts, ["购买了金创药×5，花费100金钱"]);
    assert_eq!(player.event_log.entries().next().unwrap().gold_delta, -100);
}

#[test]
fn committed_receipt_drain_logs_rewards_without_a_running_assistant() {
    // Arrange
    let mut player = hunter();
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    crate::inventory::record_source_item_receipt(&mut player.inventory, "任务奖励", 2);

    // Act
    let _ = assistant_statistics::drain_receipts(&mut player, &mut world);

    // Assert
    let texts: Vec<_> = player
        .event_log
        .entries()
        .map(|entry| entry.text())
        .collect();
    assert_eq!(texts, ["获得了任务奖励×2"]);
    assert!(player.inventory.source_item_receipts.is_empty());
}
