//! Connection resilience over the production server binary: a link that
//! dies without a FIN must not lock its account out, a newer login of the
//! same account gets in quickly with the old session's state saved, and a
//! client resumes its character after a server restart.

use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};

use crate::support::{ProductionClient, ProductionServer, SilentLink, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/social-two-nearby.world.json");
const PASSWORD: &str = "reconnect-password";
const ACCOUNT: &str = "browser-social-account-a";
const CHARACTER: &str = "社交甲";
/// A newer login must replace a dead session of its account within this.
const TAKEOVER_BUDGET: Duration = Duration::from_secs(3);

async fn log_in(client: &mut ProductionClient) -> Result<()> {
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Desktop,
            locale: Default::default(),
        })
        .await?;
    expect_lobby(client).await
}

async fn resume(client: &mut ProductionClient, token: &str) -> Result<()> {
    client
        .send(C2sMsg::Resume {
            token: token.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Desktop,
            locale: Default::default(),
        })
        .await?;
    expect_lobby(client).await
}

/// The resume token the server issues right after a password login.
async fn issued_token(client: &mut ProductionClient) -> Result<String> {
    let frame = client
        .receive_frame_until(|frame| xlqy3_shared::resume::frame_token(frame).is_some())
        .await?;
    Ok(xlqy3_shared::resume::frame_token(&frame).expect("token frame"))
}

async fn expect_lobby(client: &mut ProductionClient) -> Result<()> {
    match client
        .receive_until_with_timeout(Duration::from_secs(15), |message| {
            matches!(message, S2cMsg::LoginOk { .. } | S2cMsg::LoginFail { .. })
        })
        .await?
    {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == CHARACTER) => Ok(()),
        other => Err(anyhow!("unexpected login reply {other:?}")),
    }
}

