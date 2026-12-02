#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// Web client asset traffic stays on demand: login + entering 杭州城 and a
/// portal walk to 天目山 download only what those screens draw, and each
/// scene renders (the script asserts byte/request thresholds from CDP
/// Network events and the client's render report).
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_on_demand_assets_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/on-demand-assets.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../assets")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the on-demand asset E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let asset_base = std::env::var("XLQY_STATIC_ASSET_BASE")
        .context("XLQY_STATIC_ASSET_BASE (a serve-lib origin for assets/) is required")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/on-demand-assets/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/on-demand-assets/work".into());
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // XLQY_ASSET_E2E_LOCALE=en runs the English session (default zh).
    // XLQY_ASSET_PACK_REPORT (a packed origin's test-only export report)
    // is read by the script itself to attribute packs to directories.
    let locale = std::env::var("XLQY_ASSET_E2E_LOCALE").unwrap_or_else(|_| "zh".into());
    // XLQY_ASSET_E2E_MEASURE_ONLY=1 records a baseline without thresholds.
    let enforce = std::env::var("XLQY_ASSET_E2E_MEASURE_ONLY").as_deref() != Ok("1");

    // Act
    let mut command = Command::new("uv");
    command
        .current_dir(&browser_test_dir)
        .args(["run", "python", "on-demand-assets-pwright.py"]);
    if enforce {
        command.arg("--assert");
    }
    let process = command
        .arg("--locale")
        .arg(locale)
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--asset-base")
        .arg(asset_base)
        .arg("--assets-dir")
        .arg(assets_dir)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    let shutdown = server.shutdown().await;

    // Assert: the script exits non-zero when a threshold or render check fails.
    if !process.status.success() {
        return Err(anyhow!(
            "on-demand asset E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    shutdown
}
