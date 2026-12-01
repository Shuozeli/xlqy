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

/// The production server serves no static art; a verified serve-lib origin
/// (serving assets/ at /assets) provides it instead.
fn static_asset_base(server_authority: &str) -> String {
    std::env::var("XLQY_STATIC_ASSET_BASE").unwrap_or_else(|_| format!("http://{server_authority}"))
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_kill_level_up_refills_all_resources_browser_e2e() -> Result<()> {
    // Arrange
    browser_bind_ip(std::env::var("XLQY_E2E_BIND_IP").ok().as_deref())?;
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/level-up-refill.world.json");
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("level-up-refill-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for level-up browser E2E")?;
    let configured_output_dir = PathBuf::from(
        std::env::var("XLQY_BROWSER_OUTPUT")
            .unwrap_or_else(|_| "artifacts/level-up-refill/latest".into()),
    );
    let output_dir = if configured_output_dir.is_absolute() {
        configured_output_dir
    } else {
        browser_test_dir.join(configured_output_dir)
    };
    let work_dir = output_dir.with_extension("pwright-work");
    let uv = std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into());
    let browser_server_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    let browser_server_authority = format!("{browser_server_host}:{}", server.ws_plain_addr.port());

    // Act
    let process = Command::new(uv)
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
        .arg("python")
        .arg(&script)
        .arg("--url")
        .arg(review_url)
        .arg("--ws-url")
        .arg(format!("ws://{browser_server_authority}/ws"))
        .arg("--server-http-base")
        .arg(format!("http://{browser_server_authority}"))
        .arg("--asset-base")
        .arg(static_asset_base(&browser_server_authority))
        .arg("--account")
        .arg("level-up-refill-account")
        .arg("--password")
        .arg(password)
        .arg("--character")
        .arg("升级回满甲")
        .arg("--work-dir")
        .arg(&work_dir)
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "level-up browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }

    // Assert: current pools are durable while their maxima remain derived.
    // A second browser login below recalculates those maxima after restart,
    // so the UI cannot pass by rendering optimistic local data.
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
    anyhow::ensure!(report["status"] == "passed", "browser report did not pass");
    let after = &report["after"];
    let life = after["hud"]["life_max"]
        .as_u64()
        .context("browser report has no life maximum")?;
    let thew = after["hud"]["thew_max"]
        .as_u64()
        .context("browser report has no thew maximum")?;
    let mana = after["hud"]["mana_max"]
        .as_u64()
        .context("browser report has no mana maximum")?;
    let server = server.restart().await?;
    for (field, expected) in [
        ("level", 11),
        ("exp", 10_022),
        ("life", life),
        ("thew", thew),
        ("mana", mana),
    ] {
        server
            .wait_for_player_field("level-up-refill-account", "升级回满甲", field, expected)
            .await?;
    }

    let relogin_output_dir = output_dir.join("relogin");
    let relogin_work_dir = output_dir.join("relogin-pwright-work");
    let browser_server_authority = format!("{browser_server_host}:{}", server.ws_plain_addr.port());
    let relogin = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
        .arg("python")
        .arg(&script)
        .arg("--url")
        .arg(std::env::var("XLQY_REVIEW_URL")?)
        .arg("--ws-url")
        .arg(format!("ws://{browser_server_authority}/ws"))
        .arg("--server-http-base")
        .arg(format!("http://{browser_server_authority}"))
        .arg("--asset-base")
        .arg(static_asset_base(&browser_server_authority))
        .arg("--account")
        .arg("level-up-refill-account")
        .arg("--password")
        .arg(password)
        .arg("--character")
        .arg("升级回满甲")
        .arg("--work-dir")
        .arg(&relogin_work_dir)
        .arg("--out")
        .arg(&relogin_output_dir)
        .arg("--verify-only")
        .output()
        .await?;
    if !relogin.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "level-up restart/relogin browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            relogin.status,
            String::from_utf8_lossy(&relogin.stdout),
            String::from_utf8_lossy(&relogin.stderr),
        ));
    }
    let relogin_report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(relogin_output_dir.join("report.json"))?)?;
    anyhow::ensure!(
        relogin_report["status"] == "passed" && relogin_report["verification"] == "restart-relogin",
        "restart/relogin browser report did not pass"
    );
    anyhow::ensure!(
        relogin_report["baseline"]["hud"]["life"] == life,
        "life changed after restart"
    );
    anyhow::ensure!(
        relogin_report["baseline"]["hud"]["thew"] == thew,
        "thew changed after restart"
    );
    anyhow::ensure!(
        relogin_report["baseline"]["hud"]["mana"] == mana,
        "mana changed after restart"
    );
    server.shutdown().await
}
