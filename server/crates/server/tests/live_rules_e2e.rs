#![cfg(feature = "test-world-harness")]

//! A rule file that changes while the production binary runs: the game plays
//! by the new rules without a restart, as often as the file changes.

mod support;

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, ensure, Result};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// The file is read every five seconds.
const LONGEST: Duration = Duration::from_secs(20);

fn world() -> String {
    serde_json::json!({
        "format": "xlqy-test-world",
        "id": "live-rules/one",
        "random_seed": 261230,
        "clock": { "kind": "system" },
        "accounts": [{
            "id": "live-rules-account",
            "password": { "kind": "test-default" },
            "characters": [{
                "id": "live-rules",
                "name": "规则甲",
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 30,
                "ascension": 0,
                "currencies": { "gold": 10_000 },
                "location": { "map": "杭州城", "x": 8142, "y": 7777 }
            }]
        }],
        "guilds": []
    })
    .to_string()
}

fn write_rules(path: &Path, days: u16) -> Result<()> {
    let rules = serde_json::json!({
        "format": "xlqy-trading", "version": 1, "unlock_daily_days": days
    });
    Ok(std::fs::write(path, rules.to_string())?)
}

/// Gives to a guild until the refusal names `days`.
async fn refused_for(client: &mut ProductionClient, days: u16) -> Result<()> {
    let wanted = format!("做完{days}天");
    let deadline = tokio::time::Instant::now() + LONGEST;
    let mut revision = 0;
    let mut heard = String::new();
    while tokio::time::Instant::now() < deadline {
        client
            .send(C2sMsg::GuildDonate {
                client_request_id: 1,
                expected_revision: revision,
                gold: 1,
            })
            .await?;
        let answer = client
            .receive_until(|message| matches!(message, S2cMsg::GuildCommandResult { .. }))
            .await?;
        let S2cMsg::GuildCommandResult {
            ok,
            reason,
            guild_revision,
            ..
        } = answer
        else {
            unreachable!()
        };
        ensure!(!ok, "somebody without a guild gave to one");
        if reason.contains(&wanted) {
            return Ok(());
        }
        revision = guild_revision;
        heard = reason;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    bail!("never heard {wanted:?}, but {heard:?}")
}

#[tokio::test]
async fn a_changed_rule_file_counts_without_a_restart_every_time() -> Result<()> {
    // Arrange
    let name = format!("xlqy-live-rules-{}.json", uuid::Uuid::new_v4().simple());
    let path = std::env::temp_dir().join(name);
    write_rules(&path, 7)?;
    // The only test of this file: nothing else reads the environment.
    std::env::set_var("XLQY_TRADING_RULES", &path);
    let server =
        ProductionServer::spawn_with_world(&world(), TestWorldCredentials::new("live-password"))
            .await?;
    let mut client = server.login("live-rules").await?;
    refused_for(&mut client, 7).await?;

    for days in [5, 3] {
        // Act
        write_rules(&path, days)?;

        // Assert
        refused_for(&mut client, days).await?;
    }

    std::fs::remove_file(&path)?;
    server.shutdown().await
}
