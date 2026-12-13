#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// HUD 活动 shortcuts open the 每日日常 panel and the activity hub without
/// walking to the 活动大使. The world is the 活动大使 fixture: the character starts by 欧冶子.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_activity_shortcuts_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/ambassador-dialogue.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("activity-shortcuts-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for HUD 活动 shortcut E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/activity-shortcuts/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/activity-shortcuts/work".into());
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
            "HUD 活动 shortcut E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: the browser report is the behavior proof (HUD buttons beside the
    // minimap, 活动 → 每日日常 panel: 选这个, 退掉, 交付, 自选奖励 and 签到 with
    // no NPC dialogue, 日历 and 说明; 福利 → hub on 福利签到; the character never moved).
    server.shutdown().await
}
