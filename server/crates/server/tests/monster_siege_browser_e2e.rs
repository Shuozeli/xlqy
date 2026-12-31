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
async fn production_monster_siege_multiplayer_browser_e2e() -> Result<()> {
    // Arrange
    browser_bind_ip(std::env::var("XLQY_E2E_BIND_IP").ok().as_deref())?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/monster-siege-multiplayer.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("monster-siege-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for monster-siege browser E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/scenario-review/monster-siege/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/monster-siege/work".into());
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
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "monster-siege browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: both sides of all three source team rewards survive a real
    // process restart and storage reload.
    let server = server.restart().await?;
    server
        .wait_for_player_field("monster-siege-leader-account", "攻城队长", "exp", 2_300_914)
        .await?;
    // Each of his three kills may drop a piece that is recycled for up to 10.
    let numen = 3_002..=3_032;
    server
        .wait_for_player_field_in("monster-siege-leader-account", "攻城队长", "numen", numen)
        .await?;
    // 160_001 + 200_025 + 100_020: the 鬼兵头目 share gained its 1-exp
    // minimum teammate award in 4452d5326.
    server
        .wait_for_player_field("monster-siege-member-account", "攻城队员", "exp", 460_046)
        .await?;
    server
        .wait_for_player_field("monster-siege-member-account", "攻城队员", "numen", 0)
        .await?;
    server.shutdown().await
}
