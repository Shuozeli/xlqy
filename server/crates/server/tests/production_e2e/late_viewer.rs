//! What somebody sees of the players who are already there: at a login, a
//! reconnect, a login after a restart, a change of the map and on the way
//! back into view. The open stall stands for every state of a character: all
//! travel in the one `NpcView`.
//!
//! A client starts from the `WorldSnapshot` of the login, so only what comes
//! after that frame counts here.

use super::login_payload::classify;
use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Context, Result};
use std::time::Duration;
use xlqy3_shared::encode::{decode_s2c, is_world_snapshot_frame};
use xlqy3_shared::models::{C2sMsg, EntityState, ItemContainer, NpcView, S2cMsg, VendingCommand};
use xlqy3_shared::v3::codec::V3ActionKind;

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/vending-two-party.world.json");
const SELLER: &str = "entity/player/摊主甲";

async fn server() -> Result<ProductionServer> {
    ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("vending-password")).await
}

/// 摊主甲 opens a stall with the text HAOHUO.
async fn open_stall(server: &ProductionServer) -> Result<ProductionClient> {
    let mut seller = server.login("vending-seller").await?;
    let step = |command, unit_price, text: &str| C2sMsg::VendingCommand {
        command,
        target_id: String::new(),
        slot: 0,
        unit_price,
        advertisement: text.into(),
    };
    let steps = [
        C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Sale,
            to_slot: 0,
        },
        step(VendingCommand::SetPrice, 5_000, ""),
        step(VendingCommand::SetAdvertisement, 0, "HAOHUO"),
        step(VendingCommand::Start, 0, ""),
    ];
    for command in steps {
        seller.send(command).await?;
    }
    seller.receive_until(opened).await?;
    Ok(seller)
}

fn opened(message: &S2cMsg) -> bool {
    let start = VendingCommand::Start;
    matches!(message, S2cMsg::VendingResult { command, ok: true, .. } if *command == start)
}

/// The seller as `client` has them two seconds later.
async fn seller_seen(
    client: &mut ProductionClient,
    known: Option<NpcView>,
) -> Result<Option<NpcView>> {
    seller_after(client, known, Duration::from_secs(2)).await
}

/// The same after `wait`; the client knew `known` of the seller before.
async fn seller_after(
    client: &mut ProductionClient,
    mut known: Option<NpcView>,
    wait: Duration,
) -> Result<Option<NpcView>> {
    let frames = client.receive_raw_frames_for(wait).await?;
    for (_, frame) in frames {
        if classify(&frame).0 == "S2cWorldSnapshot" {
            known = None;
        }
        // Not only the snapshot: every frame outside `S2cMsg`.
        if is_world_snapshot_frame(&frame) {
            continue;
        }
        match decode_s2c(&frame)? {
            S2cMsg::EnterMap { npcs, .. } | S2cMsg::NpcVisibility { npcs, .. } => {
                known = npcs.into_iter().find(|npc| npc.id == SELLER);
            }
            S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc } if npc.id == SELLER => {
                known = Some(npc);
            }
            S2cMsg::NpcDespawned { id } if id == SELLER => known = None,
            _ => {}
        }
    }
    Ok(known)
}

