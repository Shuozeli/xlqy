#![cfg(feature = "test-world-harness")]

//! 界面缩放 (UI scale, design doc decision 37) in a real browser:
//! client/test/ui-scale-pwright.py. A fresh device opens at 100%; 系统设置
//! switches to 80% and 120% with the real pointer (each stored as an optional
//! v2 line); at each step the HUD keeps its anchors and its source contract,
//! HUD buttons, 活动中心 and 宝石镶嵌 open and close, a quick-bar item is
//! carried, chat is typed and sent; the art is pixel-checked; a reload keeps
//! 120%, a debug page stays at 100% and 恢复默认 forgets the choice.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/ui-scale.world.json");

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_ui_scale_pwright_e2e() -> Result<()> {
    // Arrange
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the UI scale E2E")?;
    let asset_base = std::env::var("XLQY_STATIC_ASSET_BASE")
        .context("XLQY_STATIC_ASSET_BASE (a serve-lib origin for assets/) is required")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/ui-scale/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/ui-scale/work".into());
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .args(["run", "--no-project", "--with", "pillow", "python"])
        .arg(browser_test_dir.join("ui-scale-pwright.py"))
        .args(["--base-url", &review_url, "--backend-url", &backend_url])
        .args(["--ws-url", &ws_url, "--asset-base", &asset_base])
        .args(["--work-dir", &work_dir, "--out", &output_dir])
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "UI scale E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: the script exits non-zero when a check fails; the report agrees.
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        PathBuf::from(output_dir).join("report.json"),
    )?)?;
    anyhow::ensure!(report["status"] == "passed", "browser report did not pass");
    server.shutdown().await
}
