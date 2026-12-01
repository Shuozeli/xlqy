#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;
use xlqy3_shared::models::{S2cMsg, StoredAssistantActivityKind};

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_activity_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-activity-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant activity E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/assistant-activity/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/assistant-activity/work".into());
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
            "Assistant activity Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: restart the real process and recover the server-owned profile.
    let server = server.restart().await?;
    let mut client = server.login("assistant-hud-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    let S2cMsg::AssistantSnapshot {
        config_revision,
        validated_config,
        ..
    } = recovered
    else {
        unreachable!()
    };
    anyhow::ensure!(config_revision == 1, "assistant revision was not recovered");
    anyhow::ensure!(
        validated_config.activities.len() == 5,
        "assistant activity matrix was not recovered"
    );
    for (kind, enabled) in [
        (StoredAssistantActivityKind::Pickup, true),
        (StoredAssistantActivityKind::Skin, true),
        (StoredAssistantActivityKind::Gather, true),
        (StoredAssistantActivityKind::Mine, false),
        (StoredAssistantActivityKind::Combat, true),
    ] {
        anyhow::ensure!(
            validated_config
                .activities
                .iter()
                .any(|activity| activity.kind == kind && activity.enabled == enabled),
            "assistant activity {kind:?} did not recover as enabled={enabled}"
        );
    }
    for (group, slots, expected_slots) in [
        ("attack", &validated_config.attack_skills, 6usize),
        ("support", &validated_config.support_skills, 4usize),
    ] {
        anyhow::ensure!(slots.len() == expected_slots, "wrong {group} slot count");
        for (index, slot) in slots.iter().enumerate() {
            let expected_quick_slot = (if group == "attack" {
                (index + 1) % 10
            } else {
                (index + 7) % 10
            }) as u8;
            // Assistant.dfm ComboBox61..66: 1..10 s; ComboBox81..84, the
            // fourth support row included (b76947121): 100..600 s.
            let expected_interval = if group == "attack" {
                (index as u32 + 1) * 1_000
            } else {
                (index as u32 + 1) * 100_000
            };
            anyhow::ensure!(
                slot.quick_slot == Some(expected_quick_slot)
                    && slot.skill_id.is_empty()
                    && slot.min_interval_ms == expected_interval
                    && !slot.disabled,
                "assistant {group} slot {index} did not recover: {slot:?}"
            );
        }
    }
    server.shutdown().await
}
