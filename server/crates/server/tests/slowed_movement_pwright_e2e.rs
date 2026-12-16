#![cfg(feature = "test-world-harness")]

mod support;

use std::path::PathBuf;

use anyhow::{ensure, Result};
use support::{browser_env, ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// An honest player clicking and jumping among 减速 monsters is never moved
/// back by the server.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_slowed_movement_pwright_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/slowed-movement.world.json");
    let out = browser_env::output_dir("slowed-movement", "artifacts/pwright/slowed-movement");
    std::fs::create_dir_all(&out)?;
    // The browser script runs in another directory.
    let out = std::fs::canonicalize(out)?.display().to_string();
    let log = format!("{out}/server.log");
    // The only test of this binary that reads the environment; the server log
    // is the one place that names every refused step.
    std::env::set_var("XLQY_E2E_SERVER_LOG", &log);
    std::env::set_var("XLQY_E2E_RUST_LOG", "info");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let backend = format!("http://{host}:{}", server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../client/test"))
        .args([
            "run",
            "--with",
            "websockets",
            "python",
            "slowed-movement-pwright.py",
        ])
        .args(["--base-url", &browser_env::require("XLQY_REVIEW_URL")?])
        .args(["--backend-url", &backend])
        .args([
            "--ws-url",
            &format!("{}/ws", backend.replacen("http", "ws", 1)),
        ])
        .args(["--asset-base", &browser_env::static_asset_base(&backend)])
        .args(["--work-dir", &format!("{out}/work"), "--out", &out])
        .output()
        .await?;
    let shutdown = server.shutdown().await;

    // Assert
    let text = std::fs::read_to_string(&log)?;
    ensure!(
        process.status.success(),
        "{}",
        String::from_utf8_lossy(&process.stderr)
    );
    let count = |needle: &str| text.lines().filter(|line| line.contains(needle)).count();
    ensure!(count("Loaded") > 0, "the server log is empty");
    let refused = [
        "Rejected source movement checkpoint",
        "Refused movement run",
        "Rejected jump checkpoint",
        "Refused jump",
    ]
    .map(|needle| (needle, count(needle)));
    eprintln!("slowed movement: {refused:?}");
    ensure!(refused.iter().all(|(_, n)| *n == 0), "{refused:?}");
    shutdown
}
