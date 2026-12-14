//! 藏珍阁 goods arrive 认主 on the real server, and an item taken off its
//! shelves cannot be bought by name (an old client may still ask for it).
//! What a bought 礼包 holds is covered by `task_ir::item_origin_tests`.

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

use crate::support::{ProductionServer, TestWorldCredentials};

const PAGE: &str = "cash/藏珍阁/丹药";

fn buy(item_name: &str) -> C2sMsg {
    C2sMsg::BuyItem {
        shop_id: PAGE.into(),
        npc_id: String::new(),
        item_name: item_name.into(),
        quantity: 1,
    }
}

#[tokio::test]
async fn production_cash_goods_are_bound_and_delisted_ones_are_refused() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../../test-world/tests/fixtures/shop-cash-menu.world.json");
    const PURSE: &str = r#""item_gold": 100"#;
    anyhow::ensure!(WORLD.matches(PURSE).count() == 1, "shop fixture changed");
    let world = WORLD.replace(PURSE, r#""item_gold": 5000"#);
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("cash-bound")).await?;
    let mut client = server.login("shop-player").await?;

    // Act: ask for a delisted pill, then buy one that is still on sale.
    client.send(buy("声望丹")).await?;
    let refused = client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await
        .map_err(|error| anyhow!("wait for the delisted-item answer: {error:#}"))?;
    client.send(buy("冥心丹")).await?;
    let delivered = client
        .receive_until(|message| match message {
            S2cMsg::Inventory { inv, .. } => {
                inv.bag.iter().flatten().any(|item| item.name == "冥心丹")
            }
            _ => false,
        })
        .await
        .map_err(|error| anyhow!("wait for the bought 冥心丹: {error:#}"))?;

    // Assert
    match refused {
        S2cMsg::ShopResult {
            ok,
            reason,
            item_gold,
            ..
        } => anyhow::ensure!(
            !ok && reason == "item-not-in-shop" && item_gold == 5000,
            "声望丹 was not refused: ok={ok} {reason} {item_gold}"
        ),
        _ => unreachable!(),
    }
    let S2cMsg::Inventory { inv, .. } = delivered else {
        unreachable!()
    };
    let item = inv.bag.iter().flatten().find(|item| item.name == "冥心丹");
    anyhow::ensure!(item.is_some_and(|item| item.bound), "冥心丹: {item:?}");
    server.shutdown().await
}
