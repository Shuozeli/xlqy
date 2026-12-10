//! 切磋 / 仇杀 over the production FlatBuffers WebSocket
//! (docs/design/pvp-duel-vendetta.md §5.2/§5.3): two real sessions on the
//! town map 杭州城 (map PK mode 0). Mutual 切磋 lands damage; 仇杀 in town is
//! refused by `IsCanPk`.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::{ActionKind, ActionResultKind, C2sMsg, S2cMsg};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/pvp-duel-town.world.json");
const DEFENDER: &str = "切磋乙";

async fn set_pk_mode(client: &mut ProductionClient, mode: i32) -> Result<()> {
    client.send(C2sMsg::SetPkMode { mode }).await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::PkUpdate { pk, .. } if *pk == mode))
        .await?;
    Ok(())
}

fn hits_defender(message: &S2cMsg) -> bool {
    matches!(message, S2cMsg::ActionResult {
        kind: ActionKind::BasicAttack,
        result: ActionResultKind::Hit | ActionResultKind::Killed,
        target_id,
        damage,
        ..
    } if *target_id == format!("entity/player/{DEFENDER}") && *damage > 0)
}

async fn attack_defender(attacker: &mut ProductionClient) -> Result<()> {
    attacker
        .send(C2sMsg::Attack {
            target_id: format!("entity/player/{DEFENDER}"),
        })
        .await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_mutual_duel_in_town_lands_damage_on_the_other_session() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("pvp-duel")).await?;
    let mut attacker = server.login("pvp-duel-attacker").await?;
    let mut defender = server.login("pvp-duel-defender").await?;
    set_pk_mode(&mut attacker, 1).await?;
    set_pk_mode(&mut defender, 1).await?;

    // Act
    let mut landed = None;
    for _ in 0..6 {
        attack_defender(&mut attacker).await?;
        if let Ok(hit) = defender
            .receive_until_with_timeout(Duration::from_secs(2), hits_defender)
            .await
        {
            landed = Some(hit);
            break;
        }
    }

    // Assert
    ensure!(
        landed.is_some(),
        "mutual 切磋 basic attack never damaged the defender"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_town_feud_is_refused_and_a_second_switch_is_throttled() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("pvp-duel")).await?;
    let mut attacker = server.login("pvp-duel-attacker").await?;
    let mut defender = server.login("pvp-duel-defender").await?;
    set_pk_mode(&mut attacker, 2).await?;
    set_pk_mode(&mut defender, 2).await?;

    // Act
    for _ in 0..3 {
        attack_defender(&mut attacker).await?;
    }
    let damaged = defender
        .receive_until_with_timeout(Duration::from_secs(3), hits_defender)
        .await
        .is_ok();
    attacker.send(C2sMsg::SetPkMode { mode: 0 }).await?;
    let throttled = attacker
        .receive_until(|message| {
            matches!(message, S2cMsg::Chat { text, .. } if text == "每3分钟只能切换一次PK模式")
        })
        .await;

    // Assert
    ensure!(!damaged, "仇杀 in town damaged the defender");
    ensure!(
        throttled.is_ok(),
        "a second switch within 180 s was not refused"
    );
    server.shutdown().await
}
