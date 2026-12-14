#![cfg(feature = "test-world-harness")]
//! Ctrl+right-click menu on another player: 属性 and 装备 open their windows.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{browser_env, ProductionServer, TestWorldCredentials};
use tokio::process::Command;

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_player_menu_opens_attributes_and_equipment_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/player-appearance.world.json");
    // The peer wears two items, so 装备 has something to show.
    const PEER_SPOT: &str = r#""location": { "map": "杭州城", "x": 8206, "y": 7777 }"#;
    const GEAR: &str = r#", "equipment": [
        { "slot": "head", "item": "碧玉笄" }, { "slot": "weapon", "item": "青霜剑" }]"#;
    anyhow::ensure!(WORLD.matches(PEER_SPOT).count() == 1, "peer fixture moved");
    let world = WORLD.replace(PEER_SPOT, &format!("{PEER_SPOT}{GEAR}"));
    browser_env::require("XLQY_E2E_BIND_IP")?;
    let review_url = browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let scripts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let backend = format!("{public_host}:{}", server.ws_plain_addr.port());
    let output_dir = browser_env::output_dir("player-menu", "artifacts/pwright/player-menu/latest");
    let work_dir = browser_env::work_dir("player-menu", "artifacts/pwright/player-menu/work");

    // Act
    let process = Command::new("uv")
        .current_dir(&scripts)
        .args(["run", "--no-project", "--with", "websockets", "python"])
        .arg(scripts.join("player-menu-pwright.py"))
        .args(["--base-url", &review_url])
        .args(["--backend-url", &format!("http://{backend}")])
        .args(["--ws-url", &format!("ws://{backend}/ws")])
        .args(["--work-dir", &work_dir, "--out", &output_dir])
        .output()
        .await
        .context("run player-menu-pwright.py")?;
    server.shutdown().await?;

    // Assert: the script's report checks the menu and both windows.
    if !process.status.success() {
        return Err(anyhow!(
            "player menu E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    Ok(())
}
