#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::net::IpAddr;
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

fn browser_bind_ip(configured: Option<&str>) -> Result<IpAddr> {
    let configured = configured
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .context("XLQY_E2E_BIND_IP is required for MagicDNS browser E2E")?;
    let address: IpAddr = configured
        .parse()
        .with_context(|| format!("parse XLQY_E2E_BIND_IP {configured:?}"))?;
    anyhow::ensure!(
        !address.is_loopback() && !address.is_unspecified(),
        "XLQY_E2E_BIND_IP must be a reachable Tailscale address, not {address}"
    );
    Ok(address)
}

async fn run_daily_loop_scenario(
    scenario: &str,
    default_output: &str,
    default_work_dir: &str,
) -> Result<ProductionServer> {
    // Arrange
    browser_bind_ip(std::env::var("XLQY_E2E_BIND_IP").ok().as_deref())?;
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/daily-loop.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("daily-loop-first-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for daily-loop Pwright E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    // Each scenario gets its own evidence and Pwright directories under the
    // shared roots, so the six tests of this binary can run in one go.
    let output_dir = support::browser_env::output_dir(scenario, default_output);
    let work_dir = support::browser_env::work_dir(scenario, default_work_dir);
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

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
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .arg("--scenario")
        .arg(scenario)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "daily-loop Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    Ok(server)
}

#[test]
fn browser_e2e_rejects_missing_or_loopback_bind_addresses() {
    // Arrange / Act
    let missing = browser_bind_ip(None).unwrap_err();
    let loopback = browser_bind_ip(Some("127.0.0.1")).unwrap_err();

    // Assert
    assert!(missing.to_string().contains("XLQY_E2E_BIND_IP is required"));
    assert!(loopback.to_string().contains("reachable Tailscale address"));
}

#[test]
fn browser_e2e_accepts_a_reachable_bind_address() {
    // Arrange / Act
    let address = browser_bind_ip(Some("100.64.0.42")).unwrap();

    // Assert
    assert_eq!(address, "100.64.0.42".parse::<IpAddr>().unwrap());
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_first_task_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "blood-butterflies",
        "artifacts/pwright/daily-loop-first/latest",
        "artifacts/pwright/daily-loop-first/work",
    )
    .await?;

    // Assert: the browser proof must also survive a real server restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed source loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_flower_demons_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "flower-demons",
        "artifacts/pwright/daily-loop-flower-demons/latest",
        "artifacts/pwright/daily-loop-flower-demons/work",
    )
    .await?;

    // Assert: the four-objective result must survive a real server restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed flower-demon loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_evil_bees_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "evil-bees",
        "artifacts/pwright/daily-loop-evil-bees/latest",
        "artifacts/pwright/daily-loop-evil-bees/work",
    )
    .await?;

    // Assert: all three source objectives and the reward must survive restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed evil-bee loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_ant_infestation_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "ant-infestation",
        "artifacts/pwright/daily-loop-ant-infestation/latest",
        "artifacts/pwright/daily-loop-ant-infestation/work",
    )
    .await?;

    // Assert: both source objectives and the reward must survive restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed ant-infestation loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_ecological_balance_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "ecological-balance",
        "artifacts/pwright/daily-loop-ecological-balance/latest",
        "artifacts/pwright/daily-loop-ecological-balance/work",
    )
    .await?;

    // Assert: all three source objectives and the reward must survive restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed ecological-balance loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_daily_loop_bandit_eradication_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_scenario(
        "bandit-eradication",
        "artifacts/pwright/daily-loop-bandit-eradication/latest",
        "artifacts/pwright/daily-loop-bandit-eradication/work",
    )
    .await?;

    // Assert: all four source objectives and the reward must survive restart.
    let server = server.restart().await?;
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the completed bandit-eradication loop did not persist Day/循环活动=1",
    );
    server.shutdown().await
}
