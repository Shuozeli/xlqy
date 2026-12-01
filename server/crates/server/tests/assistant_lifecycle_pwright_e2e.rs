#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

fn browser_url(review_url: &str, public_host: &str, port: u16) -> String {
    let backend_url = format!("http://{public_host}:{port}");
    // The game server serves no art since db643371b.
    let asset_base = support::browser_env::static_asset_base(&backend_url);
    let ws_url = format!("ws://{public_host}:{port}/ws");
    format!(
        "{}/?asset-base={asset_base}&debug-simulation=1&ws-url={ws_url}&server-http-base={backend_url}",
        review_url.trim_end_matches('/')
    )
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_start_stop_dismount_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-control-dismount.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-control-dismount-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant lifecycle E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-lifecycle",
        "artifacts/pwright/assistant-lifecycle/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-lifecycle",
        "artifacts/pwright/assistant-lifecycle/work",
    );
    let url = format!(
        "{}&account=assistant-control-account&password=dev&char=%E5%8A%A9%E6%89%8B%E6%8E%A7%E5%88%B6%E7%94%B2",
        browser_url(&review_url, &public_host, server.ws_plain_addr.port())
    );

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .arg("--account")
        .arg("assistant-control-account")
        .arg("--character")
        .arg("助手控制甲")
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant lifecycle Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_medicine_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-medicine-browser.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-medicine-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant medicine E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-medicine",
        "artifacts/pwright/assistant-medicine/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-medicine",
        "artifacts/pwright/assistant-medicine/work",
    );
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = format!(
        "{}&account=assistant-medicine-account&password=dev&char=%E5%8A%A9%E6%89%8B%E7%94%A8%E8%8D%AF%E7%94%B2",
        browser_url(&review_url, &public_host, port)
    );

    // Act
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
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant medicine Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_protection_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-protection-priority.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-protection-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant protection E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-protection",
        "artifacts/pwright/assistant-protection/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-protection",
        "artifacts/pwright/assistant-protection/work",
    );
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = format!(
        "{}&account=assistant-protection-account&password=dev&char=Art%E4%BF%9D%E6%8A%A4%E4%BC%98%E5%85%88%E6%88%98%E7%94%B2",
        browser_url(&review_url, &public_host, port)
    );

    // Act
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
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant protection Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_config_file_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-config-file-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant config-file E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-config-file",
        "artifacts/pwright/assistant-config-file/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-config-file",
        "artifacts/pwright/assistant-config-file/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant config-file Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_manual_override_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-manual-override-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant manual-override E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-manual-override",
        "artifacts/pwright/assistant-manual-override/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-manual-override",
        "artifacts/pwright/assistant-manual-override/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant manual-override Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_config_conflict_reload_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-config-conflict-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant config-conflict E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-config-conflict",
        "artifacts/pwright/assistant-config-conflict/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-config-conflict",
        "artifacts/pwright/assistant-config-conflict/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant config-conflict Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_filter_groups_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-filter-groups-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant filter-groups E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-filter-groups",
        "artifacts/pwright/assistant-filter-groups/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-filter-groups",
        "artifacts/pwright/assistant-filter-groups/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant filter-groups Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_chat_cycle_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-chat-cycle-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant chat-cycle E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-chat-cycle",
        "artifacts/pwright/assistant-chat-cycle/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-chat-cycle",
        "artifacts/pwright/assistant-chat-cycle/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant chat-cycle Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_statistics_controls_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-statistics-controls-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant statistics-control E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-statistics-controls",
        "artifacts/pwright/assistant-statistics-controls/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-statistics-controls",
        "artifacts/pwright/assistant-statistics-controls/work",
    );
    let url = browser_url(&review_url, &public_host, server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--url")
        .arg(url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant statistics-control Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_efficiency_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-efficiency.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-efficiency-behavior-pwright.sh");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant efficiency E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-efficiency",
        "artifacts/pwright/assistant-efficiency/latest",
    );
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = format!(
        "{}&account=efficiency-browser-account&password=dev&char=%E6%95%88%E7%8E%87%E4%BF%9D%E6%8A%A4%E7%94%B2",
        browser_url(&review_url, &public_host, port)
    );

    // Act
    let process = Command::new("bash")
        .current_dir(&browser_test_dir)
        .arg(script)
        .env("XLQY_PLAYER_URL", url)
        .env("XLQY_SIMULATION_URL", backend_url)
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant efficiency Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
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
async fn production_assistant_roaming_city_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-roaming-city.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-roaming-city-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant city-roaming E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-roaming-city",
        "artifacts/pwright/assistant-roaming-city/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-roaming-city",
        "artifacts/pwright/assistant-roaming-city/work",
    );
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = format!(
        "{}&account=assistant-roaming-city-account&password=dev&char=%E5%9F%8E%E5%8C%BA%E6%BC%AB%E6%B8%B8%E7%94%B2",
        browser_url(&review_url, &public_host, port)
    );

    // Act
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
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant city-roaming Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// The hero stays centred at 70% world zoom while it walks a server-authored
/// assistant Plan (design decision 39, faf2b9cb3), sampled every frame.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_assistant_roam_follow_zoom_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-roaming-city.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-roam-follow-zoom-pwright.py");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for Assistant roam camera-follow E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = support::browser_env::output_dir(
        "assistant-roam-follow-zoom",
        "artifacts/pwright/assistant-roam-follow-zoom/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "assistant-roam-follow-zoom",
        "artifacts/pwright/assistant-roam-follow-zoom/work",
    );
    let port = server.ws_plain_addr.port();
    let backend_url = format!("http://{public_host}:{port}");
    let url = format!(
        "{}&account=assistant-roaming-city-account&password=dev&char=%E5%9F%8E%E5%8C%BA%E6%BC%AB%E6%B8%B8%E7%94%B2",
        browser_url(&review_url, &public_host, port)
    );

    // Act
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
        .arg(output_dir)
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "Assistant roam camera-follow Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}
