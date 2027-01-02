//! Only nearby players occupy stall space. Pets and town NPCs share the map's NPC list.
use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use xlqy3_shared::models::{C2sMsg, S2cMsg, VendingCommand};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/vending-two-party.world.json");

async fn start(seller: &mut ProductionClient) -> Result<(bool, String)> {
    seller
        .send(C2sMsg::VendingCommand {
            command: VendingCommand::Start,
            target_id: String::new(),
            slot: 0,
            unit_price: 0,
            advertisement: String::new(),
        })
        .await?;
    match seller
        .receive_until(|m| {
            matches!(
                m,
                S2cMsg::VendingResult {
                    command: VendingCommand::Start,
                    ..
                }
            )
        })
        .await?
    {
        S2cMsg::VendingResult { ok, reason, .. } => Ok((ok, reason)),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn a_following_pet_does_not_block_a_stall() -> Result<()> {
    let mut world: Value = serde_json::from_str(WORLD)?;
    let seller = &mut world["accounts"][0]["characters"][0];
    seller["equipment"] =
        json!([{"slot": "pet", "item": "雪刃虎", "pet_level": 80, "pet_faith": 220}]);
    seller["pools"] = json!({"pet_life": 1000});
    let server =
        ProductionServer::spawn_with_world(&world.to_string(), TestWorldCredentials::new("dev"))
            .await?;
    let mut seller = server.login("vending-seller").await?;
    let (ok, reason) = start(&mut seller).await?;
    server.shutdown().await?;
    ensure!(ok, "pet blocked its owner: {reason}");
    Ok(())
}

#[tokio::test]
async fn a_town_npc_does_not_block_a_stall() -> Result<()> {
    let mut world: Value = serde_json::from_str(WORLD)?;
    // Passable shop approach in hud-shop-services, beside 铁铺掌柜 at (6587, 8428).
    world["accounts"][0]["characters"][0]["location"] =
        json!({"map": "杭州城", "x": 6627, "y": 8458});
    let server =
        ProductionServer::spawn_with_world(&world.to_string(), TestWorldCredentials::new("dev"))
            .await?;
    let mut seller = server.login("vending-seller").await?;
    let (ok, reason) = start(&mut seller).await?;
    server.shutdown().await?;
    ensure!(ok, "town NPC blocked the stall: {reason}");
    Ok(())
}

#[tokio::test]
async fn a_nearby_player_still_blocks_an_unlicensed_stall() -> Result<()> {
    let mut world: Value = serde_json::from_str(WORLD)?;
    world["accounts"][1]["characters"][0]["location"] =
        json!({"map": "杭州城", "x": 7964, "y": 7600});
    let server =
        ProductionServer::spawn_with_world(&world.to_string(), TestWorldCredentials::new("dev"))
            .await?;
    let _buyer = server.login("vending-buyer").await?;
    let mut seller = server.login("vending-seller").await?;
    let (ok, reason) = start(&mut seller).await?;
    server.shutdown().await?;
    ensure!(
        !ok && reason == "too-close-to-player",
        "unexpected response: {ok} {reason}"
    );
    Ok(())
}
