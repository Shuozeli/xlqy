#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// Real browser proof that the source 打坐 hotkey (Z) keeps the character
/// sitting on the server and the HUD life rises by `m_Body / 5` per second.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_sit_hotkey_recovers_hud_life_browser_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/sit-recovery.world.json");
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for sit-recovery browser E2E")?;
    let output_dir = PathBuf::from(
        std::env::var("XLQY_BROWSER_OUTPUT")
            .unwrap_or_else(|_| "artifacts/sit-recovery/latest".into()),
    );
    let output_dir = if output_dir.is_absolute() {
        output_dir
    } else {
        browser_test_dir.join(output_dir)
    };
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    let authority = format!("{host}:{}", server.ws_plain_addr.port());
    let asset_base =
        std::env::var("XLQY_STATIC_ASSET_BASE").unwrap_or_else(|_| format!("http://{authority}"));

    // Act
    let process = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(&browser_test_dir)
        .args(["run", "--no-project", "python", "sit-recovery-pwright.py"])
        .arg("--url")
        .arg(review_url)
        .arg("--ws-url")
        .arg(format!("ws://{authority}/ws"))
        .arg("--server-http-base")
        .arg(format!("http://{authority}"))
        .arg("--asset-base")
        .arg(asset_base)
        .args(["--account", "sit-recovery-account", "--password", password])
        .args(["--character", "打坐回血甲"])
        .arg("--prelude")
        .arg(std::env::var("XLQY_SIT_PRELUDE").unwrap_or_else(|_| "none".into()))
        .arg("--sit-seconds")
        .arg(std::env::var("XLQY_SIT_SECONDS").unwrap_or_else(|_| "8".into()))
        .arg("--work-dir")
        .arg(output_dir.with_extension("pwright-work"))
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;
    server.shutdown().await?;

    // Assert
    if !process.status.success() {
        return Err(anyhow!(
            "sit-recovery browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
    anyhow::ensure!(report["status"] == "passed", "browser report did not pass");
    Ok(())
}
