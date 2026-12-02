//! Environment of the real-browser E2E harnesses (Chrome CDP + Pwright/Playwright).
//!
//! Every browser test reads its settings through this module, so the list below
//! is the complete contract. A missing required variable fails the test with a
//! message that names it.
//!
//! | Variable | Required | Meaning |
//! |---|---|---|
//! | `XLQY_REVIEW_URL` | yes | Page origin serving the built web client (for example a serve-lib route of a `build_web_client.sh` tree). |
//! | `XLQY_E2E_PUBLIC_HOST` | yes (MagicDNS tests) | Host name the page uses to reach the throwaway test server; not `localhost` / `127.0.0.1`. |
//! | `XLQY_E2E_BIND_IP` | yes (MagicDNS tests) | Non-loopback address the test server binds (the Tailscale IP). |
//! | `XLQY_CDP_URL` | yes (Playwright tests) | Chrome DevTools endpoint: the Docker headless Chromium from `tools/e2e/headless-chrome.sh start`, `http://127.0.0.1:9223`. |
//! | `XLQY_STATIC_ASSET_BASE` | recommended | Static origin of `assets/` (the same serve-lib tree). The game server serves no art since db643371b, so without it a test falls back to the server address and the map never loads. |
//! | `XLQY_BROWSER_OUTPUT` | no | Evidence root; each test writes to `<root>/<test name>`. |
//! | `XLQY_PWRIGHT_WORK_DIR` | no | Pwright state root; each test uses `<root>/<test name>`. |
//! | `XLQY_REDIS_URL` | yes | Isolated Redis for the throwaway test servers. |
//! | `XLQY_PNPM` / `XLQY_UV` | no | Override the `pnpm` / `uv` executables. |
#![allow(dead_code)]

use anyhow::{anyhow, Result};
use std::path::PathBuf;

/// The value of a required browser-harness variable, or an error naming it.
pub fn require(name: &str) -> Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(anyhow!(
            "{name} is required for browser E2E (see tests/support/browser_env.rs for the full list)"
        )),
    }
}

/// Static asset origin of the page: `XLQY_STATIC_ASSET_BASE` when set, else
/// `fallback` (the test server address, which serves no art).
pub fn static_asset_base(fallback: &str) -> String {
    std::env::var("XLQY_STATIC_ASSET_BASE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn per_test(root_var: &str, test: &str, default: &str) -> PathBuf {
    match std::env::var(root_var) {
        Ok(root) if !root.trim().is_empty() => {
            // Harness scripts create their own directory non-recursively
            // (`mkdir(outputDir)`), so the shared root must already exist.
            let root = PathBuf::from(root);
            let _ = std::fs::create_dir_all(&root);
            root.join(test)
        }
        _ => PathBuf::from(default),
    }
}

/// Evidence directory of one test: `$XLQY_BROWSER_OUTPUT/<test>` or `default`.
pub fn output_dir(test: &str, default: &str) -> String {
    per_test("XLQY_BROWSER_OUTPUT", test, default)
        .to_string_lossy()
        .into_owned()
}

/// Pwright working directory of one test: `$XLQY_PWRIGHT_WORK_DIR/<test>` or `default`.
pub fn work_dir(test: &str, default: &str) -> String {
    per_test("XLQY_PWRIGHT_WORK_DIR", test, default)
        .to_string_lossy()
        .into_owned()
}
