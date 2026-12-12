#![cfg(feature = "test-world-harness")]
//! Real-browser automatic reconnect (2026-11-23): a page logged in through
//! the login screen survives a graceful server restart, a half-open link and
//! a crash, each time resuming the same character without the login screen,
//! and a page reload logs in again by itself (记住登录状态). The character
//! is AFK-farming (仙侣助手 挂机) when each outage hits, and the assistant
//! must be running again after every reconnect (断线续挂).

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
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

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a served web client"]
async fn browser_page_reconnects_into_the_game_without_the_login_screen() -> Result<()> {
    // Arrange: the page talks to the server through a relay that can make
    // its link half-open; the server and relay listen on the Tailscale IP.
    let mut server =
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
