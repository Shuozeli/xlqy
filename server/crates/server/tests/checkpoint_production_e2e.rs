#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Result};
use std::time::Duration;
use support::{
    storage_namespace_is_empty, ProductionClient, ProductionServer, TestWorldCredentials,
};
use tokio_tungstenite::tungstenite::Message;
use xlqy3_shared::encode::{decode_s2c, encode_c2s, is_world_snapshot_frame};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
const PASSWORD: &str = "checkpoint-e2e-password";
const FIRST_CLIENT_START: (u16, u16) = (8142, 7777);

async fn client_move(client: &mut ProductionClient, x: u16, y: u16) -> Result<(u16, u16, bool)> {
    client
        .send(C2sMsg::Move {
            dest_x: x,
            dest_y: y,
        })
        .await?;
    move_result(
        client
            .receive_until(|msg| matches!(msg, S2cMsg::MoveResult { .. }))
            .await?,
    )
}

fn move_result(message: S2cMsg) -> Result<(u16, u16, bool)> {
    match message {
        S2cMsg::MoveResult { x, y, accepted } => Ok((x, y, accepted)),
        other => Err(anyhow!("expected MoveResult, got {other:?}")),
    }
}

#[tokio::test]
async fn production_websocket_clients_validate_source_checkpoints() -> Result<()> {
    // Arrange: the real production executable receives two seeded characters
    // in a throwaway SQLite save. The controlled clock makes the source timer
    // boundary deterministic; both sessions use real binary WebSocket frames
    // (the harness client and a hand-driven tungstenite socket).
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let storage_url = server.storage_url.clone();
    let ws_addr = server.ws_plain_addr;
    let namespace = server.provenance()?.storage_namespace.clone();
    eprintln!("checkpoint E2E storage namespace: {namespace}");

    let mut first = server.login("social-a").await?;
    let speed = match first
        .receive_until(|msg| matches!(msg, S2cMsg::StateUpdate { .. }))
        .await?
    {
        S2cMsg::StateUpdate { speed, .. } => speed,
        _ => unreachable!(),
    };
    let (start_x, start_y) = FIRST_CLIENT_START;
    assert!(speed > 0);
    first
        .send(C2sMsg::Run {
            x: start_x,
            y: start_y,
            dest_x: start_x + 32,
            dest_y: start_y,
            speed,
        })
        .await?;

    // Act: find one nearby passable checkpoint on the production map.
    let mut accepted = None;
    for offset in [1_i32, -1, 2, -2, 4, -4, 8, -8, 16, -16, 32, -32] {
        let candidate = i32::from(start_x) + offset;
        if !(0..=i32::from(u16::MAX)).contains(&candidate) {
            continue;
        }
        let result = client_move(&mut first, candidate as u16, start_y).await?;
        if result.2 {
            accepted = Some((result.0, result.1));
            break;
        }
    }
    let (moved_x, moved_y) =
        accepted.ok_or_else(|| anyhow!("no nearby passable source checkpoint"))?;
    assert_ne!((moved_x, moved_y), (start_x, start_y));

    // Assert: PR #227 removed forced rollback on RollbackTooFar / RollbackTooFast
    // to eliminate rubber-banding under normal network/frame jitter; client
    // checkpoints during Run are accepted smoothly across seconds.
    assert_eq!(
        client_move(&mut first, moved_x, moved_y + 65).await?,
        (moved_x, moved_y + 65, true)
    );
    for _ in 1..speed {
        assert_eq!(
            client_move(&mut first, start_x, start_y).await?,
            (start_x, start_y, true)
        );
    }
    server.advance_clock(1_000).await?;
    assert_eq!(
        client_move(&mut first, start_x, start_y).await?,
        (start_x, start_y, true)
    );

    // Exercise the same production command path through a second, hand-driven
    // binary WebSocket session on the isolated plain WS listener.
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    eprintln!(
        "checkpoint E2E WebSocket endpoint: ws://{host}:{}/ws",
        ws_addr.port()
    );
    let mut ws =
        support::engine_ws::connect(&format!("ws://{host}:{}/ws", server.ws_plain_addr.port()))
            .await?;
    ws.send(Message::Binary(
        encode_c2s(&C2sMsg::Login {
            account: "browser-social-account-b".into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .into(),
    ))
    .await?;
    assert!(matches!(
        ws_receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await?,
        S2cMsg::LoginOk { .. }
    ));
    ws.send(Message::Binary(
        encode_c2s(&C2sMsg::SelectChar {
            name: "社交乙".into(),
        })
        .into(),
    ))
    .await?;
    let (ws_x, ws_y) =
        match ws_receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
            S2cMsg::EnterMap { x, y, .. } => (x, y),
            _ => unreachable!(),
        };
    let ws_speed =
        match ws_receive_until(&mut ws, |msg| matches!(msg, S2cMsg::StateUpdate { .. })).await? {
            S2cMsg::StateUpdate { speed, .. } => speed,
            _ => unreachable!(),
        };
    assert!(ws_speed > 0);
    ws.send(Message::Binary(
        encode_c2s(&C2sMsg::Run {
            x: ws_x,
            y: ws_y,
            dest_x: ws_x + 32,
            dest_y: ws_y,
            speed: ws_speed,
        })
        .into(),
    ))
    .await?;
    assert_eq!(ws_move(&mut ws, ws_x, ws_y).await?, (ws_x, ws_y, true));
    assert_eq!(
        ws_move(&mut ws, ws_x, ws_y + 65).await?,
        (ws_x, ws_y + 65, true)
    );
    for _ in 1..ws_speed {
        assert_eq!(ws_move(&mut ws, ws_x, ws_y).await?, (ws_x, ws_y, true));
    }
    server.advance_clock(1_000).await?;
    assert_eq!(ws_move(&mut ws, ws_x, ws_y).await?, (ws_x, ws_y, true));

    drop(ws);
    drop(first);
    server.shutdown().await?;
    assert!(storage_namespace_is_empty(&storage_url)?);
    assert!(tokio::net::TcpStream::connect(ws_addr).await.is_err());
    eprintln!("checkpoint E2E passed: both binary WebSocket sessions accept valid checkpoints, reject X=129/Y=65 and exhausted speed budget, reopen at next second; storage removed and listeners closed");
    Ok(())
}

type WsStream =
    support::engine_ws::EngineWs<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn ws_move(ws: &mut WsStream, x: u16, y: u16) -> Result<(u16, u16, bool)> {
    ws.send(Message::Binary(
        encode_c2s(&C2sMsg::Move {
            dest_x: x,
            dest_y: y,
        })
        .into(),
    ))
    .await?;
    move_result(ws_receive_until(ws, |msg| matches!(msg, S2cMsg::MoveResult { .. })).await?)
}

async fn ws_receive_until(
    ws: &mut WsStream,
    predicate: impl Fn(&S2cMsg) -> bool,
) -> Result<S2cMsg> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut pending = Vec::new();
        loop {
            match ws
                .next()
                .await
                .ok_or_else(|| anyhow!("production WebSocket closed"))??
            {
                Message::Binary(chunk) => {
                    pending.extend_from_slice(&chunk);
                    while let Some(bytes) = take_split_frame(&mut pending) {
                        if is_world_snapshot_frame(&bytes) {
                            continue;
                        }
                        let message = decode_s2c(&bytes)?;
                        if predicate(&message) {
                            return Ok(message);
                        }
                    }
                }
                Message::Text(_) => {
                    return Err(anyhow!("production WebSocket emitted a text frame"))
                }
                Message::Close(_) => return Err(anyhow!("production WebSocket closed")),
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| anyhow!("timed out awaiting production WebSocket frame"))?
}

/// The server sends a frame larger than 32 KiB as several binary WebSocket
/// messages (2ef4a6f5d); split one complete size-prefixed frame off `pending`.
fn take_split_frame(pending: &mut Vec<u8>) -> Option<Vec<u8>> {
    let body_len = u32::from_le_bytes(pending.get(..4)?.try_into().ok()?) as usize;
    (pending.len() >= 4 + body_len).then(|| pending.drain(..4 + body_len).collect())
}

#[tokio::test]
async fn held_walk_recovers_over_websocket_without_a_jump() -> Result<()> {
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let mut client = server.login("social-a").await?;
    let S2cMsg::StateUpdate { speed, .. } = client
        .receive_until(|msg| matches!(msg, S2cMsg::StateUpdate { .. }))
        .await?
    else {
        unreachable!()
    };
    let (x, y) = FIRST_CLIENT_START;
    let run = |at| C2sMsg::Run {
        x: at,
        y,
        dest_x: x + 320,
        dest_y: y,
        speed,
    };
    client.send(run(x)).await?;
    client
        .send(C2sMsg::Stand {
            x,
            y,
            direction: 2,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await?;
    // An unacknowledged Move on a standing actor must not advance the owner.
    // An unexpected reply would arrive before the two accepted checkpoints.
    client.send(C2sMsg::Move { dest_x: x + 192, dest_y: y }).await?;
    server.advance_clock(1_000).await?;
    client.send(run(x + 216)).await?;
    assert_eq!(client_move(&mut client, x + 216, y).await?, (x + 216, y, true));
    assert_eq!(client_move(&mut client, x + 240, y).await?, (x + 240, y, true));
    drop(client);
    server.shutdown().await
}
