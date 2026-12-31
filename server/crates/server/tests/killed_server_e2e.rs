#![cfg(all(unix, feature = "test-world-harness"))]

//! The production binary killed in the middle of the game: what was in the
//! save before stays there, the save is whole, and everybody comes back.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::*;

const FIGHTERS: usize = 4;
const ROUNDS: u64 = 4;

/// The long-play character four times, among the monsters of one map.
fn world() -> Result<String> {
    let mut world: serde_json::Value = serde_json::from_str(include_str!(
        "../../test-world/tests/fixtures/long-play-soak.world.json"
    ))?;
    let accounts = world["accounts"].as_array_mut().context("accounts")?;
    let veteran = accounts[0].clone();
    *accounts = (0..FIGHTERS)
        .map(|number| {
            let mut account = veteran.clone();
            account["id"] = format!("killed-{number}").into();
            let character = &mut account["characters"][0];
            character["id"] = handle(number).into();
            character["name"] = format!("断电{number}").into();
            character["location"] = serde_json::json!({
                "map": "花雨洞二层", "x": 3_424 + 64 * number, "y": 7_088
            });
            account["characters"] = serde_json::json!([character]);
            account
        })
        .collect();
    Ok(world.to_string())
}

fn handle(number: usize) -> String {
    format!("killed-{number}-player")
}

/// Log in and let 仙侣助手 fight: kills, loot and experience are saved all the
/// time.
async fn fight(server: &ProductionServer, number: usize) -> Result<ProductionClient> {
    let mut client = server.login(&handle(number)).await?;
    let snapshot = client
        .receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    let S2cMsg::AssistantSnapshot {
        runtime_revision,
        config_revision,
        ..
    } = snapshot
    else {
        unreachable!()
    };
    client
        .send(C2sMsg::AssistantStart {
            client_request_id: 1,
            expected_runtime_revision: runtime_revision,
            expected_config_revision: config_revision,
        })
        .await?;
    Ok(client)
}

/// Every character's revision, by name, in a whole save.
fn revisions(save: &Path) -> Result<Vec<(String, i64)>> {
    let connection = rusqlite::Connection::open(save)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    let check: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(check == "ok", "{}: {check}", save.display());
    let mut rows = connection.prepare("SELECT name, revision FROM characters ORDER BY name")?;
    let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The save alone, without what lies beside it.
fn alone(save: &Path) -> Result<PathBuf> {
    let copy = save.with_extension("copy");
    std::fs::copy(save, &copy)?;
    Ok(copy)
}

fn none_older(now: &[(String, i64)], before: &[(String, i64)]) -> bool {
    now.len() == before.len()
        && (now.iter().zip(before)).all(|(now, before)| now.0 == before.0 && now.1 >= before.1)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_killed_while_everybody_fights_loses_no_save() -> Result<()> {
    // Arrange
    let mut server =
        ProductionServer::spawn_with_world(&world()?, TestWorldCredentials::new("dev")).await?;
    let save = PathBuf::from(
        (server.storage_url.strip_prefix("sqlite://")).context("storage url")?,
    );
    let mut newest = revisions(&save)?;

    for round in 0..ROUNDS {
        let mut clients = Vec::new();
        for number in 0..FIGHTERS {
            clients.push(fight(&server, number).await?);
        }
        for _ in 0..4 {
            for client in &mut clients {
                let listen = Duration::from_millis(300 + 37 * round);
                client.receive_raw_frames_for(listen).await?;
            }
        }
        let playing = revisions(&save)?;

        // Act
        server.restart_in_place(false).await?;

        // Assert
        let back = revisions(&save)?;
        assert!(none_older(&playing, &newest) && playing != newest, "{playing:?} {newest:?}");
        assert!(none_older(&back, &playing), "{back:?} {playing:?}");
        newest = back;
    }

    // A server that stops in order leaves one file with everything in it.
    let client = fight(&server, 0).await?;
    let playing = revisions(&save)?;
    let (server, exit) = {
        let stopping = server.graceful_restart().await?;
        drop(client);
        stopping
    };
    let stopped = revisions(&alone(&save)?)?;
    assert!(exit.success(), "{exit}");
    assert!(none_older(&stopped, &playing), "{stopped:?} {playing:?}");
    server.shutdown().await
}

/// Fill the file system the save is on. On a small one of its own:
/// `mount -t tmpfs -o size=200m tmpfs <folder>`, then `TMPDIR=<folder>`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "TMPDIR must be a small file system of its own"]
async fn a_full_disk_stops_the_server_at_the_last_good_save() -> Result<()> {
    // Arrange
    let mut server =
        ProductionServer::spawn_with_world(&world()?, TestWorldCredentials::new("dev")).await?;
    let save = PathBuf::from(
        (server.storage_url.strip_prefix("sqlite://")).context("storage url")?,
    );
    let mut clients = Vec::new();
    for number in 0..FIGHTERS {
        clients.push(fight(&server, number).await?);
    }
    for client in &mut clients {
        client.receive_raw_frames_for(Duration::from_secs(1)).await?;
    }
    let playing = revisions(&save)?;

    // Act
    let filler = std::env::temp_dir().join("filler");
    let full = std::io::copy(&mut std::io::repeat(7), &mut std::fs::File::create(&filler)?);
    let status = server.wait_exit().await?;
    drop(clients);

    // Assert
    ensure!(full.is_err(), "the disk is not full");
    assert!(!status.success(), "{status}");
    std::fs::remove_file(&filler)?;
    let stopped = revisions(&save)?;
    assert!(none_older(&stopped, &playing), "{stopped:?} {playing:?}");
    let server = server.restart().await?;
    for number in 0..FIGHTERS {
        fight(&server, number).await?;
    }
    server.shutdown().await
}
