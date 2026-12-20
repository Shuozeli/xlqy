//! Native background WebSocket transport (`tungstenite` + `rustls` + `webpki-roots`)
//! speaking `engine_wire` (`rk1`) + `xlqy_wire` (`LOGIN_VERSION = 2`).

use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

use crate::apk_pack::NativeAssetStore;
use crate::ConnStatus;

const CONNECTING: u8 = 0;
const OPEN: u8 = 1;
const LOST: u8 = 2;

/// TCP connect plus TLS/WebSocket handshake limit: a dead mobile route must
/// fail into the normal reconnect flow instead of hanging on the OS timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// In the world the client pings every 2 s and the server answers, so this
/// much silence is a dead link. Same rule as desktop and web
/// (`client/src/runtime/reconnect/liveness.rs` `STALL_CLOSE_MS`).
const STALL_CLOSE: Duration = Duration::from_secs(12);
/// On the character list and the creation page nothing but the server's
/// WebSocket ping arrives, every 15 s (`engine_net::liveness`), so a link is
/// dead there only after the silence the server itself allows a peer.
const LOBBY_STALL_CLOSE: Duration = Duration::from_secs(45);

/// How long the link may be silent. Only a character's world counts as being
/// in the game: a button on the login screens also fills the world slot, with
/// an empty world (`apply_ui_event`).
fn stall_limit(world: Option<&crate::ui::WorldSnapshot>) -> Duration {
    if world.is_some_and(|world| !world.char.name.is_empty()) {
        STALL_CLOSE
    } else {
        LOBBY_STALL_CLOSE
    }
}

enum OutboundCmd {
    Frame(Vec<u8>),
    Close,
}

struct ActiveSocket {
    tx: SyncSender<OutboundCmd>,
    state: Arc<AtomicU8>,
    cancelled: Arc<AtomicBool>,
}

impl ActiveSocket {
    fn close(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.state.store(LOST, Ordering::Release);
        let _ = self.tx.try_send(OutboundCmd::Close);
    }
}

static WS_URL: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("wss://game.example.com/ws".to_owned()));
static FILES_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));
static ASSET_STORE: LazyLock<Mutex<Option<Arc<NativeAssetStore>>>> =
    LazyLock::new(|| Mutex::new(None));
static ACTIVE_SOCKET: LazyLock<Mutex<Option<ActiveSocket>>> = LazyLock::new(|| Mutex::new(None));
static STATIC_CATALOGUE_HASH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The public server's socket, kept while the 单机版 points `WS_URL` at the
/// local server.
static ONLINE_WS_URL: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));
/// File name prefix of the per-server login preferences: the remembered
/// account and resume token of the local server are not the public one's.
static PREF_PREFIX: Mutex<&'static str> = Mutex::new("");

pub fn configure(ws_url: String, files_dir: Option<PathBuf>, store: Arc<NativeAssetStore>) {
    if !ws_url.is_empty() {
        *WS_URL.lock().unwrap() = ws_url;
    }
    *ONLINE_WS_URL.lock().unwrap() = WS_URL.lock().unwrap().clone();
    crate::client_log::hide_address(&ws_url_string());
    *FILES_DIR.lock().unwrap() = files_dir;
    if let Some(bytes) = store.read_catalogue_bytes("zh-cn.fbs") {
        let _ = install_static_catalogue(&bytes);
    }
    *ASSET_STORE.lock().unwrap() = Some(store);
}

pub fn install_static_catalogue(bytes: &[u8]) -> bool {
    if let Ok((hash, frame)) =
        xlqy_wire::catalogue_asset::decode_asset(bytes, xlqy_core::i18n::Locale::ZhCn)
    {
        crate::platform_inbound::dispatch_s2c(frame);
        STATIC_CATALOGUE_HASH.store(hash, Ordering::Release);
        return true;
    }
    false
}

