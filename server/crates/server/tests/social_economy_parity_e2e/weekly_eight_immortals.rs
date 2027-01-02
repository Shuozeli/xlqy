//! The ring of the 八仙 quest over the real socket: kept when the server is
//! killed right after the answer, traded, and sold from a stall
//! (`docs/design/baxian-ring.md`). These servers have no trade lock of new
//! characters; `session/trade_lock_tests.rs` has it, for trades and stalls.

use super::*;
use xlqy3_shared::models::{ItemContainer, TradeCommand};

const ENVOY: &str = "entity/npc-spawn/华东/杭州城/267";
const ENVOY_POSITION: (u16, u16) = (11433, 5496);
const QUEST: &str = "【八仙】八仙元神";
const RING: &str = "启缘银戒";
const PRICE: u64 = 500_000;
const WEEK_MS: u64 = 7 * 24 * 60 * 60 * 1_000;
/// Each spirit with the log of its errand.
const SPIRITS: [(&str, &str, i32); 8] = [
    ("铁拐李元神", "【八仙】罪魁木魈", 2),
    ("汉钟离元神", "【八仙】断水流", 3),
    ("张果老元神", "【八仙】古岩精", 1),
    ("吕洞宾元神", "【八仙】洞宾指剑", 2),
    ("何仙姑元神", "【八仙】贪婪的叛僧", 1),
    ("蓝采和元神", "【八仙】采和归元", 2),
    ("韩湘子元神", "【八仙】杀死猪精", 1),
    ("曹国舅元神", "【八仙】回复尚书", 1),
];

/// Someone with every spirit, and a friend with money and a stall licence.
fn two_friends() -> String {
    let mut hero = character(
        "hero",
        "八仙归来",
        60,
        1_000_000,
        near(ENVOY_POSITION, 0, 40),
    );
    let mut active = vec![serde_json::json!({ "id": QUEST })];
    let mut bag = Vec::new();
    for (slot, (spirit, log, found)) in SPIRITS.iter().enumerate() {
        active.push(serde_json::json!({ "id": log, "step": found }));
        bag.push(serde_json::json!({ "slot": slot, "item": spirit }));
    }
    hero["tasks"] = serde_json::json!({ "variables": { "八仙元神": 1 }, "active": active });
    hero["bag"] = bag.into();
    let mut friend = character(
        "friend",
        "戒指买家",
        60,
        1_000_000,
        near(ENVOY_POSITION, 0, 40),
    );
    friend["bag"] = serde_json::json!([{ "slot": 0, "item": "摆摊执照" }]);
    world(
        "parity/baxian-ring",
        vec![hero, friend],
        serde_json::json!([]),
    )
}

fn stored_ring(server: &ProductionServer, handle: &str, name: &str) -> Result<Option<ItemSlot>> {
    let record = player_record(server, handle, name)?;
    let bag: Vec<Option<ItemSlot>> =
        serde_json::from_value(record["player"]["inventory"]["bag"].clone())?;
    let mut rings = bag.into_iter().flatten().filter(|item| item.name == RING);
    let ring = rings.next();
    anyhow::ensure!(rings.next().is_none(), "{name} has two rings");
    Ok(ring)
}

fn trade(command: TradeCommand, partner: &str, bag_slot: u16) -> C2sMsg {
    C2sMsg::TradeCommand {
        command,
        target_id: String::new(),
        partner_name: partner.into(),
        bag_slot,
        offer_slot: 0,
        gold: 0,
    }
}

async fn trade_answer(client: &mut ProductionClient) -> Result<(bool, String)> {
    let answer = client
        .receive_until(|message| matches!(message, S2cMsg::TradeState { active: false, .. }))
        .await?;
    match answer {
        S2cMsg::TradeState {
            completed, reason, ..
        } => Ok((completed, reason)),
        _ => unreachable!(),
    }
}

/// `giver` hands the ring in `slot` to `taker` for nothing.
async fn give_ring(
    giver: (&mut ProductionClient, &str),
    taker: (&mut ProductionClient, &str),
    slot: u16,
) -> Result<()> {
    let (giver, giver_name) = giver;
    let (taker, taker_name) = taker;
    giver
        .send(trade(TradeCommand::Request, taker_name, 0))
        .await?;
    taker
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    taker
        .send(trade(TradeCommand::Accept, giver_name, 0))
        .await?;
    for client in [&mut *giver, &mut *taker] {
        client
            .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
            .await?;
    }
    giver.send(trade(TradeCommand::AddItem, "", slot)).await?;
    taker
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { partner_items, .. } if !partner_items.is_empty())
        })
        .await?;
    for client in [&mut *giver, &mut *taker] {
        client.send(trade(TradeCommand::Lock, "", 0)).await?;
    }
    for client in [&mut *giver, &mut *taker] {
        client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::TradeState {
                        self_locked: true,
                        partner_locked: true,
                        ..
                    }
                )
            })
            .await?;
        client.send(trade(TradeCommand::Confirm, "", 0)).await?;
    }
    let (completed, reason) = trade_answer(taker).await?;
    anyhow::ensure!(completed, "refused: {reason}");
    Ok(())
}

