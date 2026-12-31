//! What the phone remembers between two starts.

use std::{path::PathBuf, sync::Mutex};

use super::FILES_DIR;

/// File name prefix of the per-server login preferences: the remembered
/// account and resume token of the local server are not the public one's.
pub(super) static PREF_PREFIX: Mutex<&'static str> = Mutex::new("");

pub fn remembered_account() -> Option<String> {
    load_remembered_account()
}

// ── Persistent account & stored-login helpers (`filesDir`) ──────────────────

pub(super) fn pref_file(name: &str) -> Option<PathBuf> {
    let prefix = *PREF_PREFIX.lock().unwrap();
    FILES_DIR
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.join(format!("{prefix}{name}")))
}

/// The login preferences of the 单机版 are kept apart (before the local
/// server is up, too: the login form shows its remembered account).
pub fn use_offline_preferences(offline: bool) {
    *PREF_PREFIX.lock().unwrap() = if offline { "offline-" } else { "" };
}

pub fn load_remembered_account() -> Option<String> {
    let path = pref_file("remembered-account.txt")?;
    let s = std::fs::read_to_string(path).ok()?;
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

pub fn set_remembered_account(account: Option<&str>) {
    let Some(path) = pref_file("remembered-account.txt") else {
        return;
    };
    match account.filter(|s| !s.trim().is_empty()) {
        Some(acc) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, acc.trim());
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The language of this device, for the next start.
pub fn remember_locale(locale: xlqy_core::i18n::Locale) {
    crate::phone_settings::remember_locale(FILES_DIR.lock().unwrap().as_deref(), locale);
}

/// 系统设置 of this device, one file for online and 单机版.
fn options_file() -> Option<PathBuf> {
    FILES_DIR
        .lock()
        .unwrap()
        .as_ref()
        .map(|dir| dir.join("options.ini"))
}

pub fn load_options() -> Option<String> {
    std::fs::read_to_string(options_file()?).ok()
}

pub fn save_options(raw: &str) {
    let Some(path) = options_file() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(&path, raw) {
        crate::client_log::record(&format!("settings not saved: {error}"));
    }
}

pub fn read_stored_login_raw() -> Option<String> {
    let path = pref_file("stored-login.txt")?;
    std::fs::read_to_string(path).ok()
}

pub fn write_stored_login_raw(value: Option<&str>) {
    // The token is in no log line; it is hidden in case one ever holds it.
    for part in value.unwrap_or_default().lines().skip(1) {
        crate::client_log::hide(part);
    }
    let Some(path) = pref_file("stored-login.txt") else {
        return;
    };
    match value.filter(|s| !s.is_empty()) {
        Some(v) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, v);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}
