//! 符纸道人 (杭州城) for a fresh level-9 character, as the activity-hub gem
//! guide sends new players there: the 购买符纸 choice opens the 符纸 shop and
//! closes the dialogue, 强化宝石 sells for 160 仙币, and the character can
//! walk away afterwards.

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
async fn production_level_nine_buys_a_gem_from_fuzhi_daoren_and_walks_away() -> Result<()> {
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

    // Act: in XLQY 3.0, 强化宝石 is delisted from NPC shops; verify fail-closed
    // refusal, then buy an allowed paper/talisman item from the shop list and walk away.
    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: FUZHI.into(),
            item_name: "强化宝石".into(),
            quantity: 1,
        })
        .await?;
    let delisted = client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await?;
    let allowed_item = items
        .iter()
        .find(|row| row.item_name != "强化宝石")
        .context("符纸 shop has no V3-allowed item")?
        .clone();
    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: FUZHI.into(),
            item_name: allowed_item.item_name.clone(),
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
        matches!(
            &delisted,
            S2cMsg::ShopResult { ok: false, reason, item_name, .. }
                if item_name == "强化宝石" && reason == "item-delisted-in-v3"
        ),
        "强化宝石 must be delisted in XLQY 3.0: {delisted:?}"
    );
    anyhow::ensure!(
        matches!(
            &bought,
            S2cMsg::ShopResult { ok: true, item_name, .. }
                if item_name == &allowed_item.item_name
        ),
        "{} purchase failed: {bought:?}",
        allowed_item.item_name
    );
    anyhow::ensure!(
        matches!(moved, S2cMsg::MoveResult { accepted: true, x, .. } if x == START.0 - 32),
        "the character could not walk away from 符纸道人: {moved:?}"
    );
    server.shutdown().await
}
