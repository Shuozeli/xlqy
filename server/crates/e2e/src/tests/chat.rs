//! E2E tests — Chat (2 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 70 — Chat message is broadcast to all clients on the same map.
#[tokio::test]
async fn chat_broadcast_to_map() {
    let srv = TestServer::spawn().await;
    let mut ca = TestClient::connect(srv.port).await;
    let mut cb = TestClient::connect(srv.port).await;
    tokio::join!(
        ca.enter_game("chat1a", "说话甲"),
        cb.enter_game("chat1b", "听者乙"),
    );
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Player A sends chat.
    ca.send(C2sMsg::Chat {
        channel: 1,
        text: "大家好".into(),
        to: String::new(),
        show: String::new(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Player B should receive it via map broadcast.
    let b_got = cb.received.iter().any(|m| {
        if let S2cMsg::Chat { text, .. } = m {
            text.contains("大家好")
        } else {
            false
        }
    });
    // Also drain one more message.
    let maybe_b = cb.recv_timeout(Duration::from_millis(300)).await;
    let b_got2 = maybe_b.as_ref().map_or(false, |m| {
        if let S2cMsg::Chat { text, .. } = m {
            text.contains("大家好")
        } else {
            false
        }
    });
    assert!(
        b_got || b_got2,
        "Player B should receive Player A's chat message"
    );

    ca.quit().await;
    cb.quit().await;
    srv.shutdown().await;
}

/// 71 — Chat to self (echo) is received by sender.
#[tokio::test]
async fn chat_echo_to_sender() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("chat2", "自言丙").await;
    c.send(C2sMsg::Chat {
        channel: 1,
        text: "独自说".into(),
        to: String::new(),
        show: String::new(),
    })
    .await;
    let chat_back = c
        .expect(|m| {
            if let S2cMsg::Chat { text, .. } = m {
                text.contains("独自说")
            } else {
                false
            }
        })
        .await;
    assert!(matches!(chat_back, S2cMsg::Chat { .. }));
    c.quit().await;
    srv.shutdown().await;
}
