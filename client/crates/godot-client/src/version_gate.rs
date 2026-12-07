//! Pre-login server protocol & `LOGIN_VERSION` gate + native differential
//! online hot-updater for the Godot Android client.
//!
//! Guarantees an outdated client NEVER renders `LoginScreen` (0 ms login flash)
//! and supports differential hot-updating (`content-index.bin`, `catalogue/*.fbs`,
//! optional `xlqy-patch.pck`, and newly added asset packs) into
//! `filesDir/xlqy-hot-update/current/` while reusing the ~1 GB bundled APK shards.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};
use ring::digest::{digest, SHA256};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde_json::json;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tungstenite::http::HeaderValue;
use tungstenite::Message;

use crate::apk_pack::NativeAssetStore;

/// Official XLQY release Ed25519 verifying key (`release-ed25519.key.pub`).
pub const TRUSTED_RELEASE_PUBKEY_HEX: &str =
    "eb126f1ca26569b35701a61c63f46221ad1be9a3573bd3e56f26275baffeb652";
pub const GODOT_PCK_SIGNING_DOMAIN: &str = "XLQY-GODOT-PCK-V1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GodotPckManifest {
    pub rel_path: String,
    pub size: usize,
    pub sha256_hex: String,
    pub pubkey_hex: String,
    pub sig_hex: String,
}

pub const STATE_CHECKING: u8 = 0;
pub const STATE_OK: u8 = 1;
pub const STATE_OUTDATED: u8 = 2;

static GATE_STATE: AtomicU8 = AtomicU8::new(STATE_CHECKING);
static GATE_SEQ: AtomicU64 = AtomicU64::new(0);
static PROBE_GEN: AtomicU64 = AtomicU64::new(0);
static GATE_REASON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

/// Optional test override (`--xlqy-probe-version=1` from Suite 15) cleared once
/// an in-app hot-update activates a new release in this session.
static FORCE_PROBE_VERSION: AtomicU8 = AtomicU8::new(0);
static HOT_UPDATE_APPLIED_IN_PROCESS: AtomicBool = AtomicBool::new(false);
static PENDING_PCK_RELOAD: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Clone, Debug)]
pub struct UpdaterConfig {
    pub ws_url: String,
    pub origins: Vec<String>,
    pub bundled_release: String,
    pub hot_update_root: Option<PathBuf>,
    pub extra_pck_pubkey_hex: Option<String>,
    pub store: Option<Arc<NativeAssetStore>>,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            ws_url: String::new(),
            origins: Vec::new(),
            bundled_release: "xlqy@0.8.26".to_owned(),
            hot_update_root: None,
            extra_pck_pubkey_hex: None,
            store: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct UpdaterState {
    pub phase: &'static str,
    pub pct: u8,
    pub detail: String,
    pub release: String,
    pub remote_release: String,
    pub loaded_pck: String,
    pub pck_loaded_ok: bool,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            phase: "idle",
            pct: 0,
            detail: String::new(),
            release: "xlqy@0.8.26".to_owned(),
            remote_release: String::new(),
            loaded_pck: String::new(),
            pck_loaded_ok: false,
        }
    }
}

static CONFIG: LazyLock<Mutex<UpdaterConfig>> = LazyLock::new(|| Mutex::new(UpdaterConfig::default()));
static UPDATER_STATE: LazyLock<Mutex<UpdaterState>> =
    LazyLock::new(|| Mutex::new(UpdaterState::default()));
static UPDATE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

