#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// The web client loads the static login catalogue from the asset origin
/// (`assets/catalogue/<locale>.fbs`, exported with `server
/// --export-catalogue` into the served tree), enters 杭州城 without the
/// in-band `S2cCatalogue`, and a second login reads it from the persistent
/// asset store (client/test/catalogue-asset-pwright.py asserts both).
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib web build with catalogue assets"]
async fn production_catalogue_asset_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/on-demand-assets.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL (the served web build) is required")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let asset_base = std::env::var("XLQY_STATIC_ASSET_BASE")
        .context("XLQY_STATIC_ASSET_BASE (the served asset origin) is required")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/catalogue-asset/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/catalogue-asset/work".into());
    let port = server.ws_plain_addr.port();
    // The web build may be an older release than this program: then the server
    // has to send its own catalogue once.
    let current = PathBuf::from(&work_dir).join("current");
    std::fs::create_dir_all(&current)?;
    let export = Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("--data")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
        .arg("--export-catalogue")
        .arg(&current)
        .status()
        .await?;
    anyhow::ensure!(export.success(), "export the catalogue: {export}");

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .args(["run", "python", "catalogue-asset-pwright.py"])
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(format!("http://{public_host}:{port}"))
        .arg("--ws-url")
        .arg(format!("ws://{public_host}:{port}/ws"))
        .arg("--asset-base")
        .arg(asset_base)
        .arg("--current-catalogue")
        .arg(current.join("catalogue/zh-cn.fbs").canonicalize()?)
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
            "catalogue asset E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    println!("{}", String::from_utf8_lossy(&process.stdout));
    shutdown
}
