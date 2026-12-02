//! Server paths the web text client added beyond the graphical client's
//! existing coverage: 拆分 (`C2sSplitItem`) and 加点 (`C2sAllocStat`),
//! sent from a web login.

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/character-inventory-browser.world.json");
const PASSWORD: &str = "web-inventory-password";
const ACCOUNT: &str = "character-inventory-account";
const CHARACTER: &str = "人物背包甲";

async fn web_login(server: &ProductionServer) -> Result<ProductionClient> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { .. } => {}
        other => return Err(anyhow!("unexpected login reply {other:?}")),
    }
    client
        .send(C2sMsg::SelectChar {
            name: CHARACTER.into(),
        })
        .await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    Ok(client)
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_split_moves_part_of_a_stack_to_an_empty_slot() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut web = web_login(&server).await?;

    // Act
    web.send(C2sMsg::SplitItem {
        from_slot: 57,
        quantity: 1,
        to_slot: 100,
    })
    .await?;
    let inventory = match web
        .receive_until(|message| {
            matches!(message, S2cMsg::Inventory { inv, .. } if inv.bag.get(100).is_some_and(Option::is_some))
        })
        .await?
    {
        S2cMsg::Inventory { inv, .. } => inv,
        _ => unreachable!(),
    };

    // Assert
    let at = |slot: usize| inventory.bag.get(slot).cloned().flatten();
    anyhow::ensure!(
        at(57).is_some_and(|item| item.name == "馒头" && item.quantity == 2)
            && at(100).is_some_and(|item| item.name == "馒头" && item.quantity == 1),
        "split was not applied by the production server: {inventory:?}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_allocates_attribute_points() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut web = web_login(&server).await?;

    // Act
    web.send(C2sMsg::AllocStat {
        stat: "soul".into(),
        points: 4,
    })
    .await?;
    let update = web
        .receive_until(
            |message| matches!(message, S2cMsg::AttrUpdate { base_pts, .. } if *base_pts != 10),
        )
        .await?;

    // Assert
    let S2cMsg::AttrUpdate { soul, base_pts, .. } = update else {
        unreachable!()
    };
    anyhow::ensure!(
        (soul, base_pts) == (27, 6),
        "allocation was not authoritative: soul={soul} base_pts={base_pts}"
    );
    Ok(())
}
