//! Native background WebSocket transport (`tungstenite` + `rustls` + `webpki-roots`)
//! speaking `engine_wire` (`rk1`) + `xlqy_wire` (`LOGIN_VERSION = 2`).

mod maps;
mod prefs;
mod send;
mod socket;
mod worker;

pub use maps::{fetch_map, fetch_path, fetch_remote_path, prefetch_map};
pub use prefs::{
    load_options, load_remembered_account, read_stored_login_raw, remember_locale,
    remembered_account, save_options, set_remembered_account, use_offline_preferences,
    write_stored_login_raw,
};
pub use send::{
    send_bytes, send_move, send_run, send_set_locale, send_stand, send_use_portal, try_send_bytes,
};
pub use socket::set_app_paused;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self},
        Arc, LazyLock, Mutex,
    },
    thread,
};

use prefs::{pref_file, PREF_PREFIX};
use socket::{ActiveSocket, ACTIVE_SOCKET, CONNECTING, LOST, OPEN};
use worker::run_ws_worker;

use crate::{
    apk_pack::NativeAssetStore,
    catalogue_memory::{built_in_name, file_name, CatalogueMemory},
    error_report::{note, Topic},
    ConnStatus,
};

static WS_URL: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("wss://game.example.com/ws".to_owned()));

static FILES_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

static ASSET_STORE: LazyLock<Mutex<Option<Arc<NativeAssetStore>>>> =
    LazyLock::new(|| Mutex::new(None));

static CATALOGUE: LazyLock<CatalogueMemory> = LazyLock::new(CatalogueMemory::default);

/// The public server's socket, kept while the 单机版 points `WS_URL` at the
/// local server.
static ONLINE_WS_URL: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

pub fn configure(ws_url: String, files_dir: Option<PathBuf>, store: Arc<NativeAssetStore>) {
    if !ws_url.is_empty() {
        *WS_URL.lock().unwrap() = ws_url;
    }
    *ONLINE_WS_URL.lock().unwrap() = WS_URL.lock().unwrap().clone();
    crate::client_log::hide_address(&ws_url_string());
    *FILES_DIR.lock().unwrap() = files_dir;
    let locale = xlqy_core::i18n::Locale::ZhCn;
    if let Some(bytes) = store.read_catalogue_bytes(built_in_name(locale)) {
        CATALOGUE.install_built_in(locale, &bytes, crate::platform_inbound::dispatch_s2c);
    }
    *ASSET_STORE.lock().unwrap() = Some(store);
}

/// The APK's own catalogue for `locale`.
fn built_in_catalogue(locale: xlqy_core::i18n::Locale) -> Option<Vec<u8>> {
    let store = ASSET_STORE.lock().unwrap().clone()?;
    store.read_catalogue_bytes(built_in_name(locale))
}

/// Install the catalogue this login names (on the socket's thread).
fn prepare_catalogue(locale: xlqy_core::i18n::Locale) -> u64 {
    let record = pref_file(file_name(locale));
    CATALOGUE.prepare(
        locale,
        record.as_deref(),
        || built_in_catalogue(locale),
        crate::platform_inbound::dispatch_s2c,
    )
}

/// Keep a catalogue the server sent, on a thread of its own.
fn keep_catalogue(frame: &[u8]) {
    if !xlqy_wire::catalogue_asset::is_catalogue_frame(frame) {
        return;
    }
    let Some((locale, path)) = CATALOGUE.received(frame, |locale| pref_file(file_name(locale)))
    else {
        return;
    };
    let frame = frame.to_vec();
    let _ = thread::Builder::new()
        .name("xlqy-catalogue".into())
        .spawn(move || {
            let kept = CATALOGUE.keep(&frame, locale, &path, || built_in_catalogue(locale));
            if let Err(error) = kept {
                crate::client_log::record(&format!("the item catalogue is not kept: {error}"));
            }
        });
}

