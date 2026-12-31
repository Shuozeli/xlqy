#![cfg(feature = "test-world-harness")]
//! Every way to another player's data opens the window: 附近, 好友 and 队伍.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{browser_env, ProductionServer, TestWorldCredentials};
use tokio::process::Command;

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_player_sheet_every_way_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/player-appearance.world.json");
    // The peer wears two items, so 装备 has something to show.
    const PEER_SPOT: &str = r#""location": { "map": "杭州城", "x": 8206, "y": 7777 }"#;
    const GEAR: &str = r#", "equipment": [
        { "slot": "head", "item": "碧玉笄" }, { "slot": "weapon", "item": "青霜剑" }]"#;
    anyhow::ensure!(WORLD.matches(PEER_SPOT).count() == 1, "peer fixture moved");
    // And a guild, so 帮派 has members to show.
    const GUILD: &str = r#""guilds": [{ "id": "guild", "name": "测试帮派", "level": 1,
        "experience": 0, "fame": 0, "treasury": 1000, "members": [{ "character": "peer",
        "authority": "master", "position": "帮主", "title": "掌门", "contribution": 0 }],
        "notices": [] }]"#;
    let world = WORLD
        .replace(PEER_SPOT, &format!("{PEER_SPOT}{GEAR}"))
        .replace(r#""guilds": []"#, GUILD);
    anyhow::ensure!(world.contains("测试帮派"), "guild fixture moved");
    browser_env::require("XLQY_E2E_BIND_IP")?;
    let review_url = browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let scripts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let backend = format!("{public_host}:{}", server.ws_plain_addr.port());
    let output_dir =
        browser_env::output_dir("player-sheet", "artifacts/pwright/player-sheet/latest");
    let work_dir = browser_env::work_dir("player-sheet", "artifacts/pwright/player-sheet/work");

    // Act
    let process = Command::new("uv")
        .current_dir(&scripts)
        .args(["run", "--no-project", "--with", "websockets", "python"])
        .arg(scripts.join("player-sheet-pwright.py"))
        .args(["--base-url", &review_url])
        .args(["--backend-url", &format!("http://{backend}")])
        .args(["--ws-url", &format!("ws://{backend}/ws")])
        .args(["--work-dir", &work_dir, "--out", &output_dir, "--guild"])
        .output()
        .await
        .context("run player-sheet-pwright.py")?;
    server.shutdown().await?;

    // Assert: the script's report checks what is drawn after every button.
    if !process.status.success() {
        return Err(anyhow!(
            "player sheet E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    Ok(())
}
