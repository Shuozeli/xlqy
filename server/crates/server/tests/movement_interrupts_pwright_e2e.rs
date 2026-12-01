#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// Real-time walking with interruptions never leaves the character stuck:
/// talking to the second 杭州城 活动大使 and 欧冶子 from a distance, clicking
/// another NPC or the ground mid-approach and walking right after a map
/// change all end with the character at the requested point and the client
/// prediction, the server-confirmed position and an observer's view of the
/// server position in agreement. Also opens the 角色 window (Alt+A and the
/// `window 角色` command) after switching characters in the same page.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_movement_interrupts_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/movement-interrupts.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the movement E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let asset_base = std::env::var("XLQY_STATIC_ASSET_BASE")
        .context("XLQY_STATIC_ASSET_BASE (a serve-lib origin for assets/) is required")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/movement-interrupts/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/movement-interrupts/work".into());
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // XLQY_MOVEMENT_E2E_ONLY_MAP_CHANGE=1 runs only the portal scenario.
    let only_map_change = std::env::var("XLQY_MOVEMENT_E2E_ONLY_MAP_CHANGE").as_deref() == Ok("1");

    // Act
    let mut command = Command::new("uv");
    command.current_dir(&browser_test_dir).args([
        "run",
        "python",
        "movement-interrupts-pwright.py",
    ]);
    if only_map_change {
        command.arg("--only-map-change");
        if std::env::var("XLQY_MOVEMENT_E2E_WIRE_LOG").as_deref() == Ok("1") {
            command.arg("--wire-log");
        }
    }
    let process = command
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--asset-base")
        .arg(asset_base)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    let shutdown = server.shutdown().await;

    // Assert: the script exits non-zero when a check fails.
    if !process.status.success() {
        return Err(anyhow!(
            "movement E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    shutdown
}
