#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Result};
use std::path::PathBuf;
use support::browser_env;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;

/// 邮箱 + 过关烟花 on the desktop/web client: a cleared checkpoint and the
/// finale play click-through fireworks with their banners, a reward mail lights
/// the HUD envelope, and 领取 in the 邮箱 window fills the bag and the purse.
/// Last, with a mail waiting, the client reconnects through the login sequence
/// (which carries the mailbox status) on a plain and on a throttled slow link.
/// The world is the 活动大使 fixture (the character stands in 杭州城).
#[tokio::test]
#[ignore = "requires the headless Chrome CDP (tools/e2e/headless-chrome.sh) and Pwright"]
async fn production_mailbox_fireworks_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/ambassador-dialogue.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("mailbox-fireworks-pwright.py");
    let review_url = browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let output_dir = browser_env::output_dir(
        "mailbox_fireworks",
        "artifacts/pwright/mailbox-fireworks/latest",
    );
    let work_dir = browser_env::work_dir(
        "mailbox_fireworks",
        "artifacts/pwright/mailbox-fireworks/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    // The production server serves no art; a serve-lib origin of the web
    // build (assets/ at /assets) does.
    let asset_base = browser_env::static_asset_base(&backend_url);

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
        .arg("--asset-base")
        .arg(asset_base)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "邮箱 + 烟花 E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert: the browser report is the behavior proof (quiet envelope, the
    // checkpoint and finale fireworks with their banners and click-through, the
    // lit envelope with a badge, the mail's attachments, 领取 into the bag and
    // the purse, the envelope quiet again, and the reconnects on a plain and a
    // throttled link with the waiting mail still shown).
    server.shutdown().await
}
