mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::ProductionServer;
use tokio::process::Command;

/// A newly registered character opens the 藏珍阁 from the HUD, sees its
/// 100,000 元宝 drawn like `KmItemShop::m_GoldNum`, types a quantity into the
/// focused source input box, presses Return, and sees the bag gain the keys
/// and the drawn balance drop (ItemShop.cpp:74-82, GameMain.cpp:3460-3461).
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright, Redis and a served Web build"]
async fn production_cash_shop_item_gold_and_quantity_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    let server = ProductionServer::spawn().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the cash shop E2E")?;
    let public_host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .context("XLQY_E2E_PUBLIC_HOST is required for MagicDNS browser URLs")?;
    let output_dir = std::env::var("XLQY_BROWSER_OUTPUT")
        .unwrap_or_else(|_| "artifacts/pwright/cash-shop/latest".into());
    let work_dir = std::env::var("XLQY_PWRIGHT_WORK_DIR")
        .unwrap_or_else(|_| "artifacts/pwright/cash-shop/work".into());
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    // The production server serves no static art; a verified serve-lib origin
    // (serving assets/ at /assets) provides it instead.
    let asset_base =
        std::env::var("XLQY_STATIC_ASSET_BASE").unwrap_or_else(|_| backend_url.clone());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("cash-shop-pwright.py"))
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

    // Assert: the browser report is the behavior proof.
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "cash shop E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    server.shutdown().await
}
