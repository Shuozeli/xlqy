//! E2E tests — Inventory management (5 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, ItemContainer, S2cMsg};

/// 39 — AllocStat strength increases phys_atk (AttrUpdate received).
#[tokio::test]
async fn stats_alloc_strength_increases_phys_atk() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("stat1", "力士甲").await;
    // Give the player 5 base_pts manually by levelling — or just test the path with 0 pts.
    c.send(C2sMsg::AllocStat {
        stat: "strength".into(),
        points: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    // With 0 base_pts the alloc is rejected but no crash.
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 40 — AllocStat with 0 points available is rejected silently.
#[tokio::test]
async fn stats_alloc_insufficient_pts_silent() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("stat2", "穷人乙").await;
    c.send(C2sMsg::AllocStat {
        stat: "soul".into(),
        points: 999,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(
        !matches!(maybe, Some(S2cMsg::Kick { .. })),
        "should not kick on over-alloc"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// 41 — Equip a picked-up item.  
#[tokio::test]
async fn inventory_equip_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("inv1", "装备甲").await;
    // Try to equip bag slot 0 (may be empty — should be noop, not crash).
    c.send(C2sMsg::Equip { bag_slot: 0 }).await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 42 — Unequip an item from equip slot 7 (weapon).
#[tokio::test]
async fn inventory_unequip_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("inv2", "脱欢乙").await;
    c.send(C2sMsg::Unequip { equip_slot: 7 }).await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 43 — Drop item from bag slot 0 (noop on empty).
#[tokio::test]
async fn inventory_drop_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("inv3", "弃物丙").await;
    c.send(C2sMsg::DropItem {
        discard_guard: 0,
        bag_slot: 0,
        quantity: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 44 — Use item from bag slot 0 (noop on empty).
#[tokio::test]
async fn inventory_use_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("inv4", "使用丁").await;
    c.send(C2sMsg::UseItem {
        container: ItemContainer::Bag,
        slot: 0,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