pub fn configure(
    ws_url: String,
    origins: Vec<String>,
    bundled_release: String,
    probe_version_override: Option<u8>,
    hot_update_root: Option<PathBuf>,
    extra_pck_pubkey_hex: Option<String>,
    store: Arc<NativeAssetStore>,
) {
    let active_release = read_active_release(hot_update_root.as_deref(), &bundled_release);
    if let Some(v) = probe_version_override {
        FORCE_PROBE_VERSION.store(v, Ordering::Release);
    } else {
        FORCE_PROBE_VERSION.store(0, Ordering::Release);
    }
    HOT_UPDATE_APPLIED_IN_PROCESS.store(false, Ordering::Release);
    *GATE_REASON.lock().unwrap() = String::new();
    GATE_STATE.store(STATE_CHECKING, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);

    // Cold-boot reload of previously verified hot-updated Godot `.pck` if present
    let mut cold_boot_pck = None;
    if let Some(root) = hot_update_root.as_deref() {
        let pck_file = root.join("current/godot/main.pck");
        let meta_file = root.join("current/godot/main.pck.meta");
        if let (Ok(bytes), Ok(meta_raw)) = (std::fs::read(&pck_file), std::fs::read_to_string(&meta_file)) {
            if let Ok(manifest) = parse_godot_pck_meta(meta_raw.trim()) {
                if verify_godot_pck_bytes(&manifest, &bytes, extra_pck_pubkey_hex.as_deref()).is_ok() {
                    cold_boot_pck = Some(pck_file);
                }
            }
        }
    }
    *PENDING_PCK_RELOAD.lock().unwrap() = cold_boot_pck;

    {
        let mut st = UPDATER_STATE.lock().unwrap();
        st.phase = "idle";
        st.pct = 0;
        st.detail.clear();
        st.release = active_release;
        st.remote_release.clear();
        st.loaded_pck.clear();
        st.pck_loaded_ok = false;
    }
    *CONFIG.lock().unwrap() = UpdaterConfig {
        ws_url,
        origins,
        bundled_release,
        hot_update_root,
        extra_pck_pubkey_hex,
        store: Some(store),
    };
}