pub fn conn_display() -> ConnStatus {
    let guard = ACTIVE_SOCKET.lock().unwrap();
    match guard.as_ref().map(|s| s.state.load(Ordering::Acquire)) {
        Some(CONNECTING) => ConnStatus::Connecting,
        Some(OPEN) => ConnStatus::Live,
        _ => ConnStatus::Lost,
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
    let cat_hash = STATIC_CATALOGUE_HASH.load(Ordering::Acquire);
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
                cat_hash,
                rx,
                &w_state,
                &w_cancel,
            );
            if let Err(err) = outcome {
                crate::client_log::record(&format!("ws closed: {err}"));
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

/// How long one socket read waits while the app is in the foreground: it is
/// also the most an outbound command waits before it is written.
const ACTIVE_READ_WAIT: Duration = Duration::from_millis(4);
/// The read wait while the app is in the background: the link stays up (the
/// server keeps the player in the world) without waking the CPU 250 times a
/// second.
const PAUSED_READ_WAIT: Duration = Duration::from_millis(100);

static APP_PAUSED: AtomicBool = AtomicBool::new(false);

pub fn set_app_paused(paused: bool) {
    APP_PAUSED.store(paused, Ordering::Release);
}

fn read_wait(paused: bool) -> Duration {
    if paused {
        PAUSED_READ_WAIT
    } else {
        ACTIVE_READ_WAIT
    }
}

fn tcp_of(
    ws: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
) -> Option<&mut std::net::TcpStream> {
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(tls) => Some(tls.get_mut()),
        _ => None,
    }
}

fn set_nonblocking_timeout(
    ws: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    wait: Duration,
) {
    if let Some(stream) = tcp_of(ws) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(wait));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    }
}

