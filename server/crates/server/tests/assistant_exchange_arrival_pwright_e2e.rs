#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, ensure, Context, Result};
use std::net::IpAddr;
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_exchange_arrival_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange: use the existing source exchange world, but exercise its
    // out-of-range character through an actual browser and production server.
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-exchange.world.json");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for exchange arrival E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("XLQY_E2E_BIND_IP must bind the E2E server to Tailscale")?
        .parse()
        .context("XLQY_E2E_BIND_IP must be a valid IP address")?;
    ensure!(
        !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
        "the browser-facing E2E server must bind to a specific Tailscale IP"
    );
    ensure!(
        public_host.ends_with(".ts.net"),
        "XLQY_E2E_PUBLIC_HOST must be a full Tailscale MagicDNS name"
    );
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-exchange-arrival-pwright.py");
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .context("XLQY_BROWSER_OUTPUT must be a fresh immutable evidence directory")?;
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .context("XLQY_PWRIGHT_WORK_DIR must be a fresh task-specific Pwright directory")?;
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    // The game server serves no art since db643371b.
    let asset_base = support::browser_env::static_asset_base(&backend_url);
    let url = format!(
        "{}/?asset-base={asset_base}&debug-simulation=1&ws-url=ws://{public_host}:{}/ws&server-http-base={backend_url}&account=exchange-browser-account&password=dev&char=%E5%85%91%E6%8D%A2%E5%8A%A9%E6%89%8B%E5%81%9C%E6%AD%A2",
        review_url.trim_end_matches('/'),
        server.ws_plain_addr.port()
    );

    // Act: the Python probe uses real pointer events and advances only the
    // ordinary controlled world clock; it never sends an Assistant tick.
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;

    // Assert: retain the server-side fixture provenance alongside the browser
    // report, even on a failed browser assertion.
    let provenance = PathBuf::from(&output_dir).join("test-world-provenance.json");
    let provenance_result = server.write_provenance(&provenance);
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant exchange arrival Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    provenance_result?;
    browser_result?;
    shutdown_result
}