fn read_active_release(hot_update_root: Option<&Path>, bundled_release: &str) -> String {
    if let Some(root) = hot_update_root {
        let rel_file = root.join("current/release.txt");
        if let Ok(text) = std::fs::read_to_string(rel_file) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    bundled_release.to_owned()
}

pub fn current_release() -> String {
    UPDATER_STATE.lock().unwrap().release.clone()
}

pub fn take_pending_pck() -> Option<PathBuf> {
    PENDING_PCK_RELOAD.lock().unwrap().take()
}

pub fn report_pck_loaded(path: String, ok: bool) {
    let mut st = UPDATER_STATE.lock().unwrap();
    st.loaded_pck = path;
    st.pck_loaded_ok = ok;
}

pub fn updater_state_json() -> String {
    let st = UPDATER_STATE.lock().unwrap();
    json!({
        "phase": st.phase,
        "pct": st.pct,
        "detail": st.detail,
        "release": st.release,
        "remoteRelease": st.remote_release,
        "loadedPck": st.loaded_pck,
        "pckLoadedOk": st.pck_loaded_ok,
    })
    .to_string()
}

fn decode_hex(hex_str: &str) -> Option<Vec<u8>> {
    if hex_str.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(hex_str.len() / 2);
    let bytes = hex_str.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

pub fn parse_godot_pck_meta(meta: &str) -> Result<GodotPckManifest, String> {
    let parts: Vec<&str> = meta.split_whitespace().collect();
    if parts.len() != 4 {
        return Err("xlqy-godot-pck requires '<rel_path> <size> <sha256> <pubkey>:<sig>'".into());
    }
    let rel_path = parts[0];
    if !rel_path.starts_with("godot/main-")
        || !rel_path.ends_with(".pck")
        || rel_path.contains("..")
    {
        return Err(format!("invalid godot pck path: {rel_path}"));
    }
    let size = parts[1]
        .parse::<usize>()
        .map_err(|_| "invalid godot pck size".to_owned())?;
    let sha256_hex = parts[2].to_ascii_lowercase();
    if sha256_hex.len() != 64 || decode_hex(&sha256_hex).is_none() {
        return Err("invalid godot pck sha256".into());
    }
    if rel_path != format!("godot/main-{}.pck", &sha256_hex[..16]) {
        return Err("godot pck filename does not match sha256 prefix".into());
    }
    let Some((pub_str, sig_str)) = parts[3].split_once(':') else {
        return Err("missing Ed25519 signature in xlqy-godot-pck".into());
    };
    let pubkey_hex = pub_str.to_ascii_lowercase();
    let sig_hex = sig_str.to_ascii_lowercase();
    if pubkey_hex.len() != 64
        || sig_hex.len() != 128
        || decode_hex(&pubkey_hex).is_none()
        || decode_hex(&sig_hex).is_none()
    {
        return Err("malformed Ed25519 pubkey or signature hex".into());
    }
    Ok(GodotPckManifest {
        rel_path: rel_path.to_owned(),
        size,
        sha256_hex,
        pubkey_hex,
        sig_hex,
    })
}

pub fn verify_godot_pck_bytes(
    manifest: &GodotPckManifest,
    bytes: &[u8],
    extra_pubkey_hex: Option<&str>,
) -> Result<(), String> {
    if bytes.len() != manifest.size {
        return Err(format!(
            "godot pck length mismatch: got {}, expected {}",
            bytes.len(),
            manifest.size
        ));
    }
    if bytes.len() < 4 || &bytes[..4] != b"GDPC" {
        return Err("godot pck missing GDPC magic header".into());
    }
    let actual_sha = encode_hex(digest(&SHA256, bytes).as_ref());
    if actual_sha != manifest.sha256_hex {
        return Err("godot pck sha256 mismatch".into());
    }
    let extra_norm = extra_pubkey_hex.map(|s| s.trim().to_ascii_lowercase());
    let key_trusted = manifest.pubkey_hex == TRUSTED_RELEASE_PUBKEY_HEX
        || extra_norm.as_deref() == Some(manifest.pubkey_hex.as_str());
    if !key_trusted {
        return Err("godot pck signed by untrusted Ed25519 key".into());
    }
    let pub_bytes = decode_hex(&manifest.pubkey_hex).ok_or_else(|| "bad pubkey".to_owned())?;
    let sig_bytes = decode_hex(&manifest.sig_hex).ok_or_else(|| "bad sig".to_owned())?;
    let msg = format!(
        "{GODOT_PCK_SIGNING_DOMAIN}:{}:{}:{}",
        manifest.rel_path, manifest.size, manifest.sha256_hex
    );
    UnparsedPublicKey::new(&ED25519, &pub_bytes)
        .verify(msg.as_bytes(), &sig_bytes)
        .map_err(|_| "godot pck Ed25519 signature verification failed".to_owned())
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
        "客户端版本已经过期，请更新客户端"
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
    start_online_update(false);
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
    if HOT_UPDATE_APPLIED_IN_PROCESS.load(Ordering::Acquire) {
        return xlqy_wire::LOGIN_VERSION;
    }
    let forced = FORCE_PROBE_VERSION.load(Ordering::Acquire);
    if forced > 0 {
        u32::from(forced)
    } else {
        xlqy_wire::LOGIN_VERSION
    }
}

/// Non-blocking pre-flight update check on launch when an explicit update origin
/// is configured, keeping `GATE_STATE == STATE_CHECKING` (0 ms Login flash) until
/// preflight + WebSocket version probe finish.
pub fn run_preflight_and_start_probe() {
    let cfg = CONFIG.lock().unwrap().clone();
    if !cfg.origins.is_empty()
        && FORCE_PROBE_VERSION.load(Ordering::Acquire) == 0
        && UPDATE_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        GATE_STATE.store(STATE_CHECKING, Ordering::Release);
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
        let _ = thread::Builder::new()
            .name("xlqy-preflight".into())
            .spawn(move || {
                let outcome = perform_hot_update(&cfg, false, Duration::from_secs(10));
                let updated = match outcome {
                    Ok(v) => v,
                    Err(err) => {
                        set_updater_progress("error", 0, err, None);
                        false
                    }
                };
                UPDATE_IN_FLIGHT.store(false, Ordering::Release);
                if !updated {
                    start_probe();
                }
            });
    } else {
        start_probe();
    }
}

pub fn start_probe() {
    let my_gen = PROBE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    if GATE_STATE.load(Ordering::Acquire) != STATE_OUTDATED {
        GATE_STATE.store(STATE_CHECKING, Ordering::Release);
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
    let ws_url = CONFIG.lock().unwrap().ws_url.clone();
    let probe_ver = effective_probe_login_version();

    let _ = thread::Builder::new()
        .name("xlqy-ver-probe".into())
        .spawn(move || {
            if ws_url.is_empty() {
                if PROBE_GEN.load(Ordering::Acquire) == my_gen {
                    mark_ok_if_checking();
                }
                return;
            }
            match probe_once(&ws_url, probe_ver) {
                ProbeOutcome::Ok => {
                    if PROBE_GEN.load(Ordering::Acquire) == my_gen {
                        GATE_STATE.store(STATE_OK, Ordering::Release);
                        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
                    }
                }
                ProbeOutcome::Outdated(reason) => {
                    if PROBE_GEN.load(Ordering::Acquire) == my_gen {
                        mark_outdated(&reason);
                    }
                }
                ProbeOutcome::Unreachable => {
                    // Network offline/unreachable is not a version mismatch: allow Login screen
                    // so normal connection status can be displayed, unless forced outdated test.
                    if PROBE_GEN.load(Ordering::Acquire) == my_gen {
                        mark_ok_if_checking();
                    }
                }
            }
        });
}

enum ProbeOutcome {
    Ok,
    Outdated(String),
    Unreachable,
}

fn set_probe_timeouts(ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>) {
    let tcp = match ws.get_mut() {
        tungstenite::stream::MaybeTlsStream::Plain(s) => Some(s),
        tungstenite::stream::MaybeTlsStream::Rustls(tls) => Some(tls.get_mut()),
        _ => None,
    };
    if let Some(stream) = tcp {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    }
}

fn connect_probe_ws(
    req: tungstenite::http::Request<()>,
) -> Result<
    (
        tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
        tungstenite::handshake::client::Response,
    ),
    tungstenite::Error,
> {
    if req.uri().scheme_str() == Some("ws") {
        if let Some(host) = req.uri().host() {
            let port = req.uri().port_u16().unwrap_or(80);
            use std::net::ToSocketAddrs;
            if let Ok(mut addrs) = (host, port).to_socket_addrs() {
                if let Some(addr) = addrs.next() {
                    let tcp = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))
                        .map_err(tungstenite::Error::Io)?;
                    let _ = tcp.set_nodelay(true);
                    let _ = tcp.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = tcp.set_write_timeout(Some(Duration::from_secs(2)));
                    return tungstenite::client(
                        req,
                        tungstenite::stream::MaybeTlsStream::Plain(tcp),
                    )
                    .map_err(|e| match e {
                        tungstenite::HandshakeError::Failure(err) => err,
                        tungstenite::HandshakeError::Interrupted(_) => {
                            tungstenite::Error::Io(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "ws handshake interrupted",
                            ))
                        }
                    });
                }
            }
        }
    }
    tungstenite::connect(req)
}