#[allow(clippy::too_many_arguments)]
fn run_ws_worker(
    url: &str,
    account: &str,
    password: &str,
    resume_token: Option<&xlqy_app::ResumeToken>,
    catalogue_hash: u64,
    rx: Receiver<OutboundCmd>,
    state: &AtomicU8,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let mut req = url.into_client_request().map_err(|e| e.to_string())?;
    if let Ok(hv) = HeaderValue::from_str(SUBPROTOCOL) {
        req.headers_mut().insert(SEC_WEBSOCKET_PROTOCOL, hv);
    }
    let ws_cfg = tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(16 * 1024 * 1024))
        .max_frame_size(Some(16 * 1024 * 1024));
    let tcp = connect_tcp(&req)?;
    let (mut ws, resp) = tungstenite::client_tls_with_config(req, tcp, Some(ws_cfg), None)
        .map_err(|e| format!("websocket handshake: {e}"))?;
    // A connection cancelled while it was connecting never logs in.
    if cancelled.load(Ordering::Acquire) {
        let _ = ws.close(None);
        return Ok(());
    }
    let agreed = resp
        .headers()
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if agreed != SUBPROTOCOL {
        let _ = ws.close(None);
        crate::version_gate::mark_outdated("客户端通信协议已过期，请更新客户端");
        return Err(format!("server did not agree to {SUBPROTOCOL}"));
    }

    let mut paused = APP_PAUSED.load(Ordering::Acquire);
    set_nonblocking_timeout(&mut ws, read_wait(paused));

    let mut link = ClientLink::new(Protocol::Engine, 16 * 1024 * 1024);
    let locale = xlqy_core::i18n::ui_locale();
    let login = if let Some(token) = resume_token {
        xlqy_wire::resume_link::encode_resume_with_catalogue(
            &token.0,
            xlqy_wire::LOGIN_VERSION,
            xlqy_core::OnlineClient::Desktop,
            locale,
            catalogue_hash,
        )
    } else {
        xlqy_wire::i18n_link::encode_login_with_catalogue(
            account,
            password,
            xlqy_wire::LOGIN_VERSION,
            xlqy_core::OnlineClient::Desktop,
            locale,
            catalogue_hash,
        )
    };
    ws.send(Message::Binary(link.send(login).into()))
        .map_err(|e| e.to_string())?;
    state.store(OPEN, Ordering::Release);

    let mut last_ping_check = Instant::now();
    let mut last_inbound = Instant::now();
    while !cancelled.load(Ordering::Acquire) {
        let now_paused = APP_PAUSED.load(Ordering::Acquire);
        if now_paused != paused {
            paused = now_paused;
            if let Some(stream) = tcp_of(&mut ws) {
                let _ = stream.set_read_timeout(Some(read_wait(paused)));
            }
        }
        if last_inbound.elapsed() > STALL_CLOSE {
            let limit = stall_limit(crate::runtime::inbox::FBS_WORLD.lock().unwrap().as_ref());
            if last_inbound.elapsed() > limit {
                let _ = ws.close(None);
                return Err(format!("no server frames for {} s", limit.as_secs()));
            }
        }

        // 1. Drain outbound frames
        loop {
            match rx.try_recv() {
                Ok(OutboundCmd::Frame(payload)) => {
                    ws.send(Message::Binary(link.send(payload).into()))
                        .map_err(|e| e.to_string())?;
                }
                Ok(OutboundCmd::Close) => {
                    let _ = ws.close(None);
                    return Ok(());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        if last_ping_check.elapsed() >= Duration::from_secs(2) {
            last_ping_check = Instant::now();
            crate::runtime_latency_ping(&mut |payload| {
                let _ = ws.send(Message::Binary(link.send(payload.to_vec()).into()));
                true
            });
        }

        // 2. Read inbound frames (waits up to `read_wait`)
        match ws.read() {
            Ok(Message::Binary(bytes)) => match link.receive(&bytes) {
                Ok(items) => {
                    last_inbound = Instant::now();
                    for item in items {
                        match item {
                            Received::Game(frame) => {
                                if cancelled.load(Ordering::Acquire) {
                                    continue;
                                }
                                // Fail closed: a write that is not whole
                                // frames ends the link (AGENTS.md).
                                if !dispatch_game_write(&frame) {
                                    let _ = ws.close(None);
                                    return Err("malformed game write".into());
                                }
                            }
                            Received::Reply(reply) => {
                                ws.send(Message::Binary(reply.into()))
                                    .map_err(|e| e.to_string())?;
                            }
                        }
                    }
                }
                Err(e) => return Err(format!("wire envelope error: {e:?}")),
            },
            Ok(Message::Ping(p)) => {
                last_inbound = Instant::now();
                let _ = ws.send(Message::Pong(p));
            }
            Ok(Message::Close(cf)) => {
                if let Some(c) = cf {
                    let code: u16 = c.code.into();
                    let reason = c.reason.to_string();
                    if code == 1008 || crate::version_gate::is_outdated_reason(&reason) {
                        crate::version_gate::mark_outdated(&reason);
                    }
                }
                return Ok(());
            }
            // The game link is binary only: a text frame ends it.
            Ok(Message::Text(_)) => {
                let _ = ws.close(None);
                return Err("text frame on the binary game link".into());
            }
            Ok(_) => {}
            Err(Error::Io(io_err))
                if matches!(
                    io_err.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => return Ok(()),
            Err(e) => return Err(e.to_string()),
        }
    }
    let _ = ws.close(None);
    Ok(())
}

/// Dispatch every frame of one game write; `false` when the write is not a
/// sequence of whole frames.
fn dispatch_game_write(write: &[u8]) -> bool {
    let Some(frames) = xlqy_wire::split_frames(write) else {
        return false;
    };
    for frame in frames {
        dispatch_inbound(frame);
    }
    true
}

/// Resolve the request's host and connect with [`CONNECT_TIMEOUT`], trying
/// each address; the handshake that follows is bounded by the same limit.
fn connect_tcp(req: &tungstenite::http::Request<()>) -> Result<std::net::TcpStream, String> {
    use std::net::ToSocketAddrs;
    let uri = req.uri();
    let host = uri.host().ok_or("no host in the server URL")?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = uri
        .port_u16()
        .unwrap_or(if uri.scheme_str() == Some("wss") {
            443
        } else {
            80
        });
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}: {e}"))?;
    let mut last_err = format!("no address for {host}");
    for addr in addrs {
        match std::net::TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(tcp) => {
                let _ = tcp.set_nodelay(true);
                let _ = tcp.set_read_timeout(Some(CONNECT_TIMEOUT));
                let _ = tcp.set_write_timeout(Some(CONNECT_TIMEOUT));
                return Ok(tcp);
            }
            Err(e) => last_err = format!("connect {addr}: {e}"),
        }
    }
    Err(last_err)
}

fn dispatch_inbound(frame: &[u8]) {
    let event = xlqy_wire::decode_s2c(frame);
    if let xlqy_wire::S2cKind::LoginFail(ref reason) | xlqy_wire::S2cKind::Kick(ref reason) = event
    {
        crate::version_gate::observe_status(reason);
    }
    // A remembered login re-selects its character through the session's own
    // `SelectCharacter` effect; the socket never selects one by itself.
    if let xlqy_wire::S2cKind::LoginOk(_) = event {
        crate::version_gate::mark_ok_if_checking();
    }
    crate::platform_inbound::dispatch_s2c(frame);
}

pub fn try_send_bytes(payload: &[u8]) -> Result<(), &'static str> {
    if !crate::runtime::send_gate::admits(payload) {
        return Err("command-outside-its-phase");
    }
    let guard = ACTIVE_SOCKET.lock().unwrap();
    let sock = guard.as_ref().ok_or("socket-not-connected")?;
    if sock.state.load(Ordering::Acquire) != OPEN || sock.cancelled.load(Ordering::Acquire) {
        return Err("socket-not-open");
    }
    sock.tx
        .try_send(OutboundCmd::Frame(payload.to_vec()))
        .map_err(|_| "socket-send-failed")
}