async fn stall(client: &mut ProductionClient, command: VendingCommand, price: u64) -> Result<()> {
    client
        .send(C2sMsg::VendingCommand {
            command,
            target_id: String::new(),
            slot: 0,
            unit_price: price,
            advertisement: "戒指".into(),
        })
        .await?;
    let answer = client
        .receive_until(|message| {
            matches!(message, S2cMsg::VendingResult { command: answered, .. } if *answered == command)
        })
        .await?;
    match answer {
        S2cMsg::VendingResult { ok: true, .. } => Ok(()),
        refused => Err(anyhow!("the stall: {refused:?}")),
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn the_ring_outlives_a_killed_server_and_changes_hands_twice() -> Result<()> {
    // Arrange
    let server = spawn(&two_friends()).await?;
    let mut hero = server.login("hero").await?;

    // Act: the reward, and the server dies as soon as it has answered.
    talk_until_ring(&mut hero).await?;
    let server = server.restart().await?;

    // Assert
    let ring = stored_ring(&server, "hero", "八仙归来")?.context("the ring is lost")?;
    let reward = ring.innate_affixes;
    assert!((2..=5).contains(&reward.len()));
    let mut hero = server.login("hero").await?;
    let thanks = talk(&mut hero, ENVOY, &["八仙任务"], "").await?;
    assert!(
        thanks.texts.iter().any(|text| text.contains("每到星期一")),
        "{:?}",
        thanks.texts
    );

    // Act
    let mut friend = server.login("friend").await?;
    let slot = {
        let record = player_record(&server, "hero", "八仙归来")?;
        let inventory: Inventory = serde_json::from_value(record["player"]["inventory"].clone())?;
        bag_slot(&inventory, RING)?
    };
    give_ring((&mut hero, "八仙归来"), (&mut friend, "戒指买家"), slot)
        .await
        .context("the trade")?;

    // Assert
    assert_eq!(stored_ring(&server, "hero", "八仙归来")?, None);
    let bought = stored_ring(&server, "friend", "戒指买家")?.context("no ring after the trade")?;
    assert_eq!(bought.innate_affixes, reward);

    // Act: he offers it on his stall, and the finder buys it back.
    let record = player_record(&server, "friend", "戒指买家")?;
    let inventory: Inventory = serde_json::from_value(record["player"]["inventory"].clone())?;
    friend
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: bag_slot(&inventory, RING)?,
            to_container: ItemContainer::Sale,
            to_slot: 0,
        })
        .await?;
    stall(&mut friend, VendingCommand::SetPrice, PRICE).await?;
    stall(&mut friend, VendingCommand::Start, 0).await?;
    hero.send(C2sMsg::BuyVendingItem {
        seller_id: "entity/player/戒指买家".into(),
        slot: 0,
        quantity: 1,
        expected_unit_price: PRICE,
    })
    .await?;
    let sale = hero
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::VendingResult {
                    command: VendingCommand::Buy,
                    ..
                }
            )
        })
        .await?;

    // Assert
    assert!(
        matches!(sale, S2cMsg::VendingResult { ok: true, .. }),
        "{sale:?}"
    );
    let back = stored_ring(&server, "hero", "八仙归来")?.context("no ring after the sale")?;
    assert_eq!(back.innate_affixes, reward);
    server.shutdown().await
}

/// Hands the spirits in and returns at the very moment the client has the ring.
async fn talk_until_ring(client: &mut ProductionClient) -> Result<()> {
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: ENVOY.into(),
        })
        .await?;
    loop {
        let message = client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::DialogueNode {
                        requires_response: true,
                        ..
                    } | S2cMsg::Inventory { .. }
                )
            })
            .await?;
        match message {
            S2cMsg::Inventory { inv, .. } => {
                if bag_item(&inv, RING).is_some() {
                    return Ok(());
                }
            }
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                choices,
                ..
            } => {
                let choice = choices
                    .iter()
                    .find(|choice| choice.label.contains("八仙任务"));
                client
                    .send(C2sMsg::DialogueResponse {
                        interaction_id,
                        node_id,
                        kind: match choice {
                            Some(_) => DialogueResponseKind::Choose,
                            None => DialogueResponseKind::Continue,
                        },
                        choice_id: choice.map(|choice| choice.id.clone()).unwrap_or_default(),
                        input_value: String::new(),
                    })
                    .await?;
            }
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn the_envoy_asks_again_the_week_after() -> Result<()> {
    // Arrange
    let server = spawn(&two_friends()).await?;
    let mut hero = server.login("hero").await?;
    talk_until_ring(&mut hero).await?;
    drain(&mut hero, Duration::from_secs(1)).await;

    // Act
    drop(hero);
    server.pause_clock().await?;
    server.advance_clock(WEEK_MS).await?;
    server.resume_clock().await?;
    let mut hero = server.login("hero").await?;
    talk(&mut hero, ENVOY, &["八仙任务", "答应帮忙"], "").await?;

    // Assert
    wait_for_player_value(&server, "hero", "八仙归来", "/task_vars/八仙元神", 1.into()).await?;
    wait_for_player_value(
        &server,
        "hero",
        "八仙归来",
        "/task_state/source_values/八仙戒指/次数",
        1.into(),
    )
    .await?;
    server.shutdown().await
}
