#![cfg(feature = "test-world-harness")]

//! Real-Chrome check of the source equipment effects between two players:
//! client/test/equipment-effects-pwright.py.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/equipment-effects.world.json");

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and the original archives"]
async fn production_equipment_effects_pwright_e2e() -> Result<()> {
    // Arrange
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the equipment effects E2E")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/equipment-effects/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/equipment-effects/work".into());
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
        .args([
            "run",
            "--no-project",
            "--with",
            "numpy",
            "--with",
            "pillow",
            "python",
        ])
        .arg(browser_test_dir.join("equipment-effects-pwright.py"))
        .args([
            "--base-url",
            &review_url,
            "--backend-url",
            &backend_url,
            "--ws-url",
            &ws_url,
        ])
        .args([
            "--work-dir",
            &work_dir,
            "--out",
            &output_dir,
            "--password",
            "dev",
        ])
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "equipment effects E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        PathBuf::from(output_dir).join("report.json"),
    )?)?;
    anyhow::ensure!(report["status"] == "passed", "browser report did not pass");
    server.shutdown().await
}