pub fn send_bytes(payload: &[u8]) {
    let _ = try_send_bytes(payload);
}

pub fn send_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) {
    send_bytes(&xlqy_wire::encode_run(x, y, dest_x, dest_y, speed));
}

pub fn send_move(x: u16, y: u16) {
    send_bytes(&xlqy_wire::encode_move(x, y));
}

pub fn send_stand(x: u16, y: u16, direction: u8) {
    send_bytes(&xlqy_wire::encode_stand(x, y, direction, 0, ""));
}

pub fn send_use_portal(portal_id: &str) {
    send_bytes(&xlqy_wire::encode_use_portal(portal_id));
}

pub fn send_set_locale(locale: xlqy_core::i18n::Locale) {
    xlqy_core::i18n::set_ui_locale(locale);
    let cat_hash = STATIC_CATALOGUE_HASH.load(Ordering::Acquire);
    send_bytes(&xlqy_wire::i18n_link::encode_set_locale_with_catalogue(
        locale, cat_hash,
    ));
}

pub fn fetch_path(map: &str, start: glam::Vec2, end: glam::Vec2, mounted: bool) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_path(map, start, end, mounted, crate::monotonic_elapsed(), send);
}

pub fn fetch_remote_path(request: xlqy_core::remote_presentation::ManualPathRequest) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_remote_path(request, crate::monotonic_elapsed(), send);
}

pub fn remembered_account() -> Option<String> {
    load_remembered_account()
}

pub fn ws_url_string() -> String {
    WS_URL.lock().unwrap().clone()
}

pub fn prefetch_map(map_name: &str) {
    fetch_map(map_name);
}

pub fn fetch_map(map_name: &str) {
    if map_name.is_empty() {
        return;
    }
    let Some(store) = ASSET_STORE.lock().unwrap().clone() else {
        return;
    };
    let name = map_name.to_owned();
    let _ = thread::Builder::new()
        .name("xlqy-map-load".into())
        .spawn(move || {
            if let Some(res) = store.read_map_resource(&name) {
                *crate::MAP_INBOX.lock().unwrap() = Some(res);
            }
        });
}

// ── Persistent account & stored-login helpers (`filesDir`) ──────────────────

fn pref_file(name: &str) -> Option<PathBuf> {
    let prefix = *PREF_PREFIX.lock().unwrap();
    FILES_DIR
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.join(format!("{prefix}{name}")))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_app_reads_less_often_but_well_inside_the_stall_limit() {
        // Arrange
        let active = read_wait(false);

        // Act
        let paused = read_wait(true);

        // Assert
        assert!(paused > active);
        assert!(paused * 10 < STALL_CLOSE);
    }

    #[test]
    fn the_empty_world_of_the_login_screens_does_not_shorten_the_stall_limit() {
        // Arrange: what a button on the creation page leaves in the slot.
        let empty = crate::ui::WorldSnapshot::default();
        let mut entered = crate::ui::WorldSnapshot::default();
        entered.char.name = "测试侠".into();

        // Act
        let limits = [None, Some(&empty), Some(&entered)].map(stall_limit);

        // Assert: above the server's 15 s ping until a character is in.
        assert_eq!(limits, [LOBBY_STALL_CLOSE, LOBBY_STALL_CLOSE, STALL_CLOSE]);
        assert!(LOBBY_STALL_CLOSE > Duration::from_secs(2 * 15));
    }

    #[test]
    fn a_write_that_is_not_whole_frames_is_refused() {
        // Arrange: a length prefix promising more bytes than follow.
        let truncated = [0xFFu8, 0xFF, 0x00];

        // Act
        let accepted = dispatch_game_write(&truncated);

        // Assert
        assert!(!accepted);
    }

    #[test]
    fn an_unresolvable_server_fails_fast_instead_of_hanging() {
        // Arrange: `.invalid` never resolves (RFC 6761).
        let req = "ws://server.invalid:7003/ws".into_client_request().unwrap();

        // Act
        let started = Instant::now();
        let result = connect_tcp(&req);

        // Assert
        assert!(result.is_err());
        assert!(started.elapsed() < CONNECT_TIMEOUT + Duration::from_secs(2));
    }
}
