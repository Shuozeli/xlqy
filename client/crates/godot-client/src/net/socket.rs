//! The connection and its time limits.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::SyncSender,
        Arc, LazyLock, Mutex,
    },
    time::Duration,
};

use tungstenite::{stream::MaybeTlsStream, WebSocket};

use crate::error_report::{note, Topic};

pub(super) const CONNECTING: u8 = 0;
pub(super) const OPEN: u8 = 1;
pub(super) const LOST: u8 = 2;

/// TCP connect plus TLS/WebSocket handshake limit: a dead mobile route must
/// fail into the normal reconnect flow instead of hanging on the OS timeout.
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

pub(super) enum OutboundCmd {
    Frame(Vec<u8>),
    Close,
}

pub(super) struct ActiveSocket {
    pub(super) tx: SyncSender<OutboundCmd>,
    pub(super) state: Arc<AtomicU8>,
    pub(super) cancelled: Arc<AtomicBool>,
}

impl ActiveSocket {
    pub(super) fn close(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.state.store(LOST, Ordering::Release);
        let _ = self.tx.try_send(OutboundCmd::Close);
    }
}

pub(super) static ACTIVE_SOCKET: LazyLock<Mutex<Option<ActiveSocket>>> =
    LazyLock::new(|| Mutex::new(None));

/// How long one socket read waits while the app is in the foreground: it is
/// also the most an outbound command waits before it is written.
const ACTIVE_READ_WAIT: Duration = Duration::from_millis(4);

/// The read wait while the app is in the background: the link stays up (the
/// server keeps the player in the world) without waking the CPU 250 times a
/// second.
const PAUSED_READ_WAIT: Duration = Duration::from_millis(100);
pub(super) static APP_PAUSED: AtomicBool = AtomicBool::new(false);

pub fn set_app_paused(paused: bool) {
    APP_PAUSED.store(paused, Ordering::Release);
    note(
        Topic::Scene,
        if paused { "in the back" } else { "in front" },
    );
}

pub(super) fn read_wait(paused: bool) -> Duration {
    if paused {
        PAUSED_READ_WAIT
    } else {
        ACTIVE_READ_WAIT
    }
}

pub(super) fn tcp_of(
    ws: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
) -> Option<&mut std::net::TcpStream> {
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(tls) => Some(tls.get_mut()),
        _ => None,
    }
}

pub(super) fn set_nonblocking_timeout(
    ws: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    wait: Duration,
) {
    if let Some(stream) = tcp_of(ws) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(wait));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    }
}

/// Resolve the request's host and connect with [`CONNECT_TIMEOUT`], trying
/// each address; the handshake that follows is bounded by the same limit.
pub(super) fn connect_tcp(
    req: &tungstenite::http::Request<()>,
) -> Result<std::net::TcpStream, String> {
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
