//! Web 注册 → 创建角色 → enter the world over the production server, with
//! the 网页端在线 indicator and the map-exit markers of the spawn map.

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};

use crate::support::{ProductionServer, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/social-two-nearby.world.json");
const PASSWORD: &str = "web-register-password";
const NEW_ACCOUNT: &str = "web-register-new";
const NEW_CHARACTER: &str = "网页新人";
/// An offline fixture account that already exists.
const EXISTING_ACCOUNT: &str = "browser-social-account-a";

fn register(account: &str) -> C2sMsg {
    C2sMsg::Register {
        account: account.into(),
        password: PASSWORD.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: Default::default(),
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_registration_creates_a_character_and_enters_the_world() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut web = server.connect().await?;

    // Act
    web.send(register(NEW_ACCOUNT)).await?;
    let login = web.receive().await?;
    web.send(C2sMsg::CreateChar {
        name: NEW_CHARACTER.into(),
        gender: 1,
        portrait: 0,
        profession: 2,
    })
    .await?;
    let created = web
        .receive_until(|message| matches!(message, S2cMsg::CreateCharResult { .. }))
        .await?;
    let entered = web
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    let (own, snapshot_portals) = web.receive_snapshot_presence_and_portals().await?;
    let mut again = server.connect().await?;
    again.send(register(EXISTING_ACCOUNT)).await?;
    let duplicate = again.receive().await?;

    // Assert
    match login {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected registration reply {other:?}")),
    }
    assert!(
        matches!(created, S2cMsg::CreateCharResult { ok: true, .. }),
        "create refused: {created:?}"
    );
    let S2cMsg::EnterMap {
        map_id, portals, ..
    } = entered
    else {
        unreachable!();
    };
    assert_eq!(map_id, "杭州城");
    assert!(portals.iter().any(|portal| portal.to == "天目山"));
    assert_eq!(
        snapshot_portals,
        portals
            .iter()
            .map(|portal| portal.to.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(ClientKind::from_u8(own), ClientKind::Web);
    assert!(
        matches!(&duplicate, S2cMsg::LoginFail { reason } if reason == "该帐号已经存在"),
        "duplicate registration: {duplicate:?}"
    );
    drop((web, again));
    server.shutdown().await
}
