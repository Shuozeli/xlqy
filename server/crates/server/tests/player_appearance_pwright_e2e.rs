#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::net::IpAddr;
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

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
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_player_stand_expression_reaches_nearby_peer() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/player-appearance.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut actor = server.login("actor").await?;
    let mut peer = server.login("peer").await?;

    // Act
    actor
        .send(C2sMsg::Stand {
            x: 8142,
            y: 7777,
            direction: 3,
            appearance_action: 20,
            contact_name: String::new(),
        })
        .await?;
    let event = peer
        .receive_until(|message| {
            matches!(message, S2cMsg::PlayerStand { id, .. } if id == "entity/player/ExprActor")
        })
        .await?;

    // Assert
    anyhow::ensure!(
        matches!(
            event,
            S2cMsg::PlayerStand {
                ref id,
                x: 8142,
                y: 7777,
                direction: 3,
                appearance_action: 20,
                ref contact_name,
            } if id == "entity/player/ExprActor" && contact_name.is_empty()
        ),
        "nearby peer received the wrong expression event: {event:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_player_appearance_source_parity_pwright_e2e() -> Result<()> {
    // Arrange
    browser_bind_ip(std::env::var("XLQY_E2E_BIND_IP").ok().as_deref())?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/player-appearance.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("player-appearance-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for player appearance E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "player-appearance",
        "artifacts/pwright/player-appearance/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "player-appearance",
        "artifacts/pwright/player-appearance/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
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
        .arg(&output_dir)
        .arg("--password")
        .arg("dev")
        .arg("--actor-account")
        .arg("appearance-actor-account")
        .arg("--actor-character")
        .arg("ExprActor")
        .arg("--peer-account")
        .arg("appearance-peer-account")
        .arg("--peer-character")
        .arg("ExprPeer")
        .arg("--late-account")
        .arg("appearance-late-account")
        .arg("--late-character")
        .arg("ExprLate")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "player appearance E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        PathBuf::from(output_dir).join("report.json"),
    )?)?;
    anyhow::ensure!(report["status"] == "passed", "browser report did not pass");
    anyhow::ensure!(
        report["actions"]
            .as_array()
            .is_some_and(|actions| actions.len() == 9),
        "browser report did not exercise all nine source expressions"
    );
    anyhow::ensure!(
        report["checks"].as_object().is_some_and(|checks| {
            !checks.is_empty() && checks.values().all(|value| value == true)
        }),
        "browser report contains a false check"
    );
    server.shutdown().await
}