fn probe_once(ws_url: &str, login_version: u32) -> ProbeOutcome {
    let Ok(mut req) = ws_url.into_client_request() else {
        return ProbeOutcome::Unreachable;
    };
    if let Ok(hv) = HeaderValue::from_str(SUBPROTOCOL) {
        req.headers_mut().insert(SEC_WEBSOCKET_PROTOCOL, hv);
    }
    let Ok((mut ws, resp)) = connect_probe_ws(req) else {
        return ProbeOutcome::Unreachable;
    };
    set_probe_timeouts(&mut ws);
    let agreed = resp
        .headers()
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if agreed != SUBPROTOCOL {
        let _ = ws.close(None);
        return ProbeOutcome::Outdated("客户端协议版本已经过期，请更新客户端".into());
    }

    let mut link = ClientLink::new(Protocol::Engine, 4 * 1024 * 1024);
    let login_payload = xlqy_wire::i18n_link::encode_login_localized(
        "__xlqy_version_probe__",
        "__probe__",
        login_version,
        xlqy_core::OnlineClient::Desktop,
        xlqy_core::i18n::Locale::ZhCn,
    );
    if ws.send(Message::Binary(link.send(login_payload).into())).is_err() {
        return ProbeOutcome::Unreachable;
    }

    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match ws.read() {
            Ok(Message::Binary(bytes)) => match link.receive(&bytes) {
                Ok(items) => {
                    for item in items {
                        match item {
                            Received::Game(write) => {
                                let _ = ws.close(None);
                                if let Some(frames) = xlqy_wire::split_frames(&write) {
                                    for frame in frames {
                                        match xlqy_wire::decode_s2c(frame) {
                                            xlqy_wire::S2cKind::LoginFail(reason)
                                                if is_outdated_reason(&reason) =>
                                            {
                                                return ProbeOutcome::Outdated(reason);
                                            }
                                            xlqy_wire::S2cKind::Kick(reason)
                                                if is_outdated_reason(&reason) =>
                                            {
                                                return ProbeOutcome::Outdated(reason);
                                            }
                                            _ => {}
                                        }
                                    }
                                    return ProbeOutcome::Ok;
                                }
                                return ProbeOutcome::Outdated("客户端通信协议已过期，请更新客户端".into());
                            }
                            Received::Reply(r) => {
                                let _ = ws.send(Message::Binary(r.into()));
                            }
                        }
                    }
                }
                Err(_) => {
                    let _ = ws.close(None);
                    return ProbeOutcome::Outdated("客户端通信协议已过期，请更新客户端".into());
                }
            },
            Ok(Message::Close(frame)) => {
                if let Some(cf) = frame {
                    let code: u16 = cf.code.into();
                    let reason = cf.reason.to_string();
                    if code == 1008 || is_outdated_reason(&reason) {
                        return ProbeOutcome::Outdated(if reason.is_empty() {
                            "客户端版本已经过期，请更新客户端".into()
                        } else {
                            reason
                        });
                    }
                }
                return ProbeOutcome::Unreachable;
            }
            Ok(Message::Ping(p)) => {
                let _ = ws.send(Message::Pong(p));
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(io_err))
                if matches!(
                    io_err.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    let _ = ws.close(None);
    ProbeOutcome::Ok
}

pub fn start_online_update(force: bool) {
    if UPDATE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let cfg = CONFIG.lock().unwrap().clone();
    let _ = thread::Builder::new()
        .name("xlqy-hot-updater".into())
        .spawn(move || {
            if let Err(err) = perform_hot_update(&cfg, force, Duration::from_secs(15)) {
                set_updater_progress("error", 0, err, None);
            }
            UPDATE_IN_FLIGHT.store(false, Ordering::Release);
        });
}

fn set_updater_progress(phase: &'static str, pct: u8, detail: impl Into<String>, remote: Option<&str>) {
    let mut st = UPDATER_STATE.lock().unwrap();
    st.phase = phase;
    st.pct = pct;
    st.detail = detail.into();
    if let Some(r) = remote {
        st.remote_release = r.to_owned();
    }
}

fn extract_meta_content(html: &str, meta_name: &str) -> Option<String> {
    let needle = format!("name=\"{meta_name}\"");
    let idx = html.find(&needle)?;
    let tag_start = html[..idx].rfind('<')?;
    let tag_end = idx + html[idx..].find('>')?;
    let tag_slice = &html[tag_start..=tag_end];
    let c_idx = tag_slice.find("content=\"")?;
    let after = &tag_slice[c_idx + 9..];
    let end = after.find('"')?;
    Some(after[..end].trim().to_owned())
}

fn http_get_bytes(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    Ok(body)
}

fn perform_hot_update(cfg: &UpdaterConfig, force: bool, timeout: Duration) -> Result<bool, String> {
    if cfg.origins.is_empty() {
        set_updater_progress("error", 0, "未配置在线热更新源", None);
        return Err("no update origins".into());
    }
    let Some(root) = cfg.hot_update_root.as_ref() else {
        set_updater_progress("error", 0, "本地热更新目录不可用", None);
        return Err("no hot_update_root".into());
    };

    set_updater_progress("checking", 10, "正在检查最新版本…", None);
    let cur_release = current_release();

    let mut chosen_origin = None;
    let mut remote_html = String::new();
    let mut remote_release = String::new();

    for origin in &cfg.origins {
        let base = origin.trim_end_matches('/');
        if base.is_empty() {
            continue;
        }
        let url = format!("{base}/index.html");
        if let Ok(bytes) = http_get_bytes(&url, timeout) {
            if let Ok(html) = String::from_utf8(bytes) {
                if let Some(rel) = extract_meta_content(&html, "xlqy-sentry-release") {
                    if !rel.is_empty() {
                        chosen_origin = Some(base.to_owned());
                        remote_html = html;
                        remote_release = rel;
                        break;
                    }
                }
            }
        }
    }

    let Some(origin) = chosen_origin else {
        set_updater_progress("error", 0, "无法连接热更新服务器", None);
        return Err("unreachable".into());
    };

    if !force && remote_release == cur_release && GATE_STATE.load(Ordering::Acquire) != STATE_OUTDATED {
        set_updater_progress("up_to_date", 100, "当前已是最新版本", Some(&remote_release));
        return Ok(false);
    }

    set_updater_progress(
        "updating",
        30,
        format!("发现新版本 {remote_release}，正在增量同步…"),
        Some(&remote_release),
    );

    let staging = root.join("staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(staging.join("assets/catalogue")).map_err(|e| e.to_string())?;

    // 1. Download updated `assets/content-index.bin` (~20 KB; 0 `/assets/packs/*` downloads when unchanged!)
    if let Ok(idx_bytes) = http_get_bytes(&format!("{origin}/assets/content-index.bin"), timeout) {
        let _ = std::fs::write(staging.join("assets/content-index.bin"), &idx_bytes);
    }
    set_updater_progress("updating", 60, "正在同步静态目录表…", Some(&remote_release));

    // 2. Download updated `assets/catalogue/zh-cn.fbs` if changed or missing
    if let Ok(cat_bytes) = http_get_bytes(&format!("{origin}/assets/catalogue/zh-cn.fbs"), timeout) {
        let _ = std::fs::write(staging.join("assets/catalogue/zh-cn.fbs"), &cat_bytes);
    }

    // 3. Signed & SHA-256-indexed Godot `.pck` UI/script hot-update (`xlqy-godot-pck`)
    let mut staged_verified_pck = false;
    if let Some(pck_meta_raw) = extract_meta_content(&remote_html, "xlqy-godot-pck") {
        if !pck_meta_raw.is_empty() {
            set_updater_progress("updating", 80, "正在校验并下载界面热更新包…", Some(&remote_release));
            let manifest = parse_godot_pck_meta(&pck_meta_raw)?;
            let mut pck_bytes_opt = None;
            for cand in std::iter::once(origin.as_str())
                .chain(cfg.origins.iter().map(|s| s.trim_end_matches('/')))
            {
                if cand.is_empty() {
                    continue;
                }
                if let Ok(b) = http_get_bytes(&format!("{cand}/{}", manifest.rel_path), timeout) {
                    pck_bytes_opt = Some(b);
                    break;
                }
            }
            let pck_bytes = pck_bytes_opt.ok_or_else(|| "failed to download godot pck".to_owned())?;
            verify_godot_pck_bytes(&manifest, &pck_bytes, cfg.extra_pck_pubkey_hex.as_deref())?;
            std::fs::create_dir_all(staging.join("godot")).map_err(|e| e.to_string())?;
            std::fs::write(staging.join("godot/main.pck"), &pck_bytes).map_err(|e| e.to_string())?;
            std::fs::write(staging.join("godot/main.pck.meta"), format!("{pck_meta_raw}\n"))
                .map_err(|e| e.to_string())?;
            std::fs::write(staging.join("xlqy-patch.pck"), &pck_bytes).map_err(|e| e.to_string())?;
            staged_verified_pck = true;
        }
    }

    std::fs::write(staging.join("release.txt"), format!("{remote_release}\n"))
        .map_err(|e| e.to_string())?;

    // Atomic swap staging -> current
    let current = root.join("current");
    let backup = root.join("prev");
    let _ = std::fs::remove_dir_all(&backup);
    if current.exists() {
        let _ = std::fs::rename(&current, &backup);
    }
    std::fs::rename(&staging, &current).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&backup);

    if let Some(store) = cfg.store.as_ref() {
        store.reload_hot_update_index();
        if let Some(cat_bytes) = store.read_catalogue_bytes("zh-cn.fbs") {
            let _ = crate::net::install_static_catalogue(&cat_bytes);
        }
    }
    if staged_verified_pck {
        let verified_pck = current.join("godot/main.pck");
        if verified_pck.is_file() {
            *PENDING_PCK_RELOAD.lock().unwrap() = Some(verified_pck);
        }
    }

    HOT_UPDATE_APPLIED_IN_PROCESS.store(true, Ordering::Release);
    FORCE_PROBE_VERSION.store(0, Ordering::Release);
    {
        let mut st = UPDATER_STATE.lock().unwrap();
        st.phase = "up_to_date";
        st.pct = 100;
        st.detail = format!("已热更新至 {remote_release}");
        st.release = remote_release.clone();
        st.remote_release = remote_release;
    }

    // Re-verify version gate immediately so Outdated screen unlocks cleanly into Login!
    GATE_STATE.store(STATE_CHECKING, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    start_probe();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signed_godot_pck_manifest_verifies_and_rejects_tampering() {
        // Arrange: RFC 8032 TEST 1 seed -> deterministic Ed25519 keypair
        let seed = decode_hex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap();
        let kp = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let pub_hex = encode_hex(kp.public_key().as_ref());
        assert_eq!(
            pub_hex,
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );

        let pck = b"GDPC\x02\x00\x00\x00xlqy-hot-update-payload";
        let sha_hex = encode_hex(digest(&SHA256, pck).as_ref());
        let rel = format!("godot/main-{}.pck", &sha_hex[..16]);
        let msg = format!("{GODOT_PCK_SIGNING_DOMAIN}:{rel}:{}:{sha_hex}", pck.len());
        let sig_hex = encode_hex(kp.sign(msg.as_bytes()).as_ref());
        let meta = format!("{rel} {} {sha_hex} {pub_hex}:{sig_hex}", pck.len());

        // Act
        let parsed = parse_godot_pck_meta(&meta).expect("valid meta");

        // Assert: untrusted when extra pubkey is absent; trusted when provided
        assert!(verify_godot_pck_bytes(&parsed, pck, None).is_err());
        verify_godot_pck_bytes(&parsed, pck, Some(&pub_hex)).expect("trusted signature passes");

        // Tampered byte -> SHA-256 mismatch
        let mut tampered = pck.to_vec();
        *tampered.last_mut().unwrap() ^= 0xff;
        assert!(verify_godot_pck_bytes(&parsed, &tampered, Some(&pub_hex))
            .unwrap_err()
            .contains("sha256 mismatch"));

        // Non-GDPC payload -> magic header rejected
        let bad_magic = b"NOPE\x02\x00\x00\x00xlqy-hot-update-payload";
        assert!(verify_godot_pck_bytes(&parsed, bad_magic, Some(&pub_hex))
            .unwrap_err()
            .contains("GDPC"));
    }
}
