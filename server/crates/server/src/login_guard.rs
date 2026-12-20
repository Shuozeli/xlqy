//! Thin xlqy3 adapter over [`engine_session::guard`].
//!
//! Core rate-limiting, lockout, and per-IP concurrent session leasing live in
//! `realmkit`'s `engine-session` crate; this module only bridges axum's
//! [`HeaderMap`] and provides localized player-facing messages.

use std::time::Duration;

use axum::http::HeaderMap;

pub(crate) use engine_session::guard::{ActiveSessionLease, LoginGuard, LoginOrigin};

/// Maximum distinct accounts simultaneously logged in from one IP address
/// (matches `engine_session::guard::LoginGuardConfig::default()`).
pub(crate) const MAX_CONCURRENT_ACCOUNTS_PER_IP: usize = 3;

/// Extract a [`LoginOrigin`] from HTTP request headers (`X-Forwarded-For`).
pub(crate) fn origin_from_headers(headers: &HeaderMap) -> LoginOrigin {
    LoginOrigin::from_forwarded_for(
        headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    )
}

/// What the player reads while waiting after too many wrong passwords.
pub(crate) fn wait_message(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60).max(1);
    xlqy3_shared::tr!("密码输错次数太多，请{}分钟后再试", minutes)
}

/// Message shown when an IP already has [`MAX_CONCURRENT_ACCOUNTS_PER_IP`]
/// distinct accounts logged in.
pub(crate) fn ip_limit_message() -> String {
    xlqy3_shared::tr!(
        "同一IP最多同时登录{}个账号",
        MAX_CONCURRENT_ACCOUNTS_PER_IP
    )
}

#[cfg(test)]
mod tests;
