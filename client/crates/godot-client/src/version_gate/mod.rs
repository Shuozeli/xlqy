//! Pre-login protocol and `LOGIN_VERSION` gate for the Godot Android client.
//!
//! The APK is complete (docs/mobile-redesign.md §0, owner decision): every
//! resource ships inside it, the app never downloads one at runtime, and its
//! only network connection is the game server's binary WebSocket. A client or
//! resource change is a new APK, so an outdated client is told to update and
//! is never patched in place.
//!
//! The gate keeps an outdated client from ever showing the login screen. Its
//! probe opens one WebSocket and sends `C2sResume` with an empty token. The
//! server checks the client version first (`session::resume_step`), then
//! refuses the empty token before touching storage, so the probe creates no
//! account, writes nothing, and receives one small `LoginFail` frame.

mod probe;

use std::{
    sync::{
        atomic::{AtomicU64, AtomicU8, Ordering},
        LazyLock, Mutex,
    },
    thread,
};

use probe::{probe_once, ProbeOutcome};

pub const STATE_CHECKING: u8 = 0;
pub const STATE_OK: u8 = 1;
pub const STATE_OUTDATED: u8 = 2;
const OUTDATED_DEFAULT: &str = "客户端版本已经过期，请更新客户端";
static GATE_STATE: AtomicU8 = AtomicU8::new(STATE_CHECKING);
static GATE_SEQ: AtomicU64 = AtomicU64::new(0);
static PROBE_GEN: AtomicU64 = AtomicU64::new(0);
static GATE_REASON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

/// Test override (`--xlqy-probe-version=N`, debug/E2E builds only): probe as
/// an older client to exercise the outdated screen.
static FORCE_PROBE_VERSION: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Debug, Default)]
struct GateConfig {
    ws_url: String,
    bundled_release: String,
}

static CONFIG: LazyLock<Mutex<GateConfig>> = LazyLock::new(|| Mutex::new(GateConfig::default()));

/// Set the game server URL and the release string baked into the APK, and
/// reset the gate to "checking".
pub fn configure(ws_url: String, bundled_release: String, probe_version_override: Option<u8>) {
    FORCE_PROBE_VERSION.store(probe_version_override.unwrap_or(0), Ordering::Release);
    *GATE_REASON.lock().unwrap() = String::new();
    GATE_STATE.store(STATE_CHECKING, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    *CONFIG.lock().unwrap() = GateConfig {
        ws_url,
        bundled_release,
    };
}

/// The release this APK was built as (`xlqy-update.cfg` in the APK).
pub fn current_release() -> String {
    CONFIG.lock().unwrap().bundled_release.clone()
}

pub fn is_outdated_reason(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    trimmed.contains("版本已经过期")
        || trimmed.contains("版本已过期")
        || trimmed.contains("版本过低")
        || trimmed.contains("更新客户端")
        || lower.contains("outdated")
        || lower.contains("update your client")
}

pub fn mark_outdated(reason: &str) {
    let msg = if reason.trim().is_empty() {
        OUTDATED_DEFAULT
    } else {
        reason.trim()
    };
    {
        let mut guard = GATE_REASON.lock().unwrap();
        if guard.as_str() != msg {
            *guard = msg.to_owned();
        }
    }
    if GATE_STATE.swap(STATE_OUTDATED, Ordering::AcqRel) != STATE_OUTDATED {
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
}

/// 单机版: the local server is this library's own, so the gate is open
/// (an outdated public server must not block offline play). A probe still
/// running is forgotten.
pub fn settle_offline() {
    PROBE_GEN.fetch_add(1, Ordering::AcqRel);
    GATE_REASON.lock().unwrap().clear();
    GATE_STATE.store(STATE_OK, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);
}

pub fn mark_ok_if_checking() {
    if GATE_STATE
        .compare_exchange(
            STATE_CHECKING,
            STATE_OK,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
}

pub fn observe_status(status: &str) {
    if is_outdated_reason(status) {
        mark_outdated(status);
    }
}

pub fn current_state() -> (u8, u64, String) {
    let st = GATE_STATE.load(Ordering::Acquire);
    let seq = GATE_SEQ.load(Ordering::Acquire);
    let reason = GATE_REASON.lock().unwrap().clone();
    (st, seq, reason)
}

pub fn state_label(state: u8) -> &'static str {
    match state {
        STATE_CHECKING => "checking",
        STATE_OK => "ok",
        _ => "outdated",
    }
}

fn effective_probe_login_version() -> u32 {
    match FORCE_PROBE_VERSION.load(Ordering::Acquire) {
        0 => xlqy_wire::LOGIN_VERSION,
        forced => u32::from(forced),
    }
}

fn apply_probe_outcome(my_gen: u64, outcome: ProbeOutcome) {
    if PROBE_GEN.load(Ordering::Acquire) != my_gen {
        return;
    }
    match outcome {
        ProbeOutcome::Ok | ProbeOutcome::Unreachable => mark_ok_if_checking(),
        ProbeOutcome::Outdated(reason) => mark_outdated(&reason),
    }
}

fn spawn_probe(my_gen: u64) {
    let ws_url = CONFIG.lock().unwrap().ws_url.clone();
    let probe_ver = effective_probe_login_version();

    let _ = thread::Builder::new()
        .name("xlqy-ver-probe".into())
        .spawn(move || {
            let outcome = if ws_url.is_empty() {
                ProbeOutcome::Unreachable
            } else {
                probe_once(&ws_url, probe_ver)
            };
            apply_probe_outcome(my_gen, outcome);
        });
}

/// Probe the server once in the background. Until it answers, the gate stays
/// "checking"; an unreachable server opens the login screen, which then shows
/// the normal connection status.
pub fn start_probe() {
    let my_gen = PROBE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    if GATE_STATE.load(Ordering::Acquire) != STATE_OUTDATED {
        GATE_STATE.store(STATE_CHECKING, Ordering::Release);
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
    spawn_probe(my_gen);
}

/// Explicit recheck ("重新检测") triggered by the user from the outdated
/// screen: always resets `STATE_OUTDATED` back to `STATE_CHECKING`, clears the
/// cached reason, and launches a fresh probe so transient failures can recover.
pub fn recheck_probe() {
    let my_gen = reset_for_recheck();
    spawn_probe(my_gen);
}

fn reset_for_recheck() -> u64 {
    let my_gen = PROBE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    GATE_REASON.lock().unwrap().clear();
    GATE_STATE.store(STATE_CHECKING, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    my_gen
}

#[cfg(test)]
mod tests;
