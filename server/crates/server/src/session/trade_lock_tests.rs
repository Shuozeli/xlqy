//! A character that has not finished enough days of daily tasks hands nothing
//! to anybody (`crate::trading`): one test for each way there is.

use std::collections::HashMap;

use xlqy3_shared::models::{ItemSlot, PlayerState, S2cMsg, TradeCommand, VendingCommand};

use super::*;
use crate::trading::TradingRules;
use crate::world::World;

const DAYS: u16 = 7;

fn character(name: &str, finished_days: u16) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        map: "杭州城".into(),
        level: 60,
        gold: 100_000,
        ..PlayerState::default()
    };
    player.afk.daily.earlier_days = finished_days;
    player
}

async fn world_with(players: &[&PlayerState]) -> SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world.trading = TradingRules { unlock_daily_days: DAYS };
    let world = crate::world::share(world);
    for player in players {
        register_online_player(&world, &player.name, player).await.unwrap();
        world.open().storage_revisions.insert(player.name.clone(), 1);
    }
    world
}

fn messages(out: Out) -> Vec<S2cMsg> {
    out.messages()
        .iter()
        .filter_map(|sent| match sent {
            Outgoing::Message(message) => Some(message.clone()),
            _ => None,
        })
        .collect()
}

/// The refusal code of a trade, if there is one.
fn trade_refusal(sent: &[S2cMsg]) -> Option<String> {
    sent.iter().find_map(|message| match message {
        S2cMsg::TradeState { reason, .. } if !reason.is_empty() => Some(reason.clone()),
        _ => None,
    })
}

fn explained(sent: &[S2cMsg]) -> bool {
    sent.iter().any(|message| {
        matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("7天每日任务") && text.contains("完成了6天"))
    })
}

async fn ask_to_trade(from: &mut PlayerState, to: &PlayerState) -> Vec<S2cMsg> {
    let world = world_with(&[from, to]).await;
    let mut out = Out::new();
    handle_direct_trade_command(
        "account",
        &mut 1,
        from,
        &world,
        &mut out,
        TradeCommand::Request,
        String::new(),
        to.name.clone(),
        0,
        0,
        0,
    )
    .await
    .unwrap();
    messages(out)
}

#[tokio::test]
async fn a_new_character_cannot_ask_for_a_trade_and_hears_why() {
    // Arrange
    let mut new = character("新人", DAYS - 1);
    let old = character("老人", DAYS);

    // Act
    let sent = ask_to_trade(&mut new, &old).await;

    // Assert
    assert_eq!(trade_refusal(&sent).as_deref(), Some("trade-locked"));
    assert!(explained(&sent), "{sent:?}");
}

#[tokio::test]
async fn nobody_can_ask_a_new_character_for_a_trade() {
    // Arrange
    let new = character("新人", DAYS - 1);
    let mut old = character("老人", DAYS);

    // Act
    let sent = ask_to_trade(&mut old, &new).await;

    // Assert
    assert_eq!(trade_refusal(&sent).as_deref(), Some("partner-trade-locked"));
}

#[tokio::test]
async fn after_the_days_the_trade_is_asked_for() {
    // Arrange
    let mut one = character("老人甲", DAYS);
    let other = character("老人乙", DAYS + 30);

    // Act
    let sent = ask_to_trade(&mut one, &other).await;

    // Assert
    assert_eq!(trade_refusal(&sent), None);
}

#[tokio::test]
async fn a_new_character_buys_nothing_from_a_stall() {
    // Arrange
    let mut buyer = character("新人", DAYS - 1);
    let mut seller = character("老人", DAYS);
    seller.on_sale = true;
    let world = world_with(&[&buyer, &seller]).await;
    let _lane = world.open().mailboxes.messages.take_receiver("老人");
    let mut out = Out::new();
    let seller_id = crate::world::player_entity_id("老人");

    // Act
    vending_purchase::handle_vending_purchase(
        "account", &mut 1, &mut buyer, &world, &mut out, seller_id, 0, 1, 90_000,
    )
    .await
    .unwrap();

    // Assert
    let sent = messages(out);
    let refused = sent.iter().any(|message| {
        matches!(message, S2cMsg::VendingResult { command: VendingCommand::Buy, ok: false, reason, .. } if reason == "trade-locked")
    });
    assert!(refused && explained(&sent), "{sent:?}");
    assert_eq!(buyer.gold, 100_000);
}

#[test]
fn a_new_character_killed_by_a_player_drops_nothing() {
    // Arrange: a wanted character, which loses goods when it may trade.
    let killed = |drops: bool| {
        let mut player = character("新人", 0);
        player.honor_v2 = 30;
        for slot in player.inventory.bag.iter_mut().take(4) {
            *slot = Some(ItemSlot { name: "玉佩".into(), kind: 15, quantity: 1, ..ItemSlot::default() });
        }
        crate::death::apply_pvp_death_penalty(&mut player, true, 1, drops, || 1).dropped.len()
    };

    // Act
    let dropped = [true, false].map(killed);

    // Assert
    assert!(dropped[0] > 0);
    assert_eq!(dropped[1], 0);
}
