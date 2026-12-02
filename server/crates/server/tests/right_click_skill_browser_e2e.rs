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
async fn production_blank_world_right_click_casts_current_skill_browser_e2e() -> Result<()> {
    run_browser_e2e(
        "right-click-skill-pwright.py",
        "artifacts/right-click-skill/latest",
        "source-current-skill-blank-world-right-click",
        |report| accepted_cast(report, "道家/剑术/003"),
    )
    .await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_entity_right_click_targets_and_faces_monster_browser_e2e() -> Result<()> {
    run_browser_e2e(
        "right-click-entity-pwright.py",
        "artifacts/right-click-entity/latest",
        "source-current-skill-entity-right-click",
        |report| accepted_cast(report, "道家/剑术/001"),
    )
    .await
}

/// WORLD-03: a held Ctrl plus a left click on empty ground swings at the
/// monster standing on that line (GameClient GameMain.cpp:736-744).
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_ctrl_ground_click_forces_an_attack_browser_e2e() -> Result<()> {
    run_browser_e2e(
        "forced-attack-pwright.py",
        "artifacts/forced-attack/latest",
        "ctrl-left-click-forced-attack",
        |report| {
            let action = &report["after"]["last_action"];
            action["kind"] == "basic_attack"
                && action["target_id"] == "entity/npc-spawn/debug-preview/actor"
                && action["result"] == "killed"
        },
    )
    .await
}

fn accepted_cast(report: &serde_json::Value, skill: &str) -> bool {
    report["accepted"]["skill_id"] == skill && report["accepted"]["result"] == "accepted"
}

async fn run_browser_e2e(
    script: &str,
    default_output: &str,
    expected_scenario: &str,
    proves: impl Fn(&serde_json::Value) -> bool,
) -> Result<()> {
    // Arrange
    browser_bind_ip(std::env::var("XLQY_E2E_BIND_IP").ok().as_deref())?;
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/right-click-skill.world.json");
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    // The three tests of this harness share one XLQY_BROWSER_OUTPUT, and each
    // script refuses an existing output directory, so a shared root gets
    // one subdirectory (and Pwright work dir) per script.
    let output_dir = match std::env::var("XLQY_BROWSER_OUTPUT") {
        Ok(root) => PathBuf::from(root).join(script.trim_end_matches(".py")),
        Err(_) => PathBuf::from(default_output),
    };
    let output_dir = if output_dir.is_absolute() {
        output_dir
    } else {
        browser_test_dir.join(output_dir)
    };
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    let authority = format!("{public_host}:{}", server.ws_plain_addr.port());

    // Act
    let process = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()))
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--no-project")
        .arg("python")
        .arg(browser_test_dir.join(script))
        .arg("--url")
        .arg(
            std::env::var("XLQY_REVIEW_URL")
                .context("XLQY_REVIEW_URL is required for right-click browser E2E")?,
        )
        .arg("--ws-url")
        .arg(format!("ws://{authority}/ws"))
        .arg("--server-http-base")
        .arg(format!("http://{authority}"))
        // The production server serves no static art; a verified serve-lib
        // origin (serving assets/ at /assets) provides it instead.
        .arg("--asset-base")
        .arg(
            std::env::var("XLQY_STATIC_ASSET_BASE")
                .unwrap_or_else(|_| format!("http://{authority}")),
        )
        .arg("--account")
        .arg("right-click-account")
        .arg("--password")
        .arg(password)
        .arg("--character")
        .arg("右键法术甲")
        .arg("--work-dir")
        .arg(output_dir.with_extension("pwright-work"))
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
        anyhow::ensure!(
            report["status"] == "passed"
                && report["scenario"] == expected_scenario
                && proves(&report),
            "{script} browser report did not prove the expected outcome"
        );
        Ok(())
    } else {
        Err(anyhow!(
            "right-click browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}
