#![cfg(feature = "test-world-harness")]
//! Real-browser automatic reconnect (2026-11-23): a page logged in through
//! the login screen survives a graceful server restart, a half-open link and
//! a crash, each time resuming the same character without the login screen,
//! and a page reload logs in again by itself (记住登录状态). The character
//! is AFK-farming (仙侣助手 挂机) when each outage hits, and the assistant
//! must be running again after every reconnect (断线续挂), unless the player
//! stopped it while the link was dead.

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{ProductionServer, SilentLink, TestWorldCredentials};
use tokio::process::Command;

const WORLD: &str = include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
const ACCOUNT: &str = "browser-social-account-a";
const CHARACTER: &str = "社交甲";
/// `GameBrowser.login` types this password on the login screen.
const PASSWORD: &str = "play";

struct Page {
    script: PathBuf,
    browser_test_dir: PathBuf,
    url: String,
    ws_url: String,
    server_http_base: String,
    asset_base: String,
    work_dir: PathBuf,
    out: PathBuf,
}

impl Page {
    fn command(&self, phase: &str, label: &str) -> Command {
        let mut command = Command::new(std::env::var("XLQY_UV").unwrap_or_else(|_| "uv".into()));
        command
            .current_dir(&self.browser_test_dir)
            .args(["run", "--no-project", "python"])
            .arg(&self.script)
            .arg(phase)
            .args(["--url", &self.url, "--ws-url", &self.ws_url])
            .args(["--server-http-base", &self.server_http_base])
            .args(["--asset-base", &self.asset_base])
            .args(["--account", ACCOUNT, "--character", CHARACTER, "--label", label])
            .arg("--afk")
            .arg("--work-dir")
            .arg(&self.work_dir)
            .arg("--out")
            .arg(&self.out)
            .kill_on_drop(true);
        command
    }

    async fn run(&self, phase: &str, label: &str) -> Result<String> {
        finish(self.command(phase, label).output().await?, phase, label)
    }
}

fn finish(output: std::process::Output, phase: &str, label: &str) -> Result<String> {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        return Err(anyhow!(
            "browser {phase} {label} failed with {}\nstdout:\n{stdout}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(stdout)
}

/// A server, a page logged in and AFK-farming, and between them a relay that
/// can make the link half-open; both listen on the Tailscale IP.
async fn farming_page() -> Result<(ProductionServer, SilentLink, Page)> {
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let link = SilentLink::start(server.ws_plain_addr).await?;
    let host = std::env::var("XLQY_E2E_PUBLIC_HOST")
        .unwrap_or_else(|_| server.ws_plain_addr.ip().to_string());
    let server_http_base = format!("http://{host}:{}", server.ws_plain_addr.port());
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let out = PathBuf::from(
        std::env::var("XLQY_BROWSER_OUTPUT").context("XLQY_BROWSER_OUTPUT is required")?,
    );
    let page = Page {
        script: browser_test_dir.join("reconnect-pwright.py"),
        browser_test_dir,
        url: std::env::var("XLQY_REVIEW_URL").context("XLQY_REVIEW_URL is required")?,
        ws_url: format!("ws://{host}:{}/ws", link.address.port()),
        asset_base: std::env::var("XLQY_STATIC_ASSET_BASE")
            .unwrap_or_else(|_| server_http_base.clone()),
        server_http_base,
        work_dir: out.with_extension("pwright-work"),
        out,
    };
    page.run("login", "start").await?;
    Ok((server, link, page))
}

/// Until the page's script left `file` beside its reports.
async fn wait_for(file: &Path) -> Result<()> {
    for _ in 0..600 {
        if file.exists() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(anyhow!("{} did not appear", file.display()))
}

/// Run `phase` of the page's script with the link dead from its `running`
/// signal to its `pressed` one.
async fn on_a_dead_link(link: &SilentLink, page: &Page, phase: &str, label: &str) -> Result<()> {
    let signal = |name: &str| page.out.join(format!("{label}.{name}"));
    let watcher = page.command(phase, label).output();
    let outage = async {
        wait_for(&signal("running")).await?;
        link.hold();
        std::fs::write(signal("cut"), "")?;
        let pressed = wait_for(&signal("pressed")).await;
        link.release();
        pressed
    };
    let (output, outage) = tokio::join!(watcher, outage);
    finish(output?, phase, label)?;
    outage
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a served web client"]
async fn a_stop_pressed_on_a_dead_link_holds_after_the_reconnect() -> Result<()> {
    // Arrange
    let (server, link, page) = farming_page().await?;

    // Act: 停止 before the page knows of the outage, then during the reconnect.
    let mut reports = Vec::new();
    for label in ["stop-on-a-dead-link", "stop-while-reconnecting"] {
        reports.push(on_a_dead_link(&link, &page, "stop", label).await);
    }

    // Assert: both, so that one failure does not hide the other.
    let failures: Vec<_> = reports.iter().filter_map(|report| report.as_ref().err()).collect();
    assert!(failures.is_empty(), "{failures:#?}");
    drop(link);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a served web client"]
async fn settings_applied_on_a_dead_link_are_saved_after_the_reconnect() -> Result<()> {
    // Arrange
    let (server, link, page) = farming_page().await?;

    // Act
    let report = on_a_dead_link(&link, &page, "save", "save-on-a-dead-link").await;

    // Assert
    report?;
    drop(link);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a served web client"]
async fn browser_page_reconnects_into_the_game_without_the_login_screen() -> Result<()> {
    // Arrange
    let (mut server, link, page) = farming_page().await?;
    let mut reports = Vec::new();

    // Act / Assert: each outage is watched by the page while it happens.
    for outage in ["graceful-restart", "half-open-link", "crash"] {
        let watcher = page.command("watch", outage).spawn()?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        match outage {
            "graceful-restart" => {
                let exit = server.restart_in_place(true).await?;
                anyhow::ensure!(exit.success(), "graceful stop exited with {exit:?}");
            }
            "half-open-link" => link.go_silent(),
            _ => {
                server.restart_in_place(false).await?;
            }
        }
        reports.push(finish(watcher.wait_with_output().await?, "watch", outage)?);
    }

    // A reload (reopening the page, restarting Electron) resumes the
    // remembered login (记住登录状态) without typing anything.
    reports.push(page.run("reload", "reload").await?);

    for report in &reports {
        println!("{report}");
    }
    drop(link);
    server.shutdown().await
}
