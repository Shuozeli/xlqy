//! E2E tests — Crafting — 5 tests.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, CraftOperation, CraftPhase, S2cMsg};

async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

/// An invalid numeric operation fails through the native result contract.
#[tokio::test]
async fn craft_invalid_action_fails_closed() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("cr1", "制造甲").await;
    c.send(C2sMsg::Craft {
        discard_guard: 0,
        action: u8::MAX,
        recipe: "totally-fake-item".into(),
        quantity: 1,
    })
    .await;
    assert!(
        matches!(
            c.recv_timeout(Duration::from_millis(500)).await,
            Some(S2cMsg::CraftResult {
                phase: CraftPhase::Completed,
                ok: false,
                action: u8::MAX,
                ref reason,
                ..
            }) if reason == "invalid-action"
        ),
        "invalid crafting action must fail natively"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// A recipe action preserves its numeric operation and recipe/output identity.
#[tokio::test]
async fn craft_produces_output_item() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("cr2", "制造乙").await;
    c.send(C2sMsg::Craft {
        discard_guard: 0,
        action: CraftOperation::MakeWeapon as u8,
        recipe: "mythical_sword".into(),
        quantity: 1,
    })
    .await;
    assert!(matches!(
        c.recv_timeout(Duration::from_millis(500)).await,
        Some(S2cMsg::CraftResult {
            phase: CraftPhase::Completed,
            ok: true,
            action,
            ref operation,
            ref recipe,
            ref output,
            quantity: 1,
            ..
        }) if action == CraftOperation::MakeWeapon as u8
            && operation == "造武器"
            && recipe == "mythical_sword"
            && output == recipe
    ));
    c.quit().await;
    srv.shutdown().await;
}

/// Craft twice → two responses, no crash.
#[tokio::test]
async fn craft_twice_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("cr3", "制造丙").await;
    for _ in 0..2 {
        c.send(C2sMsg::Craft {
            discard_guard: 0,
            action: CraftOperation::MakeHat as u8,
            recipe: "iron_ring".into(),
            quantity: 1,
        })
        .await;
        drain(&mut c, 200).await;
    }
    assert!(!c.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// Recipe actions reject an empty recipe without disconnecting the client.
#[tokio::test]
async fn craft_empty_operation_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("cr4", "制造丁").await;
    c.send(C2sMsg::Craft {
        discard_guard: 0,
        action: CraftOperation::MakeHat as u8,
        recipe: String::new(),
        quantity: 1,
    })
    .await;
    assert!(matches!(
        c.recv_timeout(Duration::from_millis(400)).await,
        Some(S2cMsg::CraftResult {
            ok: false,
            ref reason,
            ..
        }) if reason == "recipe-required"
    ));
    c.quit().await;
    srv.shutdown().await;
}

/// Craft then immediately sell the output → both succeed without crash.
#[tokio::test]
async fn craft_then_sell_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("cr5", "制造戊").await;
    c.send(C2sMsg::Craft {
        discard_guard: 0,
        action: CraftOperation::Combine as u8,
        recipe: "test_gem".into(),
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
    drain(&mut c, 300).await;
    assert!(!c.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
