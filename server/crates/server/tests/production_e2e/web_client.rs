//! Web text client over the production server (2026-11-17 web design):
//! a web login is a normal game login, the newer login takes over the live
//! session of the same account, and self/friends see 客户端在线/网页端在线.

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/social-two-nearby.world.json");
const PASSWORD: &str = "web-client-password";
const ACCOUNT_A: &str = "browser-social-account-a";
const ACCOUNT_B: &str = "browser-social-account-b";
const TAKEN_OVER: &str = "您的帐号已在别处登录";

/// Log in from `kind`, select `character`, and return the client together
/// with its own presence from the login world snapshot.
async fn login_as(
    server: &ProductionServer,
    account: &str,
    character: &str,
    kind: ClientKind,
) -> Result<(ProductionClient, ClientKind)> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: kind,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == character) => {}
        other => return Err(anyhow!("{character}: unexpected login reply {other:?}")),
    }
    client
        .send(C2sMsg::SelectChar {
            name: character.into(),
        })
        .await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    let own = ClientKind::from_u8(client.receive_snapshot_online_client().await?);
    Ok((client, own))
}

async fn expect_friend_client(
    client: &mut ProductionClient,
    friend: &str,
    kind: ClientKind,
) -> Result<()> {
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::FriendList { friends } if friends.iter().any(|entry| {
                entry.name == friend && entry.online && entry.online_client == kind
            }))
        })
        .await
        .map(|_| ())
}

