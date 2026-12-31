//! SHOP-01 / WORLD-01 / SHOP-04 / SHOP-05: the source client's RecvSpcGold
//! family and the shop, trade and stall refusals become 【系】 system lines.
use xlqy_core::{ShopResult, TradeSnap, VendingCommand, VendingResult, WorldSnapshot};
use xlqy_wire::{apply_s2c_to_world, S2cKind};

fn logged_in(gold: i64) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.char.gold = gold;
    world
}

fn system_lines(world: &WorldSnapshot) -> Vec<&str> {
    world
        .chat_log
        .iter()
        .filter(|line| line.channel == xlqy_core::chat_channel::SYSTEM)
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn shop_purchase_logs_the_gold_spent() {
    // Arrange
    let mut world = logged_in(1_000);
    let event = S2cKind::ShopResult(ShopResult {
        ok: true,
        gold: 880,
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut world, &event);

    // Assert
    assert_eq!(system_lines(&world), ["你失去了120 钱"]);
}

#[test]
fn gold_gain_of_ten_is_logged_but_nine_is_not() {
    // Arrange
    let mut world = logged_in(100);
    let small = S2cKind::GoldUpdate {
        gold: 109,
        store_gold: 0,
    };
    let large = S2cKind::GoldUpdate {
        gold: 119,
        store_gold: 0,
    };

    // Act
    apply_s2c_to_world(&mut world, &small);
    apply_s2c_to_world(&mut world, &large);

    // Assert
    assert_eq!(system_lines(&world), ["你得到了10 钱"]);
}

#[test]
fn warehouse_deposit_logs_both_the_loss_and_the_deposit() {
    // Arrange: an inventory-class frame established the warehouse baseline.
    let mut world = logged_in(500);
    apply_s2c_to_world(
        &mut world,
        &S2cKind::GoldUpdate {
            gold: 500,
            store_gold: 40,
        },
    );
    let deposit = S2cKind::ShopResult(ShopResult {
        ok: true,
        gold: 300,
        store_gold: 240,
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut world, &deposit);

    // Assert
    assert_eq!(system_lines(&world), ["你失去了200 钱", "你存了200 钱"]);
}

#[test]
fn first_warehouse_balance_after_login_is_a_baseline_not_a_deposit() {
    // Arrange: the login snapshot carries no warehouse gold.
    let mut world = logged_in(500);

    // Act
    apply_s2c_to_world(
        &mut world,
        &S2cKind::GoldUpdate {
            gold: 500,
            store_gold: 9_000,
        },
    );

    // Assert
    assert!(system_lines(&world).is_empty());
}

#[test]
fn login_snapshot_is_a_baseline_and_logs_nothing() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let mut snapshot = logged_in(5_000);
    snapshot.char.exp = 90_000;

    // Act
    apply_s2c_to_world(&mut world, &S2cKind::World(Box::new(snapshot)));

    // Assert
    assert!(system_lines(&world).is_empty());
}

#[test]
fn shop_refusal_shows_the_source_text() {
    // Arrange
    let mut world = logged_in(100);
    let event = S2cKind::ShopResult(ShopResult {
        ok: false,
        reason: "item-not-sellable".into(),
        gold: 100,
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut world, &event);

    // Assert
    assert_eq!(system_lines(&world), ["此物品不可出售！"]);
}

#[test]
fn stall_refusal_and_stall_fee_stop_show_the_source_text() {
    // Arrange
    let mut world = logged_in(100);
    let refused = S2cKind::VendingResult(VendingResult {
        command: VendingCommand::Start,
        ok: false,
        reason: "level-too-low".into(),
        gold: 100,
        ..Default::default()
    });
    let stopped = S2cKind::VendingResult(VendingResult {
        command: VendingCommand::Stop,
        ok: true,
        reason: "insufficient-stall-fee".into(),
        gold: 100,
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut world, &refused);
    apply_s2c_to_world(&mut world, &stopped);

    // Assert
    assert_eq!(
        system_lines(&world),
        ["20级以下不能摆摊", "你的钱不足，无法摆摊"]
    );
}

#[test]
fn declined_trade_names_the_decliner_only_for_the_requester() {
    // Arrange
    let mut requester = logged_in(0);
    let mut decliner = logged_in(0);
    let to_requester = S2cKind::TradeState(TradeSnap {
        former_partner: "乙".into(),
        reason: "declined".into(),
        ..Default::default()
    });
    let to_decliner = S2cKind::TradeState(TradeSnap {
        former_partner: "甲".into(),
        reason: "invitation-declined".into(),
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut requester, &to_requester);
    apply_s2c_to_world(&mut decliner, &to_decliner);

    // Assert
    assert_eq!(system_lines(&requester), ["乙拒绝与你交易"]);
    assert!(system_lines(&decliner).is_empty());
}

#[test]
fn trade_refusal_is_shown_but_transitions_are_silent() {
    // Arrange
    let mut world = logged_in(0);
    let events = [
        "accepted",
        "",
        "trade-honor-too-high",
        "completed",
        "cancelled",
    ]
    .map(|reason| {
        S2cKind::TradeState(TradeSnap {
            partner: "乙".into(),
            reason: reason.into(),
            ..Default::default()
        })
    });

    // Act
    for event in &events {
        apply_s2c_to_world(&mut world, event);
    }

    // Assert
    assert_eq!(system_lines(&world), ["你的PK值超过20无法交易"]);
}