fn is_selling(seen: Option<&NpcView>) -> Result<()> {
    let seller = seen.context("the client knows nothing about the seller")?;
    ensure!(
        seller.on_sale && seller.sale_ad == "HAOHUO" && seller.state == EntityState::Sit,
        "{seller:?}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn whoever_logs_in_later_or_reconnects_sees_the_open_stall() -> Result<()> {
    // Arrange
    let server = server().await?;
    let _seller = open_stall(&server).await?;

    // Act
    let mut first = server.login("vending-buyer").await?;
    let late = seller_seen(&mut first, None).await?;
    let mut second = server.login("vending-buyer").await?;
    let reconnected = seller_seen(&mut second, None).await?;

    // Assert
    is_selling(late.as_ref()).context("the login")?;
    is_selling(reconnected.as_ref()).context("the reconnect")?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_stall_that_opens_again_after_a_restart_is_seen_by_early_and_late() -> Result<()> {
    // Arrange
    let mut server = server().await?;
    let _old = open_stall(&server).await?;
    server.restart_in_place(true).await?;

    // Act: the buyer is back before the seller, and once more after them.
    let mut buyer = server.login("vending-buyer").await?;
    let nobody = seller_seen(&mut buyer, None).await?;
    let mut seller = server.login("vending-seller").await?;
    seller.receive_until(opened).await?;
    let early = seller_seen(&mut buyer, None).await?;
    let mut buyer = server.login("vending-buyer").await?;
    let late = seller_seen(&mut buyer, None).await?;

    // Assert
    ensure!(nobody.is_none(), "{nobody:?}");
    is_selling(early.as_ref()).context("back before the seller")?;
    is_selling(late.as_ref()).context("back after the seller")?;
    server.shutdown().await
}

/// The land scroll puts a visitor of 杭州城 here, 806 px from the stall.
const ENTRANCE: (u16, u16) = (7_094, 7_366);
/// Further than the 1024 px in which somebody is introduced.
const FAR_AWAY: (u16, u16) = (6_600, 7_366);

async fn travel(client: &mut ProductionClient, map: &str) -> Result<()> {
    let scroll = C2sMsg::V3Action {
        action: V3ActionKind::LandScrollTravel,
        param_str: map.into(),
        param_u64: 0,
        min_tier: 0,
        min_affixes: 0,
        min_gold_affixes: 0,
        filter: Default::default(),
    };
    client.send(scroll).await
}

/// Walk as a client does, and what it knows of the seller at the end.
async fn walk(
    client: &mut ProductionClient,
    from: (u16, u16),
    to: (u16, u16),
    speed: u8,
    mut known: Option<NpcView>,
) -> Result<Option<NpcView>> {
    client
        .send(C2sMsg::PathRequest {
            request_id: 1,
            map: "杭州城".into(),
            start_x: from.0,
            start_y: from.1,
            end_x: to.0,
            end_y: to.1,
            mounted: false,
            strict_source: false,
        })
        .await?;
    let path = client.receive_path_reply(1).await?.context("no path")?;
    let mut at = from;
    for (x, y) in path {
        let (x, y) = (x as u16, y as u16);
        let run = C2sMsg::Run {
            x: at.0,
            y: at.1,
            dest_x: x,
            dest_y: y,
            speed,
        };
        client.send(run).await?;
        // 25 steps a second: twice the speed across, the speed down.
        let down = u16::from(speed);
        let steps = (at.0.abs_diff(x) / (down * 2)).max(at.1.abs_diff(y) / down);
        let wait = Duration::from_millis(40 * u64::from(steps + 1));
        known = seller_after(client, known, wait).await?;
        client
            .send(C2sMsg::Move {
                dest_x: x,
                dest_y: y,
            })
            .await?;
        at = (x, y);
    }
    seller_after(client, known, Duration::from_secs(1)).await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn whoever_changes_the_map_or_walks_back_sees_the_open_stall() -> Result<()> {
    // Arrange
    let server = server().await?;
    let _seller = open_stall(&server).await?;
    let mut buyer = server.login("vending-buyer").await?;
    let is_state = |message: &S2cMsg| matches!(message, S2cMsg::StateUpdate { .. });
    let S2cMsg::StateUpdate { speed, .. } = buyer.receive_until(is_state).await? else {
        unreachable!()
    };

    // Act
    travel(&mut buyer, "江陵府").await?;
    let away = seller_seen(&mut buyer, None).await?;
    travel(&mut buyer, "杭州城").await?;
    let arrived = seller_seen(&mut buyer, None).await?;
    let left = walk(&mut buyer, ENTRANCE, FAR_AWAY, speed, arrived.clone()).await?;
    let back = walk(&mut buyer, FAR_AWAY, ENTRANCE, speed, None).await?;

    // Assert
    ensure!(away.is_none(), "{away:?}");
    is_selling(arrived.as_ref()).context("another map and back")?;
    ensure!(left.is_none(), "{left:?}");
    is_selling(back.as_ref()).context("out of view and back")?;
    server.shutdown().await
}
