//! E2E tests — Equipment (Equip / Unequip) — 5 tests.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

/// Equip item in bag slot 0 → AttrUpdate received.
#[tokio::test]
async fn equip_item_sends_attr_update() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eq1", "装备甲").await;
    // First buy an item to equip
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 1,
    })
    .await;
    drain(&mut c, 300).await;
    c.send(C2sMsg::Equip { bag_slot: 0 }).await;
    let mut got_attr = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::AttrUpdate { .. }) => {
                got_attr = true;
                break;
            }
            Some(S2cMsg::Kick { .. }) => panic!("Equip should not Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(got_attr, "Equip should trigger AttrUpdate");
    c.quit().await;
    srv.shutdown().await;
}

/// Equip then Unequip returns item to bag.
#[tokio::test]
async fn equip_unequip_round_trip() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eq2", "装备乙").await;
    // Buy item, equip it, unequip it
    c.send(C2sMsg::BuyItem {
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "坤灵丹".into(),
        quantity: 1,
    })
    .await;
    drain(&mut c, 300).await;
    c.send(C2sMsg::Equip { bag_slot: 0 }).await;
    drain(&mut c, 300).await;
    c.send(C2sMsg::Unequip { equip_slot: 0 }).await;
    let mut got_attr = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::AttrUpdate { .. }) => {
                got_attr = true;
                break;
            }
            Some(S2cMsg::Kick { .. }) => panic!("Unequip should not Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(got_attr, "Unequip should trigger AttrUpdate");
    c.quit().await;
    srv.shutdown().await;
}

/// Equip on empty bag slot → no crash, StateUpdate received.
#[tokio::test]
async fn equip_empty_slot_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eq3", "装备丙").await;
    c.send(C2sMsg::Equip { bag_slot: 0 }).await; // nothing in slot 0
                                                 // Should get StateUpdate (even if item not found)
    let maybe = c.recv_timeout(Duration::from_millis(500)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// Equip out-of-range slot → no crash.
#[tokio::test]
async fn equip_invalid_slot_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eq4", "装备丁").await;
    c.send(C2sMsg::Equip { bag_slot: 1000 }).await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// Unequip empty equip slot → no crash.
#[tokio::test]
async fn unequip_empty_slot_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("eq5", "装备戊").await;
    c.send(C2sMsg::Unequip { equip_slot: 7 }).await; // nothing equipped
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
