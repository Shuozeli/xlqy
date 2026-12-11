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

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tungstenite::http::HeaderValue;
use tungstenite::Message;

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

/// Probe the server once in the background. Until it answers, the gate stays
/// "checking"; an unreachable server opens the login screen, which then shows
/// the normal connection status.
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
            let outcome = if ws_url.is_empty() {
                ProbeOutcome::Unreachable
            } else {
                probe_once(&ws_url, probe_ver)
            };
            if PROBE_GEN.load(Ordering::Acquire) != my_gen {
                return;
            }
            match outcome {
                ProbeOutcome::Ok | ProbeOutcome::Unreachable => mark_ok_if_checking(),
                ProbeOutcome::Outdated(reason) => mark_outdated(&reason),
            }
        });
}

#[derive(Debug, PartialEq, Eq)]
enum ProbeOutcome {
    Ok,
    Outdated(String),
    Unreachable,
}

fn set_probe_timeouts(
    ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
) {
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

/// The C2s frame the probe sends: `Resume` with an empty token, which the
/// server refuses after its version check without reading storage.
fn probe_payload(login_version: u32) -> Vec<u8> {
    xlqy_wire::resume_link::encode_resume(
        "",
        login_version,
        xlqy_core::OnlineClient::Desktop,
        xlqy_core::i18n::Locale::ZhCn,
    )
}

/// What the server's first game write says about this client's version.
fn classify_reply(write: &[u8]) -> ProbeOutcome {
    let Some(frames) = xlqy_wire::split_frames(write) else {
        return ProbeOutcome::Outdated("客户端通信协议已过期，请更新客户端".into());
    };
    for frame in frames {
        match xlqy_wire::decode_s2c(frame) {
            xlqy_wire::S2cKind::LoginFail(reason) | xlqy_wire::S2cKind::Kick(reason)
                if is_outdated_reason(&reason) =>
            {
                return ProbeOutcome::Outdated(reason);
            }
            _ => {}
        }
    }
    ProbeOutcome::Ok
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
    if ws
        .send(Message::Binary(
            link.send(probe_payload(login_version)).into(),
        ))
        .is_err()
    {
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
                                return classify_reply(&write);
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
                            OUTDATED_DEFAULT.into()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_is_an_empty_token_resume_never_a_login() {
        // Arrange
        let version = xlqy_wire::LOGIN_VERSION;

        // Act
        let payload = probe_payload(version);

        // Assert: no account name or password can be on the wire.
        assert!(!payload.is_empty());
        let text = String::from_utf8_lossy(&payload);
        assert!(!text.contains("__xlqy_version_probe__"));
        assert!(!text.contains("__probe__"));
    }

    #[test]
    fn server_version_refusals_read_as_outdated() {
        // Arrange: the server's own wording for an old client.
        let reason = "客户端版本已经过期，请更新客户端";

        // Act
        let outdated = is_outdated_reason(reason);

        // Assert
        assert!(outdated);
        assert!(!is_outdated_reason("登录已失效，请重新登录"));
        assert!(!is_outdated_reason(""));
    }

    /// Against a running server: `XLQY_PROBE_WS=ws://host:port/ws cargo test
    /// --release -p xlqy-godot -- --ignored probe_against_a_live_server`.
    #[test]
    #[ignore = "needs a running game server (XLQY_PROBE_WS)"]
    fn probe_against_a_live_server() {
        // Arrange
        let url = std::env::var("XLQY_PROBE_WS").expect("XLQY_PROBE_WS");

        // Act
        let current = probe_once(&url, xlqy_wire::LOGIN_VERSION);
        let old = probe_once(&url, 1);

        // Assert
        assert_eq!(current, ProbeOutcome::Ok);
        assert!(
            matches!(old, ProbeOutcome::Outdated(ref reason) if reason.contains("过期")),
            "{old:?}"
        );
    }

    #[test]
    fn unframed_server_write_reads_as_an_outdated_protocol() {
        // Arrange
        let garbage = [0xFFu8; 3];

        // Act
        let outcome = classify_reply(&garbage);

        // Assert
        assert!(matches!(outcome, ProbeOutcome::Outdated(_)));
    }
}
