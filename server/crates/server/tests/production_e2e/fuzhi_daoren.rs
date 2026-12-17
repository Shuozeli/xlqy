//! 符纸道人 (杭州城) for a fresh level-9 character: the 购买符纸 choice opens
//! the 符纸 shop and closes the dialogue, 符卷 sells, 强化宝石 is neither
//! listed nor sold (owner decision 2026-12-16), and the character can walk
//! away afterwards.

use std::time::Duration;

use anyhow::{Context, Result};
use xlqy3_shared::models::{C2sMsg, DialogueNodeKind, DialogueResponseKind, S2cMsg, TaskPanelKind};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const PASSWORD: &str = "fuzhi-daoren-password";
const FUZHI: &str = "entity/npc-spawn/华东/杭州城/318";
const START: (u16, u16) = (12460, 9720);

fn world() -> Result<String> {
    Ok(serde_json::to_string(&serde_json::json!({
        "format": "xlqy-test-world",
        "id": "fuzhi-daoren/gem",
        "random_seed": 261124,
        "clock": { "kind": "controlled", "unix_ms": 1_795_478_390_000_u64 },
        "accounts": [{
            "id": "fuzhi-account",
            "password": { "kind": "test-default" },
            "characters": [{
                "id": "符纸买家",
                "name": "符纸买家",
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 9,
                "ascension": 0,
                "ascension_path": "none",
                "currencies": { "gold": 999389 },
                "location": { "map": "杭州城", "x": START.0, "y": START.1 }
            }]
        }],
        "guilds": []
    }))?)
}

/// Talk to 符纸道人 and pick 我想要购买符纸。; returns the shop panel id and
/// whether the dialogue was closed with its End node.
async fn open_paper_shop(client: &mut ProductionClient) -> Result<(String, bool)> {
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: FUZHI.into(),
        })
        .await?;
    let mut shop_id = None;
    let mut ended = false;
    while !(shop_id.is_some() && ended) {
        let message = client
            .receive_until_with_timeout(Duration::from_secs(5), |message| {
                matches!(
                    message,
                    S2cMsg::DialogueNode { .. } | S2cMsg::TaskPanel { .. }
                )
            })
            .await?;
        match message {
            S2cMsg::TaskPanel {
                kind: TaskPanelKind::Shop,
                value,
                ..
            } => shop_id = Some(value),
            S2cMsg::DialogueNode {
                kind: DialogueNodeKind::End,
                ..
            } => ended = true,
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                requires_response: true,
                choices,
                ..
            } => {
                let (kind, choice_id) = match choices.first() {
                    Some(choice) => {
                        anyhow::ensure!(choice.label == "我想要购买符纸。", "{choices:?}");
                        (DialogueResponseKind::Choose, choice.id.clone())
                    }
                    None => (DialogueResponseKind::Continue, String::new()),
                };
                client
                    .send(C2sMsg::DialogueResponse {
                        interaction_id,
                        node_id,
                        kind,
                        choice_id,
                        input_value: String::new(),
                    })
                    .await?;
            }
            _ => {}
        }
    }
    Ok((shop_id.context("no shop panel")?, ended))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_level_nine_buys_talismans_but_no_gem_from_fuzhi_daoren_and_walks_away() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(&world()?, TestWorldCredentials::new(PASSWORD)).await?;
    let mut client = server.login("符纸买家").await?;
    let S2cMsg::StateUpdate { speed, .. } = client
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    else {
        unreachable!()
    };
    let (shop_id, dialogue_ended) = open_paper_shop(&mut client).await?;
    client
        .send(C2sMsg::OpenShop {
            shop_id: shop_id.clone(),
            npc_id: FUZHI.into(),
            cash_menu: false,
        })
        .await?;
    let S2cMsg::ShopList { items, .. } = client
        .receive_until(|message| matches!(message, S2cMsg::ShopList { .. }))
        .await?
    else {
        unreachable!()
    };

    // Act
    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: FUZHI.into(),
            item_name: "强化宝石".into(),
            quantity: 1,
        })
        .await?;
    let refused = client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await?;
    // A refused purchase also starts the shop's one-second cooldown.
    tokio::time::sleep(Duration::from_millis(2_100)).await;
    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: FUZHI.into(),
            item_name: "符卷".into(),
            quantity: 1,
        })
        .await?;
    let bought = client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await?;
    client
        .send(C2sMsg::Run {
            x: START.0,
            y: START.1,
            dest_x: START.0 - 64,
            dest_y: START.1,
            speed,
        })
        .await?;
    client
        .send(C2sMsg::Move {
            dest_x: START.0 - 32,
            dest_y: START.1,
        })
        .await?;
    let moved = client
        .receive_until(|message| matches!(message, S2cMsg::MoveResult { .. }))
        .await?;

    // Assert
    anyhow::ensure!(shop_id == "normal/杭州城/符纸", "wrong shop {shop_id}");
    anyhow::ensure!(dialogue_ended, "the 符纸道人 dialogue was left open");
    anyhow::ensure!(
        items.iter().all(|entry| entry.item_name != "强化宝石"),
        "强化宝石 is listed in {shop_id}"
    );
    anyhow::ensure!(
        matches!(&refused, S2cMsg::ShopResult { ok: false, gold: 999389, .. }),
        "强化宝石 was not refused: {refused:?}"
    );
    anyhow::ensure!(
        matches!(
            &bought,
            S2cMsg::ShopResult { ok: true, item_name, total_price: 5, gold: 999384, .. }
                if item_name == "符卷"
        ),
        "符卷 purchase failed: {bought:?}"
    );
    anyhow::ensure!(
        matches!(moved, S2cMsg::MoveResult { accepted: true, x, .. } if x == START.0 - 32),
        "the character could not walk away from 符纸道人: {moved:?}"
    );
    server.shutdown().await
}
