#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str =
    include_str!("../../test-world/tests/fixtures/assistant-cached-combat-loss.world.json");

#[test]
fn cached_combat_loss_world_declares_the_source_city_spawn_and_companion() {
    // Arrange
    let declaration = WORLD;

    // Act
    let world = xlqy3_test_world::parse(declaration).expect("strict test-world declaration");

    // Assert
    let character = &world.accounts[0].characters[0];
    assert_eq!(world.id, "assistant/cached-combat-loss");
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
    assert_eq!(character.name, "助手甲");
    assert_eq!(character.location.map, "杭州城");
    assert_eq!(
        (character.location.x, character.location.y),
        (17_952, 7_216)
    );
    assert_eq!(character.equipment.len(), 1);
}

fn sha256(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        digest.update(&chunk[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[tokio::test]
#[ignore = "requires isolated Redis, pinned release server/Web WASM, and headless E2E Chrome CDP"]
async fn vanished_cached_enemy_skips_b_until_the_following_natural_mainloop() -> Result<()> {
    // Arrange: the existing test-world harness seeds one controlled production
    // session; the browser probe uses only its real FlatBuffers/WebSocket path.
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("XLQY_E2E_BIND_IP must be this Mac's Tailscale IP")?
        .parse()?;
    ensure!(
        !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
        "XLQY_E2E_BIND_IP cannot be loopback or wildcard"
    );
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST must be the full Tailscale MagicDNS name")?;
    ensure!(
        host.ends_with(".ts.net"),
        "MagicDNS hostname needs the tailnet suffix"
    );
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL must identify a verified serve-lib Web route")?;
    ensure!(
        review_url.starts_with(&format!("http://{host}:")),
        "review URL must use the full Tailscale MagicDNS host"
    );
    let expected_server_sha = std::env::var("XLQY_E2E_EXPECTED_SERVER_SHA256")
        .context("pin the newly compiled release server SHA-256")?;
    let expected_wasm_sha = std::env::var("XLQY_E2E_EXPECTED_WASM_SHA256")
        .context("pin the served Web WASM SHA-256")?;
    ensure!(
        [&expected_server_sha, &expected_wasm_sha]
            .iter()
            .all(|sha| sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())),
        "expected SHA-256 digests must be 64 hex characters"
    );
    let binary = Path::new(env!("CARGO_BIN_EXE_server"));
    ensure!(
        sha256(binary)? == expected_server_sha,
        "release binary SHA mismatch"
    );
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(format!(
                "artifacts/assistant-cached-combat-loss/{}",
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
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../test-world/tests/fixtures/assistant-cached-combat-loss.world.json")
        .canonicalize()?;
    ensure!(
        sha256(&fixture)? == format!("{:x}", Sha256::digest(WORLD.as_bytes())),
        "declared world fixture changed"
    );
    let provenance = output_dir.with_extension("fixture-provenance.json");
    server.write_provenance(&provenance)?;
    let backend = format!("http://{host}:{}", server.ws_plain_addr.port());
    let websocket = format!("ws://{host}:{}/ws", server.ws_plain_addr.port());

    // Act: Chrome/Pwright drives the ordinary UI, while isolated debug HTTP
    // only arranges world actors and advances acknowledged 40 ms frames.
    let process = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
        .arg("--offline")
        .arg("python")
        .arg(browser_test_dir.join("assistant-cached-combat-loss-pwright.py"))
        .arg("--url")
        .arg(&review_url)
        .arg("--ws-url")
        .arg(&websocket)
        .arg("--backend-url")
        .arg(&backend)
        .arg("--expected-wasm-sha256")
        .arg(&expected_wasm_sha)
        .arg("--fixture-provenance")
        .arg(&provenance)
        .arg("--work-dir")
        .arg(output_dir.with_extension("pwright-work"))
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;

    // Assert: keep failed evidence and always tear down only this isolated
    // child. A green browser exit without each explicit gate is not proof.
    let browser_result = if process.status.success() {
        (|| -> Result<()> {
            let report: serde_json::Value =
                serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
            ensure!(
                report["status"] == "passed"
                    && report["browser_e2e"] == true
                    && report["scenario"]
                        == "source-assistant-cached-combat-target-lost-next-callback"
                    && report["wasm"]["sha256"] == expected_wasm_sha
                    && report["after_lost_callback"]["assistant"]["target_entity_id"] == ""
                    && report["after_reacquire"]["assistant"]["target_entity_id"]
                        == "entity/npc-spawn/debug-combat-showcase/玄灵兽/000"
                    && report["checks"].as_object().is_some_and(|checks| checks
                        .values()
                        .all(|value| value.as_bool() == Some(true))),
                "browser report lacks cached-target source cadence proof"
            );
            Ok(())
        })()
    } else {
        Err(anyhow::anyhow!(
            "cached-combat-loss browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}
