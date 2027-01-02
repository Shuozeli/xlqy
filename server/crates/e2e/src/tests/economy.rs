//! E2E tests — Economy (shop, buy, sell, drop) — 7 tests.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, ItemSlot, S2cMsg};

async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

/// BuyItem → inventory response received (Chat channel=6 json or native Inventory).
#[tokio::test]
async fn economy_buy_item_adds_to_bag() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco1", "买卖甲").await;
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 1,
    })
    .await;
    let mut got = false;
    for _ in 0..8 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::Kick { .. }) => panic!("BuyItem should not Kick"),
            Some(S2cMsg::Inventory { .. }) => {
                got = true;
                break;
            }
            // ShopResult ok=true (encoded as json Chat channel=6)
            Some(S2cMsg::Chat { channel: 6, .. }) => {
                got = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(got, "BuyItem should return Inventory or Chat-json response");
    c.quit().await;
    srv.shutdown().await;
}

/// BuyItem unknown item → no Kick.
#[tokio::test]
async fn economy_buy_unknown_item_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco2", "买卖乙").await;
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "totally_fake_item".into(),
        quantity: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// BuyItem zero quantity → no crash.
#[tokio::test]
async fn economy_buy_zero_quantity_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco3", "买卖丙").await;
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 0,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// SellItem after picking up drop → inventory updated.
#[tokio::test]
async fn economy_sell_item_updates_inventory() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco4", "买卖丁").await;
    // Buy an item first, then sell it
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 1,
    })
    .await;
    drain(&mut c, 300).await;
    c.send(C2sMsg::SellItem {
        shop_id: String::new(),
        npc_id: String::new(),
        bag_slot: 0,
        quantity: 1,
    })
    .await;
    let mut got = false;
    for _ in 0..8 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::Kick { .. }) => panic!("SellItem should not Kick"),
            Some(S2cMsg::Inventory { .. }) | Some(S2cMsg::Chat { channel: 6, .. }) => {
                got = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got,
        "SellItem should return Inventory or Chat-json response"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// SellItem on empty/invalid slot → no Kick.
#[tokio::test]
async fn economy_sell_empty_slot_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco5", "买卖戊").await;
    c.send(C2sMsg::SellItem {
        shop_id: String::new(),
        npc_id: String::new(),
        bag_slot: 1000,
        quantity: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// Windows DropItem destroys the selected whole stack and never creates a
/// player-authored floor item.
#[tokio::test]
async fn economy_drop_item_discards_without_floor_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco6", "买卖己").await;
    // Buy an item, then drop it
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 1,
    })
    .await;
    let discard_guard = c.expect_bag_guard(0).await;
    c.send(C2sMsg::DropItem {
        discard_guard,
        bag_slot: 0,
        quantity: 1,
    })
    .await;
    let mut got_inventory = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::FloorItem { appeared: true, .. }) => {
                panic!("ordinary Windows discard must not create a floor item")
            }
            Some(S2cMsg::Inventory { inv, .. }) => {
                assert!(inv.bag[0].is_none());
                got_inventory = true;
                break;
            }
            Some(S2cMsg::Kick { .. }) => panic!("DropItem should not Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got_inventory,
        "DropItem should return the updated inventory"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// DropItem on invalid slot → no crash.
#[tokio::test]
async fn economy_drop_invalid_slot_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eco7", "买卖庚").await;
    c.send(C2sMsg::DropItem {
        discard_guard: 0,
        bag_slot: u16::MAX,
        quantity: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
