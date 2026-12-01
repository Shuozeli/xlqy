#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// 画面缩放 in a real browser: a fresh device opens at the 70% default and
/// stores no zoom, an unversioned `world_zoom=80` file migrates to 70% while
/// a v1 90% choice is kept; a debug page starts at 100%, the redesigned
/// 系统设置 switches to 70%, 60% and 50% with the real pointer (each stored as
/// a v2 choice); at each step the actors beyond the previous view edge are
/// drawn, the map textures in view load, a ground click walks to the world
/// point under the cursor and a talk-NPC click opens its dialogue; frame time
/// at 50% is compared with 80%, and a normal reload applies the stored 50%.
/// Finally 边缘甲 stands 160 px from the west edge of 杭州城 at 50%: with the
/// camera clamped, 边缘远 (a second browser) and every other actor in the far
/// strip beyond the player-centred 1024 x 768 box are drawn.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_world_zoom_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/movement-interrupts.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the world zoom E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let asset_base = std::env::var("XLQY_STATIC_ASSET_BASE")
        .context("XLQY_STATIC_ASSET_BASE (a serve-lib origin for assets/) is required")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/world-zoom/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/world-zoom/work".into());
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .args(["run", "python", "world-zoom-pwright.py"])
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
            "world zoom E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    shutdown
}
