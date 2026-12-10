#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, ensure, Context, Result};
use std::{net::IpAddr, path::PathBuf};
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

fn player_url(
    review_url: &str,
    public_host: &str,
    port: u16,
    account: &str,
    password: &str,
    encoded_character: &str,
) -> String {
    let backend_url = format!("http://{public_host}:{port}");
    // The game server serves no art since db643371b.
    let asset_base = support::browser_env::static_asset_base(&backend_url);
    // A release web build bakes its production ws-url into index.html, which
    // wins over server-port; name the isolated server explicitly.
    format!(
        "{}/?account={account}&password={password}&char={encoded_character}&server-port={port}&asset-base={asset_base}&ws-url=ws://{public_host}:{port}/ws&server-http-base={backend_url}&debug-simulation=1",
        review_url.trim_end_matches('/')
    )
}

fn validate_tailscale_bind(configured: &str) -> Result<()> {
    let address: IpAddr = configured
        .parse()
        .with_context(|| format!("parse XLQY_E2E_BIND_IP {configured:?}"))?;
    ensure!(
        !address.is_loopback(),
        "XLQY_E2E_BIND_IP cannot be loopback for a MagicDNS browser E2E"
    );
    Ok(())
}

fn require_tailscale_bind() -> Result<()> {
    let configured = std::env::var("XLQY_E2E_BIND_IP")
        .context("XLQY_E2E_BIND_IP must be the Mac Tailscale IPv4 address")?;
    validate_tailscale_bind(&configured)
}

#[test]
fn magicdns_browser_e2e_rejects_a_loopback_server_bind() {
    // Arrange
    let configured = "127.0.0.1";

    // Act
    let error = validate_tailscale_bind(configured).unwrap_err();

    // Assert
    assert!(error.to_string().contains("cannot be loopback"));
}

#[test]
fn magicdns_browser_e2e_accepts_a_tailscale_server_bind() {
    // Arrange
    let configured = "100.64.0.42";

    // Act
    let result = validate_tailscale_bind(configured);

    // Assert
    assert!(result.is_ok());
}

async fn run_shell(
    server: ProductionServer,
    script_name: &str,
    scenario: &str,
    environment: Vec<(&str, String)>,
) -> Result<()> {
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join(script_name);
    let mut command = Command::new("bash");
    command.current_dir(&browser_test_dir).arg(script);
    for (name, value) in environment {
        command.env(name, value);
    }

    let process = command.output().await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "{scenario} failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_maintenance_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    require_tailscale_bind()?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-maintenance.world.json");
    const PASSWORD: &str = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant maintenance E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = player_url(
        &review_url,
        &public_host,
        server.ws_plain_addr.port(),
        "maintenance-browser-account",
        PASSWORD,
        "%E7%BB%B4%E6%8A%A4%E5%8A%A9%E6%89%8B%E7%94%B2",
    );
    let output = support::browser_env::output_dir(
        "assistant-maintenance",
        "artifacts/pwright/assistant-maintenance/latest",
    );

    // Act / Assert
    run_shell(
        server,
        "assistant-maintenance-behavior-pwright.sh",
        "Assistant maintenance Pwright E2E",
        vec![
            ("XLQY_PLAYER_URL", url),
            ("XLQY_SIMULATION_URL", backend_url),
            ("XLQY_BROWSER_OUTPUT", output),
        ],
    )
    .await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_auto_open_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    require_tailscale_bind()?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-auto-open.world.json");
    const PASSWORD: &str = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant auto-open E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = player_url(
        &review_url,
        &public_host,
        server.ws_plain_addr.port(),
        "auto-open-browser-account",
        PASSWORD,
        "%E5%BC%80%E5%8C%85%E5%8A%A9%E6%89%8B%E7%94%B2",
    );
    let output = support::browser_env::output_dir(
        "assistant-auto-open",
        "artifacts/pwright/assistant-auto-open/latest",
    );

    // Act / Assert
    run_shell(
        server,
        "assistant-auto-open-behavior-pwright.sh",
        "Assistant auto-open Pwright E2E",
        vec![
            ("XLQY_PLAYER_URL", url),
            ("XLQY_SIMULATION_URL", backend_url),
            ("XLQY_BROWSER_OUTPUT", output),
        ],
    )
    .await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_auto_open_matrix_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    require_tailscale_bind()?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-auto-open-matrix.world.json");
    const PASSWORD: &str = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant auto-open matrix E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let output = support::browser_env::output_dir(
        "assistant-auto-open-matrix",
        "artifacts/pwright/assistant-auto-open-matrix/latest",
    );

    // Act / Assert
    run_shell(
        server,
        "assistant-auto-open-matrix-pwright.sh",
        "Assistant auto-open matrix Pwright E2E",
        vec![
            (
                "XLQY_GAME_URL",
                review_url.trim_end_matches('/').to_string(),
            ),
            ("XLQY_SIMULATION_URL", backend_url.clone()),
            // The game server serves no art since db643371b.
            (
                "XLQY_ASSET_BASE",
                support::browser_env::static_asset_base(&backend_url),
            ),
            ("XLQY_SERVER_PORT", port.to_string()),
            ("XLQY_ACCOUNT", "auto-open-matrix-account".into()),
            ("XLQY_PASSWORD", PASSWORD.into()),
            ("XLQY_BROWSER_OUTPUT", output),
        ],
    )
    .await
}
