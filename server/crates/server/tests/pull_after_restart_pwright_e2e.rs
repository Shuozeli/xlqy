#![cfg(feature = "test-world-harness")]
//! A page that stays open over a server restart shows the pulls of 万兽仙坛
//! after it as before it (2026-12-28): `client/test/pull-after-restart-pwright.py`.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/pull-after-restart.world.json");

async fn python(dir: &Path, script: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(dir)
        .args(["run", "--no-project", "python", script])
        .args(args)
        .output()
        .await?;
    if output.status.success() {
        return Ok(());
    }
    Err(anyhow!(
        "{script} {args:?} failed with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a served web client"]
async fn an_open_page_shows_the_pulls_after_a_server_restart() -> Result<()> {
    // Arrange: a page in the game that has shown results before the restart.
    let var = |name: &str| std::env::var(name).with_context(|| format!("{name} is required"));
    let mut server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("play")).await?;
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    let http = format!("http://{host}:{}", server.ws_plain_addr.port());
    let ws = format!("ws://{host}:{}/ws", server.ws_plain_addr.port());
    let assets = std::env::var("XLQY_STATIC_ASSET_BASE").unwrap_or_else(|_| http.clone());
    let url = var("XLQY_REVIEW_URL")?;
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let out = var("XLQY_BROWSER_OUTPUT")?;
    let work = format!("{out}-pwright-work");
    let shot = |name: &str| format!("{out}/{name}.png");
    let login = [
        ["login", "--url", &url],
        ["--ws-url", &ws, "--server-http-base"],
        [&http, "--asset-base", &assets],
        ["--account", "pull-account", "--character"],
        ["守坛客甲", "--work-dir", &work],
    ];
    let login = [&login.concat()[..], &["--out", &out]].concat();
    python(&dir, "reconnect-pwright.py", &login).await?;
    let script = "pull-after-restart-pwright.py";
    let before = shot("before");
    python(&dir, script, &["--work-dir", &work, "--shot", &before]).await?;

    // Act
    server.restart_in_place(true).await?;

    // Assert
    let after = shot("after");
    let args = ["--reconnected", "--work-dir", &work, "--shot", &after];
    python(&dir, script, &args).await?;
    server.shutdown().await
}
