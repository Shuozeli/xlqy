#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_exchange_fireworks_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/exchange-fireworks.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("exchange-fireworks-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for exchange fireworks E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/exchange-fireworks/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/exchange-fireworks/work".into());
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    // The production server no longer serves static art; a verified serve-lib
    // origin (serving assets/ at /assets) provides it instead.
    let asset_base =
        std::env::var("XLQY_STATIC_ASSET_BASE").unwrap_or_else(|_| backend_url.clone());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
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
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "exchange fireworks E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: the browser report is the behavior proof: 藏仙 dialogue,
    // 仙侣助手 自动兑换魔魄 and 试炼仙子 dialogue each drew a source
    // `效果/烟花/004-007` cast, and a nearby observer drew the same cast.
    server.shutdown().await
}
