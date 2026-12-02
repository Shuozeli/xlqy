#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/right-click-skill.world.json");

fn sha256(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        digest.update(&chunk[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[tokio::test]
#[ignore = "requires isolated Redis, a fresh release server/WASM, and headless E2E Chrome CDP"]
async fn manual_skill_and_rejection_leave_assistant_running_through_natural_ticks() -> Result<()> {
    // Arrange: browser-visible traffic stays on Tailscale. The production
    // process and test-world seeder are the existing integration harness.
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("XLQY_E2E_BIND_IP must be set to this Mac's Tailscale IP")?
        .parse()?;
    ensure!(
        !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
        "XLQY_E2E_BIND_IP must not be loopback or wildcard"
    );
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST must be the full Tailscale MagicDNS name")?;
    ensure!(
        host.ends_with(".ts.net"),
        "MagicDNS hostname must include tailnet suffix"
    );
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL must name the newly built Web site")?;
    ensure!(
        review_url.starts_with(&format!("http://{host}:")),
        "review URL must use HTTP on this Tailscale MagicDNS host for isolated ws:// gameplay"
    );
    let expected_server_sha = std::env::var("XLQY_E2E_EXPECTED_SERVER_SHA256")
        .context("pin the newly compiled release server SHA256")?;
    let expected_wasm_sha = std::env::var("XLQY_E2E_EXPECTED_WASM_SHA256")
        .context("pin the newly built Web WASM SHA256")?;
    ensure!(
        [&expected_server_sha, &expected_wasm_sha]
            .iter()
            .all(|sha| sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())),
        "expected SHA256 digests must be 64 hex characters"
    );
    let server_binary = Path::new(env!("CARGO_BIN_EXE_server"));
    ensure!(
        sha256(server_binary)? == expected_server_sha,
        "Cargo release server binary is not the pinned build"
    );
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(format!(
                "artifacts/assistant-manual-skill/{}",
                uuid::Uuid::new_v4().simple()
            ))
        });
    let output_dir = if output_dir.is_absolute() {
        output_dir
    } else {
        browser_test_dir.join(output_dir)
    };
    ensure!(!output_dir.exists(), "preserve prior browser evidence");

    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    server.pause_clock().await?;
    let provenance = output_dir.with_extension("fixture-provenance.json");
    server.write_provenance(&provenance)?;
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../test-world/tests/fixtures/right-click-skill.world.json")
        .canonicalize()?;
    let backend = format!("http://{host}:{}", server.ws_plain_addr.port());
    let websocket = format!("ws://{host}:{}/ws", server.ws_plain_addr.port());

    // Act: the Python probe begins by starting/status-checking the dedicated
    // Chrome profile; every input is a Pwright/CDP event in its own cwd.
    let process = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
        .arg("python")
        .arg(browser_test_dir.join("assistant-manual-skill-continuation-pwright.py"))
        .arg("--url")
        .arg(&review_url)
        .arg("--ws-url")
        .arg(&websocket)
        .arg("--backend-url")
        .arg(&backend)
        .arg("--expected-wasm-sha256")
        .arg(&expected_wasm_sha)
        .arg("--fixture")
        .arg(&fixture)
        .arg("--fixture-provenance")
        .arg(&provenance)
        .arg("--work-dir")
        .arg(output_dir.with_extension("pwright-work"))
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;

    // Assert: the paired report must prove both action outcomes and both
    // ordinary MainLoop counters; a screenshot/status alone is insufficient.
    let browser_result = if process.status.success() {
        (|| -> Result<()> {
            let report: serde_json::Value =
                serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
            ensure!(
                report["status"] == "passed"
                    && report["scenario"]
                        == "source-assistant-manual-skill-preserves-next-natural-mainloop"
                    && report["accepted"]["result"] == "accepted"
                    && report["rejected"]["result"] == "rejected"
                    && report["frontend_wasm"]["sha256"] == expected_wasm_sha
                    && report["checks"].as_object().is_some_and(|checks| checks
                        .values()
                        .all(|value| value.as_bool() == Some(true))),
                "manual-skill report lacks the source Assistant continuation proof"
            );
            Ok(())
        })()
    } else {
        Err(anyhow::anyhow!(
            "manual-skill browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}
