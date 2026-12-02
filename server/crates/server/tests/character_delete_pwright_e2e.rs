#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Result};
use std::path::PathBuf;
use support::browser_env;
use support::ProductionServer;
use tokio::process::Command;

/// 删除角色 and the character-name rule on the real desktop/web login
/// screens (docs/parity-audit/login-system.md SYS-02, SYS-12, SYS-13): a fresh
/// account sees the 「姓名：」 label, a name with a space is refused, the
/// created character is deleted only when its name is typed exactly, it stays
/// deleted after a fresh login, and its name stays reserved.
#[tokio::test]
#[ignore = "requires the headless Chrome CDP (tools/e2e/headless-chrome.sh) and Pwright"]
async fn production_character_delete_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    let server = ProductionServer::spawn().await?;
    let review_url = browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let asset_base = browser_env::static_asset_base(&server_base);
    let game_url = format!(
        "{review_url}?debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let output_dir = browser_env::output_dir(
        "character_delete",
        "artifacts/pwright/character-delete/latest",
    );
    let work_dir = browser_env::work_dir(
        "character_delete",
        "artifacts/pwright/character-delete/work",
    );

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("character-delete-pwright.py"))
        .arg("--url")
        .arg(game_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "删除角色 E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: the browser report is the behavior proof (label, illegal-name
    // refusal, mistyped-name refusal, deletion that survives a fresh login,
    // and the reserved name).
    server.shutdown().await
}