pub(crate) fn conn_display() -> ConnStatus {
    let guard = ACTIVE_SOCKET.lock().unwrap();
    match guard.as_ref().map(|s| s.state.load(Ordering::Acquire)) {
        Some(CONNECTING) => ConnStatus::Connecting,
        Some(OPEN) => ConnStatus::Live,
        _ => ConnStatus::Lost,
    }
}

/// The session worker may already have exited when ReturnToLogin is applied.
pub(crate) fn send_revoke(frame: Vec<u8>) {
    let url = ws_url_string();
    let result = thread::Builder::new()
        .name("xlqy-revoke".into())
        .spawn(move || {
            if worker::send_revoke(&url, frame).is_err() {
                note(Topic::Connection, "could not revoke remembered login");
            }
        });
    if result.is_err() {
        note(Topic::Connection, "could not start revoke worker");
    }
}

pub fn disconnect() {
    if let Some(prev) = ACTIVE_SOCKET.lock().unwrap().take() {
        prev.close();
    }
}

pub fn connect(account: String, password: String, resume_token: Option<xlqy_app::ResumeToken>) {
    // Outdated client gate: refuse opening a real login socket if marked outdated.
    if crate::version_gate::current_state().0 == crate::version_gate::STATE_OUTDATED {
        crate::SESSION_INBOX
            .lock()
            .unwrap()
            .push(xlqy_app::SessionEvent::LoginFailed(
                crate::version_gate::current_state().2,
            ));
        return;
    }

    if let Some(prev) = ACTIVE_SOCKET.lock().unwrap().take() {
        prev.close();
    }

    let url = WS_URL.lock().unwrap().clone();
    crate::client_log::hide_address(&url);
    crate::client_log::hide(&account);
    crate::client_log::hide(&password);
    if let Some(token) = resume_token.as_ref() {
        crate::client_log::hide(&token.0);
    }
    let locale = xlqy_core::i18n::ui_locale();
    let (tx, rx) = mpsc::sync_channel(256);
    let state = Arc::new(AtomicU8::new(CONNECTING));
    let cancelled = Arc::new(AtomicBool::new(false));

    let w_state = Arc::clone(&state);
    let w_cancel = Arc::clone(&cancelled);

    let _ = thread::Builder::new()
        .name("xlqy-godot-ws".into())
        .spawn(move || {
            let outcome = run_ws_worker(
                &url,
                &account,
                &password,
                resume_token.as_ref(),
                locale,
                rx,
                &w_state,
                &w_cancel,
            );
            if let Err(err) = outcome {
                crate::client_log::record(&format!("ws closed: {err}"));
                note(Topic::Connection, &format!("closed: {err}"));
            }
            w_state.store(LOST, Ordering::Release);
            if !w_cancel.load(Ordering::Acquire) {
                crate::SESSION_INBOX
                    .lock()
                    .unwrap()
                    .push(xlqy_app::SessionEvent::ConnectionInterrupted);
            }
        });

    *ACTIVE_SOCKET.lock().unwrap() = Some(ActiveSocket {
        tx,
        state,
        cancelled,
    });
}

pub fn ws_url_string() -> String {
    WS_URL.lock().unwrap().clone()
}

/// Point the game socket at the embedded local server (`Some(port)`, 单机版)
/// or back at the public server (`None`). Closes the current socket.
pub fn use_local_server(port: Option<u16>) {
    disconnect();
    match port {
        Some(port) => {
            *WS_URL.lock().unwrap() = format!("ws://127.0.0.1:{port}/ws");
            *PREF_PREFIX.lock().unwrap() = "offline-";
        }
        None => {
            let online = ONLINE_WS_URL.lock().unwrap().clone();
            if !online.is_empty() {
                *WS_URL.lock().unwrap() = online;
            }
            *PREF_PREFIX.lock().unwrap() = "";
        }
    }
}

#[cfg(test)]
mod tests;
