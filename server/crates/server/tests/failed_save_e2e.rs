#![cfg(feature = "test-world-harness")]

//! Saving fails early, against the production binary: the first save that
//! cannot be written stops the server for everybody, and storage stays at the
//! last good save.

mod support;

use anyhow::{Context, Result};
use support::{ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::S2cMsg;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");

fn storage(server: &ProductionServer) -> Result<(std::path::PathBuf, rusqlite::Connection)> {
    let file = server
        .storage_url
        .strip_prefix("sqlite://")
        .context("storage url")?;
    let connection = rusqlite::Connection::open(file)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok((file.into(), connection))
}

/// Everything stored of every character, with its revision.
fn stored(connection: &rusqlite::Connection) -> Result<Vec<(String, i64, String)>> {
    let mut rows =
        connection.prepare("SELECT name, revision, data FROM characters ORDER BY name")?;
    let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[tokio::test]
async fn one_failed_save_stops_the_server_for_everybody() -> Result<()> {
    // Arrange: two play, then storage refuses one of them.
    let mut server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut bystander = server.login("social-a").await?;
    let leaver = server.login("social-b").await?;
    let (_, _, refused) = server.login_identity("social-b")?;
    let (_, connection) = storage(&server)?;
    connection.execute_batch(&format!(
        "CREATE TRIGGER refuse BEFORE UPDATE ON characters WHEN new.name = '{refused}'
         BEGIN SELECT RAISE(ABORT, 'refused'); END;"
    ))?;
    let before = stored(&connection)?;

    // Act: the refused one leaves, which saves them.
    drop(leaver);
    let farewell = bystander
        .receive_until(|message| matches!(message, S2cMsg::Kick { .. }))
        .await?;
    let status = server.wait_exit().await?;
    let after = stored(&connection)?;
    connection.execute_batch("DROP TRIGGER refuse;")?;
    drop(connection);
    let server = server.restart().await?;
    let back = server.login("social-b").await;

    // Assert
    assert!(
        matches!(&farewell, S2cMsg::Kick { reason } if reason.contains("存盘出错")),
        "{farewell:?}"
    );
    assert!(!status.success(), "{status}");
    assert_eq!(before.len(), 2);
    assert_eq!(after, before, "storage stays at the last good save");
    assert!(back.is_ok(), "{:?}", back.err());
    server.shutdown().await
}

#[tokio::test]
async fn a_held_storage_stops_the_server_and_a_read_only_one_does_not_let_it_start() -> Result<()> {
    // Arrange
    let mut server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let player = server.login("social-a").await?;
    let (file, connection) = storage(&server)?;

    // Act: another program holds the storage for longer than a save waits;
    // the next server may only read it.
    connection.execute_batch("BEGIN IMMEDIATE;")?;
    drop(player);
    let status = server.wait_exit().await?;
    let mut read_only = std::fs::metadata(&file)?.permissions();
    connection.execute_batch("ROLLBACK;")?;
    drop(connection);
    read_only.set_readonly(true);
    std::fs::set_permissions(&file, read_only)?;
    let started = server.restart().await;

    // Assert
    assert!(!status.success(), "{status}");
    let refused = started.err().context("it started")?;
    assert!(
        format!("{refused:#}").contains("before readiness"),
        "{refused:#}"
    );
    Ok(())
}