/// Select the character and return its entry position.
async fn enter_world(client: &mut ProductionClient) -> Result<(u16, u16)> {
    client
        .send(C2sMsg::SelectChar {
            name: CHARACTER.into(),
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap { x, y, .. } => Ok((x, y)),
        _ => unreachable!(),
    }
}

/// Walk one accepted step away from `start`; returns the new position.
async fn step_away(
    client: &mut ProductionClient,
    start: (u16, u16),
    speed: u8,
) -> Result<(u16, u16)> {
    let (start_x, start_y) = start;
    client
        .send(C2sMsg::Run {
            x: start_x,
            y: start_y,
            dest_x: start_x.saturating_add(32),
            dest_y: start_y,
            speed,
        })
        .await?;
    for offset in [1_i32, -1, 2, -2, 4, -4, 8, -8, 16, -16] {
        let candidate_x = (i32::from(start_x) + offset).clamp(0, i32::from(u16::MAX)) as u16;
        client
            .send(C2sMsg::Move {
                dest_x: candidate_x,
                dest_y: start_y,
            })
            .await?;
        if let S2cMsg::MoveResult {
            x,
            y,
            accepted: true,
        } = client
            .receive_until(|message| matches!(message, S2cMsg::MoveResult { .. }))
            .await?
        {
            if (x, y) != start {
                return Ok((x, y));
            }
        }
    }
    Err(anyhow!("no nearby position was accepted"))
}

/// The login burst's speed, then its gold and 天眼符 count.
async fn login_state(client: &mut ProductionClient) -> Result<(u8, u64, u32)> {
    let speed = match client
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    {
        S2cMsg::StateUpdate { speed, .. } => speed,
        _ => unreachable!(),
    };
    let (gold, charms) = match client
        .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
        .await?
    {
        S2cMsg::Inventory { inv, gold, .. } => {
            let charms = inv
                .bag
                .iter()
                .flatten()
                .filter(|item| item.name == "天眼符")
                .map(|item| u32::from(item.quantity))
                .sum();
            (gold, charms)
        }
        _ => unreachable!(),
    };
    Ok((speed, gold, charms))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_login_replaces_a_half_open_session_quickly_and_keeps_its_state() -> Result<()> {
    // Arrange: A plays through a relay, walks a step, then its link dies
    // without a FIN (the relay stops reading and forwarding, sockets stay).
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let link = SilentLink::start(server.ws_plain_addr).await?;
    let mut old = ProductionClient::connect_to(link.address).await?;
    log_in(&mut old).await?;
    let start = enter_world(&mut old).await?;
    let (speed, gold_before, charms_before) = login_state(&mut old).await?;
    let moved = step_away(&mut old, start, speed).await?;
    link.go_silent();
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Act: the same player logs in again on a fresh link.
    let started = Instant::now();
    let mut new = server.connect().await?;
    log_in(&mut new).await?;
    let admitted_after = started.elapsed();
    let position = enter_world(&mut new).await?;
    let (_, gold_after, charms_after) = login_state(&mut new).await?;

    // Assert
    assert!(
        admitted_after < TAKEOVER_BUDGET,
        "the newer login waited {admitted_after:?} for the dead session"
    );
    assert_eq!(position, moved, "the dead session's last position was saved");
    assert_eq!(
        (gold_after, charms_after),
        (gold_before, charms_before),
        "no gold or item was lost or duplicated"
    );
    drop((old, new, link));
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_client_resumes_its_character_after_a_graceful_restart() -> Result<()> {
    // Arrange: a password login hands out a resume token; the player walks.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut client = server.connect().await?;
    log_in(&mut client).await?;
    let token = issued_token(&mut client).await?;
    let start = enter_world(&mut client).await?;
    let (speed, gold_before, charms_before) = login_state(&mut client).await?;
    let moved = step_away(&mut client, start, speed).await?;

    // Act: a deploy stops the process (SIGTERM) and starts the new one; the
    // client then logs in again with only its in-memory token.
    let (server, exit) = server.graceful_restart().await?;
    let closed = client
        .receive_until_with_timeout(Duration::from_secs(2), |_| false)
        .await
        .unwrap_err()
        .to_string();
    let mut resumed = server.connect().await?;
    resume(&mut resumed, &token).await?;
    let position = enter_world(&mut resumed).await?;
    let (_, gold_after, charms_after) = login_state(&mut resumed).await?;

    // Assert
    assert!(exit.success(), "a graceful stop exits cleanly: {exit:?}");
    assert!(
        closed.contains("Restart") || closed.contains("1012"),
        "the client was told the server restarts: {closed}"
    );
    assert_eq!(position, moved, "the stop saved the last position");
    assert_eq!((gold_after, charms_after), (gold_before, charms_before));
    drop((client, resumed));
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_newer_password_login_revokes_the_old_resume_token() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut first = server.connect().await?;
    log_in(&mut first).await?;
    let old_token = issued_token(&mut first).await?;
    drop(first);
    let mut second = server.connect().await?;
    log_in(&mut second).await?;
    let new_token = issued_token(&mut second).await?;
    drop(second);

    // Act
    let mut stale = server.connect().await?;
    let refused = resume(&mut stale, &old_token).await.unwrap_err().to_string();
    let mut current = server.connect().await?;
    let accepted = resume(&mut current, &new_token).await;

    // Assert
    assert!(refused.contains("登录已失效，请重新登录"), "{refused}");
    assert!(accepted.is_ok(), "the newest token still resumes: {accepted:?}");
    drop((stale, current));
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_forgotten_login_no_longer_resumes() -> Result<()> {
    // Arrange: 记住登录状态 unchecked on the login screen sends the stored
    // token back on a short-lived connection.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut first = server.connect().await?;
    log_in(&mut first).await?;
    let token = issued_token(&mut first).await?;
    drop(first);

    // Act
    let mut forget = server.connect().await?;
    forget
        .send(C2sMsg::RevokeResume {
            token: token.clone(),
        })
        .await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(forget);
    let mut stale = server.connect().await?;
    let refused = resume(&mut stale, &token).await.unwrap_err().to_string();

    // Assert
    assert!(refused.contains("登录已失效，请重新登录"), "{refused}");
    drop(stale);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn forgetting_the_login_in_game_revokes_it() -> Result<()> {
    // Arrange: 切换账号, or unticking 记住登录状态, while playing: the client
    // sends the stored token on its open game socket.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut playing = server.connect().await?;
    log_in(&mut playing).await?;
    let token = issued_token(&mut playing).await?;
    enter_world(&mut playing).await?;

    // Act
    playing
        .send(C2sMsg::RevokeResume {
            token: token.clone(),
        })
        .await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(playing);
    let mut stale = server.connect().await?;
    let refused = resume(&mut stale, &token).await.unwrap_err().to_string();

    // Assert
    assert!(refused.contains("登录已失效，请重新登录"), "{refused}");
    drop(stale);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn quitting_the_game_keeps_the_remembered_login() -> Result<()> {
    // Arrange: 退出游戏 saves the character and closes the connection.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut first = server.connect().await?;
    log_in(&mut first).await?;
    let token = issued_token(&mut first).await?;
    enter_world(&mut first).await?;
    first.send(C2sMsg::Quit).await?;
    let _ = first
        .receive_until_with_timeout(Duration::from_secs(5), |_| false)
        .await;
    drop(first);

    // Act: the next game start logs in with the stored token.
    let mut next = server.connect().await?;
    let resumed = resume(&mut next, &token).await;

    // Assert
    assert!(resumed.is_ok(), "the kept token still logs in: {resumed:?}");
    drop(next);
    server.shutdown().await
}

/// A client released before the engine envelope offers no `eng1`: it gets
/// the original game's outdated-client refusal, in the plain protocol it
/// reads, and the link closes (stage 4-3).
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_tells_a_client_without_the_engine_envelope_to_update() -> Result<()> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let (mut old_client, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/ws", server.ws_plain_addr)).await?;

    // Act
    let login = C2sMsg::Login {
        account: ACCOUNT.into(),
        password: PASSWORD.into(),
        version: 1,
        client_kind: ClientKind::Desktop,
        locale: Default::default(),
    };
    old_client
        .send(Message::Binary(
            xlqy3_shared::encode::encode_c2s(&login).into(),
        ))
        .await?;
    let mut received = Vec::new();
    while let Some(message) =
        tokio::time::timeout(Duration::from_secs(10), old_client.next()).await?
    {
        match message? {
            Message::Ping(_) | Message::Pong(_) => continue,
            Message::Close(frame) => {
                received.push(format!(
                    "close {}",
                    frame.map(|f| u16::from(f.code)).unwrap_or(0)
                ));
                break;
            }
            Message::Binary(bytes) => match xlqy3_shared::encode::decode_s2c(&bytes)? {
                S2cMsg::LoginFail { reason } => received.push(reason),
                other => return Err(anyhow!("unexpected message {other:?}")),
            },
            other => return Err(anyhow!("unexpected frame {other:?}")),
        }
    }

    // Assert
    assert_eq!(received, ["客户端版本已经过期，请更新客户端", "close 1008"]);
    Ok(())
}

/// A command sent outside its phase (here chat before logging in) closes
/// the connection (stage 2c-2): the shipped clients never send one.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_closes_a_connection_that_sends_a_command_out_of_its_phase() -> Result<()> {
    use tokio_tungstenite::tungstenite::Message;

    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut client =
        crate::support::engine_ws::connect(&format!("ws://{}/ws", server.ws_plain_addr)).await?;

    // Act
    let chat = C2sMsg::Chat {
        channel: xlqy3_shared::chat_channel::NEAR,
        to: String::new(),
        text: "too early".into(),
    };
    client
        .send(Message::Binary(
            xlqy3_shared::encode::encode_c2s(&chat).into(),
        ))
        .await?;
    let mut closed = false;
    while let Some(message) = tokio::time::timeout(Duration::from_secs(10), client.next()).await? {
        match message {
            Ok(Message::Close(_)) | Err(_) => {
                closed = true;
                break;
            }
            Ok(_) => continue,
        }
    }

    // Assert
    assert!(
        closed,
        "the server kept a connection that sent chat before logging in"
    );
    Ok(())
}

/// The server's answer to a password login on a fresh connection.
async fn password_reply(server: &ProductionServer, password: &str) -> Result<S2cMsg> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::LoginOk { .. } | S2cMsg::LoginFail { .. })
        })
        .await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn repeated_wrong_passwords_make_the_next_login_wait_but_not_a_resume() -> Result<()> {
    // Arrange: the count follows the player over new connections.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut playing = server.connect().await?;
    log_in(&mut playing).await?;
    let token = issued_token(&mut playing).await?;
    drop(playing);
    for _ in 0..5 {
        let reply = password_reply(&server, "wrong-password").await?;
        assert!(
            matches!(&reply, S2cMsg::LoginFail { reason } if reason == "你要登录的帐号密码有误"),
            "{reply:?}"
        );
    }

    // Act
    let waiting = password_reply(&server, PASSWORD).await?;
    let mut reconnecting = server.connect().await?;
    let resumed = resume(&mut reconnecting, &token).await;

    // Assert
    assert!(
        matches!(&waiting, S2cMsg::LoginFail { reason } if reason == "密码输错次数太多，请1分钟后再试"),
        "{waiting:?}"
    );
    assert!(resumed.is_ok(), "an automatic reconnect is not limited: {resumed:?}");
    drop(reconnecting);
    server.shutdown().await
}
