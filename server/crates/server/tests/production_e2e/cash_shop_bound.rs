//! 藏珍阁 goods arrive 认主 on the real server, and so do the contents of a
//! 礼包 bought there.

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, Inventory, ItemContainer, S2cMsg};

use crate::support::{ProductionServer, TestWorldCredentials};

#[tokio::test]
async fn production_a_bought_package_and_its_contents_are_bound() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../../test-world/tests/fixtures/shop-cash-menu.world.json");
    const PURSE: &str = r#""item_gold": 100"#;
    anyhow::ensure!(WORLD.matches(PURSE).count() == 1, "shop fixture changed");
    let world = WORLD.replace(PURSE, r#""item_gold": 5000"#);
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("cash-bound")).await?;
    let mut client = server.login("shop-player").await?;
    let owned = |inventory: &Inventory, name: &str| {
        inventory.bag.iter().enumerate().find_map(|(slot, item)| {
            item.as_ref()
                .filter(|i| i.name == name)
                .map(|i| (slot, i.bound))
        })
    };

    // Act: buy 强化礼包 and open it.
    client
        .send(C2sMsg::BuyItem {
            shop_id: "cash/藏珍阁/其他".into(),
            npc_id: String::new(),
            item_name: "强化礼包".into(),
            quantity: 1,
        })
        .await?;
    let bag = |message: &S2cMsg, name: &str| match message {
        S2cMsg::Inventory { inv, .. } => owned(inv, name),
        _ => None,
    };
    let message = client
        .receive_until(|message| bag(message, "强化礼包").is_some())
        .await
        .map_err(|error| anyhow!("wait for the bought 强化礼包: {error:#}"))?;
    let (slot, package_bound) = bag(&message, "强化礼包").expect("matched above");
    client
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: u8::try_from(slot)?,
        })
        .await?;
    let opened = client
        .receive_until(|message| bag(message, "强化幸运符").is_some())
        .await
        .map_err(|error| anyhow!("wait for the opened 强化礼包: {error:#}"))?;

    // Assert
    anyhow::ensure!(package_bound, "the bought 强化礼包 is not bound");
    for name in ["强化宝石", "强化灵符", "强化幸运符"] {
        let item = bag(&opened, name);
        anyhow::ensure!(matches!(item, Some((_, true))), "{name}: {item:?}");
    }
    server.shutdown().await
}