async fn expect_taken_over(client: &mut ProductionClient) -> Result<()> {
    client
        .receive_until(|message| matches!(message, S2cMsg::Kick { reason } if reason == TAKEN_OVER))
        .await
        .map(|_| ())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_login_enters_the_world_as_a_normal_client() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;

    // Act
    let (mut web, own) = login_as(&server, ACCOUNT_B, "社交乙", ClientKind::Web).await?;

    // Assert
    assert_eq!(own, ClientKind::Web);
    assert_eq!(own.presence_label(), "网页端在线");
    // The full in-world projection follows the baseline, including the
    // 仙侣助手 state that the web 挂机 screen drives.
    web.receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;
    web.receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    drop(web);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_desktop_web_desktop_takeover_updates_the_presence_indicator() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let (mut alpha, _) = login_as(&server, ACCOUNT_A, "社交甲", ClientKind::Desktop).await?;
    let (mut desktop, desktop_own) =
        login_as(&server, ACCOUNT_B, "社交乙", ClientKind::Desktop).await?;
    alpha
        .send(C2sMsg::FriendAdd {
            name: "社交乙".into(),
        })
        .await?;
    desktop
        .receive_until(|message| {
            matches!(message, S2cMsg::FriendInvitation { requester, active: true }
                if requester == "社交甲")
        })
        .await?;
    desktop
        .send(C2sMsg::FriendDecision {
            requester: "社交甲".into(),
            accept: true,
        })
        .await?;
    expect_friend_client(&mut alpha, "社交乙", ClientKind::Desktop).await?;

    // Act: the web login takes over the desktop session ...
    let (mut web, web_own) = login_as(&server, ACCOUNT_B, "社交乙", ClientKind::Web).await?;
    expect_taken_over(&mut desktop).await?;
    expect_friend_client(&mut alpha, "社交乙", ClientKind::Web).await?;
    // ... and a desktop login takes it back.
    let (_desktop_again, desktop_again_own) =
        login_as(&server, ACCOUNT_B, "社交乙", ClientKind::Desktop).await?;
    expect_taken_over(&mut web).await?;
    expect_friend_client(&mut alpha, "社交乙", ClientKind::Desktop).await?;

    // Assert
    assert_eq!(
        [desktop_own, web_own, desktop_again_own],
        [ClientKind::Desktop, ClientKind::Web, ClientKind::Desktop]
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_legacy_client_takes_over_and_its_kicked_reconnect_is_refused() -> Result<()> {
    // Arrange: a live web session, then a shipped 0.3.0-style login.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let (mut web, _) = login_as(&server, ACCOUNT_B, "社交乙", ClientKind::Web).await?;
    let legacy_login = || C2sMsg::Login {
        account: ACCOUNT_B.into(),
        password: PASSWORD.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Unspecified,
        locale: Default::default(),
    };
    let mut legacy = server.connect().await?;

    // Act
    legacy.send(legacy_login()).await?;
    let reply = legacy
        .receive_until(|message| {
            matches!(message, S2cMsg::LoginOk { .. } | S2cMsg::LoginFail { .. })
        })
        .await?;
    let kicked = web
        .receive_until(|message| matches!(message, S2cMsg::Kick { reason } if reason == TAKEN_OVER))
        .await;
    let mut bounce = server.connect().await?;
    bounce.send(legacy_login()).await?;
    let bounce_reply = bounce.receive().await?;

    // Assert
    assert!(matches!(reply, S2cMsg::LoginOk { .. }), "{reply:?}");
    assert!(kicked.is_ok(), "the web session is kicked");
    assert!(
        matches!(&bounce_reply, S2cMsg::LoginFail { reason } if reason == "您要登录的帐号已经在线"),
        "a legacy login right after the takeover cannot kick it back: {bounce_reply:?}"
    );
    server.shutdown().await
}

/// Source `KmNpc::OnRun` duration for one path segment at `speed`
/// (`speed * 2` px per 40 ms tick on X, `speed` on Y), plus a margin.
fn segment_duration(from: (i32, i32), to: (i32, i32), speed: u8) -> std::time::Duration {
    let speed = i32::from(speed.max(1));
    let ticks_x = ((from.0 - to.0).abs() + 2 * speed - 1) / (2 * speed);
    let ticks_y = ((from.1 - to.1).abs() + speed - 1) / speed;
    std::time::Duration::from_millis(40 * ticks_x.max(ticks_y) as u64 + 40)
}

fn in_talk_range(at: (i32, i32), npc: (i32, i32)) -> bool {
    (at.0 - npc.0).abs() < 200 && (at.1 - npc.1).abs() < 100
}

/// The web text client's 前往 + 对话: an in-band `C2sPathRequest` from a
/// web session, the Run / per-waypoint Move checkpoints at the published
/// speed, Stand, then `C2sTalkToNpc` answered by the NPC's dialogue.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_client_walks_an_in_band_path_and_talks_to_an_npc() -> Result<()> {
    use xlqy3_shared::models::EntityInteraction;

    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut web = server.connect().await?;
    web.send(C2sMsg::Login {
        account: ACCOUNT_B.into(),
        password: PASSWORD.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: Default::default(),
    })
    .await?;
    web.receive_until(|message| matches!(message, S2cMsg::LoginOk { .. }))
        .await?;
    web.send(C2sMsg::SelectChar {
        name: "社交乙".into(),
    })
    .await?;
    let (map, start, npcs) = match web
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap {
            map_id, x, y, npcs, ..
        } => (map_id, (i32::from(x), i32::from(y)), npcs),
        _ => unreachable!(),
    };
    let speed = match web
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    {
        S2cMsg::StateUpdate { speed, .. } => speed,
        _ => unreachable!(),
    };
    let distance = |npc: &&xlqy3_shared::models::NpcView| {
        (i32::from(npc.x) - start.0).pow(2) + (i32::from(npc.y) - start.1).pow(2)
    };
    let npc = npcs
        .iter()
        .filter(|npc| npc.interaction == EntityInteraction::Talk && !npc.name.is_empty())
        .filter(|npc| !in_talk_range(start, (i32::from(npc.x), i32::from(npc.y))))
        .min_by_key(distance)
        .ok_or_else(|| anyhow!("no talkable NPC around {map} {start:?}"))?
        .clone();
    let target = (i32::from(npc.x), i32::from(npc.y));

    // Act: 前往 — the shared planner's in-band path request, then the walk.
    web.send(C2sMsg::PathRequest {
        request_id: 1,
        map: map.clone(),
        start_x: start.0 as u16,
        start_y: start.1 as u16,
        end_x: npc.x,
        end_y: npc.y,
        mounted: false,
        strict_source: false,
    })
    .await?;
    let waypoints = web
        .receive_path_reply(1)
        .await?
        .ok_or_else(|| anyhow!("no path to {} at {target:?}", npc.name))?;
    web.send(C2sMsg::Run {
        x: start.0 as u16,
        y: start.1 as u16,
        dest_x: npc.x,
        dest_y: npc.y,
        speed,
    })
    .await?;
    let mut at = start;
    for point in waypoints {
        if in_talk_range(at, target) {
            break;
        }
        tokio::time::sleep(segment_duration(at, point, speed)).await;
        web.send(C2sMsg::Move {
            dest_x: point.0 as u16,
            dest_y: point.1 as u16,
        })
        .await?;
        match web
            .receive_until(|message| matches!(message, S2cMsg::MoveResult { .. }))
            .await?
        {
            S2cMsg::MoveResult { accepted: true, .. } => at = point,
            other => return Err(anyhow!("checkpoint {point:?} refused: {other:?}")),
        }
    }
    web.send(C2sMsg::Stand {
        x: at.0 as u16,
        y: at.1 as u16,
        direction: 0,
        appearance_action: 0,
        contact_name: String::new(),
    })
    .await?;
    web.send(C2sMsg::TalkToNpc {
        npc_id: npc.id.clone(),
    })
    .await?;
    let reply = web
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode { .. } | S2cMsg::TaskPanel { .. }
            )
        })
        .await?;

    // Assert
    assert!(
        in_talk_range(at, target),
        "{at:?} vs {} {target:?}",
        npc.name
    );
    assert!(
        matches!(
            reply,
            S2cMsg::DialogueNode { .. } | S2cMsg::TaskPanel { .. }
        ),
        "{reply:?}"
    );
    drop(web);
    server.shutdown().await
}
