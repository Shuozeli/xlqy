//! Blocking native WebSocket adapter for the existing binary FlatBuffers wire.
//!
//! The worker owns the socket. UI/game systems only enqueue complete frames,
//! inspect transport state, and never block on network I/O.

#[cfg(unix)]
#[path = "connection/unix.rs"]
mod unix;

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};
use std::io::{ErrorKind, Read, Write};
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::error::{ProtocolError, SubProtocolError};
use tungstenite::handshake::client::{Request, Response};
use tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

use super::framing::{validate_outbound, MAX_FRAME_BODY_BYTES, MAX_INBOUND_BYTES};

const CONNECTING: u8 = 0;
const OPEN: u8 = 1;
const LOST: u8 = 2;
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const OUTBOUND_CAPACITY: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ConnectionStatus {
    Connecting,
    Open,
    Lost,
}

enum Command {
    Frame(Vec<u8>),
    Close,
}

enum ConnectionTarget {
    Tcp(String),
    #[cfg(unix)]
    Unix(PathBuf),
}

pub(super) struct NativeConnection {
    commands: SyncSender<Command>,
    state: Arc<AtomicU8>,
    cancelled: Arc<AtomicBool>,
    last_frame: Arc<Mutex<Option<Instant>>>,
}

impl NativeConnection {
    pub(super) fn connect(url: String, account: String, password: String) -> Self {
        Self::connect_target(ConnectionTarget::Tcp(url), account, password)
    }

    #[cfg(unix)]
    pub(super) fn connect_unix(socket: PathBuf, account: String, password: String) -> Self {
        Self::connect_target(ConnectionTarget::Unix(socket), account, password)
    }

    fn connect_target(target: ConnectionTarget, account: String, password: String) -> Self {
        let (commands, receiver) = mpsc::sync_channel(OUTBOUND_CAPACITY);
        let resume_token = crate::runtime::reconnect::pending_resume();
        let state = Arc::new(AtomicU8::new(CONNECTING));
        let cancelled = Arc::new(AtomicBool::new(false));
        let last_frame = Arc::new(Mutex::new(None));
        let worker_state = Arc::clone(&state);
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_last_frame = Arc::clone(&last_frame);
        let spawned = thread::Builder::new()
            .name("xlqy-native-websocket".into())
            .spawn(move || {
                if let Err(error) = run_worker(
                    &target,
                    &account,
                    &password,
                    resume_token.as_ref(),
                    receiver,
                    &worker_state,
                    &worker_cancelled,
                    &worker_last_frame,
                ) {
                    eprintln!("native WebSocket stopped: {error}");
                }
                worker_state.store(LOST, Ordering::Release);
                if !worker_cancelled.load(Ordering::Acquire) {
                    // An unexpected drop: source OnDisconnect reconnects and
                    // logs in again (same as the Web socket close).
                    tell_session(xlqy_app::SessionEvent::ConnectionInterrupted);
                }
            });
        if spawned.is_err() {
            state.store(LOST, Ordering::Release);
        }
        Self {
            commands,
            state,
            cancelled,
            last_frame,
        }
    }

    pub(super) fn status(&self) -> ConnectionStatus {
        match self.state.load(Ordering::Acquire) {
            CONNECTING => ConnectionStatus::Connecting,
            OPEN => ConnectionStatus::Open,
            _ => ConnectionStatus::Lost,
        }
    }

    pub(super) fn last_frame_age(&self) -> Option<Duration> {
        self.last_frame.lock().unwrap().map(|at| at.elapsed())
    }

    pub(super) fn send(&self, payload: &[u8]) -> Result<(), &'static str> {
        validate_outbound(payload).map_err(|_| "invalid-flatbuffers-frame")?;
        if self.status() != ConnectionStatus::Open || self.cancelled.load(Ordering::Acquire) {
            return Err("native-socket-not-open");
        }
        self.commands
            .try_send(Command::Frame(payload.to_vec()))
            .map_err(|_| "native-send-queue-unavailable")
    }

    /// Cancels immediately; socket teardown finishes on its background worker.
    /// A stale worker never publishes another inbound frame after cancellation.
    pub(super) fn close(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.state.store(LOST, Ordering::Release);
        let _ = self.commands.try_send(Command::Close);
    }
}

impl Drop for NativeConnection {
    fn drop(&mut self) {
        self.close();
    }
}

fn run_worker(
    target: &ConnectionTarget,
    account: &str,
    password: &str,
    resume_token: Option<&xlqy_app::ResumeToken>,
    receiver: Receiver<Command>,
    state: &AtomicU8,
    cancelled: &AtomicBool,
    last_frame: &Mutex<Option<Instant>>,
) -> Result<(), String> {
    // The server and Steam envelope both cap a complete game frame at 4 MiB
    // plus its prefix (and the engine envelope's few bytes). Reject a giant
    // WebSocket message before tungstenite allocates it, then let
    // the engine link validate each frame's prefix.
    let socket_config = WebSocketConfig::default()
        .max_message_size(Some(MAX_INBOUND_BYTES))
        .max_frame_size(Some(MAX_INBOUND_BYTES));
    match target {
        ConnectionTarget::Tcp(url) => {
            if !super::desktop_shell::wait_for_server() {
                return Err("the local game server did not start".into());
            }
            let (mut socket, protocol) = open_engine(|| {
                tungstenite::client::connect_with_config(
                    upgrade_request(url.as_str())?,
                    Some(socket_config),
                    0,
                )
            })?;
            // Both ws:// and wss:// need a bounded read so outbound messages
            // and cancellation are not held behind a stalled response.
            match socket.get_mut() {
                MaybeTlsStream::Plain(stream) => stream
                    .set_read_timeout(Some(POLL_INTERVAL))
                    .map_err(|error| error.to_string())?,
                MaybeTlsStream::Rustls(stream) => stream
                    .sock
                    .set_read_timeout(Some(POLL_INTERVAL))
                    .map_err(|error| error.to_string())?,
                _ => return Err("unsupported native WebSocket stream".into()),
            }
            run_socket(
                socket,
                protocol,
                account,
                password,
                resume_token,
                receiver,
                state,
                cancelled,
                last_frame,
            )
        }
        #[cfg(unix)]
        ConnectionTarget::Unix(path) => {
            let (socket, protocol) = unix::connect_socket(path, socket_config, POLL_INTERVAL)?;
            run_socket(
                socket,
                protocol,
                account,
                password,
                resume_token,
                receiver,
                state,
                cancelled,
                last_frame,
            )
        }
    }
}

/// One frame that is never answered, on a connection of its own.
pub(super) fn send_once(url: String, frame: Vec<u8>) {
    let work = move || {
        let sent = super::desktop_shell::wait_for_server()
            .then(|| open_engine(|| tungstenite::connect(upgrade_request(&url)?)))
            .unwrap_or_else(|| Err("the local game server did not start".into()))
            .and_then(|(mut socket, protocol)| {
                let link = ClientLink::new(protocol, MAX_FRAME_BODY_BYTES);
                socket
                    .send(Message::binary(link.send(frame)))
                    .and_then(|()| socket.close(None))
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = sent {
            eprintln!("native WebSocket: one frame was not sent: {error}");
        }
    };
    let _ = thread::Builder::new()
        .name("xlqy-native-send-once".into())
        .spawn(work);
}

/// The upgrade request for `url`, offering the engine envelope's
/// subprotocol.
pub(super) fn upgrade_request(url: &str) -> Result<Request, Error> {
    let mut request = url.into_client_request()?;
    request.headers_mut().insert(
        SEC_WEBSOCKET_PROTOCOL,
        HeaderValue::from_static(SUBPROTOCOL),
    );
    Ok(request)
}

/// Why a server from before the engine envelope (0.8.25 and older) is not
/// played on: there is no fallback to the old wire protocol.
const SERVER_WITHOUT_ENVELOPE: &str = "the server does not speak the engine envelope";

/// Open a socket inside the engine envelope: every server since 0.8.26
/// agrees to its subprotocol. An older server answers without one, which
/// tungstenite refuses, and the connection fails.
pub(super) fn open_engine<S>(
    connect: impl FnOnce() -> Result<(WebSocket<S>, Response), Error>,
) -> Result<(WebSocket<S>, Protocol), String> {
    match connect() {
        Ok((socket, response)) => {
            let selected = response.headers().get(SEC_WEBSOCKET_PROTOCOL);
            if selected.map(HeaderValue::as_bytes)
                == Some(engine_wire::protocol::SUBPROTOCOL.as_bytes())
            {
                Ok((socket, Protocol::Engine))
            } else {
                Err(SERVER_WITHOUT_ENVELOPE.into())
            }
        }
        Err(Error::Protocol(ProtocolError::SecWebSocketSubProtocolError(
            SubProtocolError::NoSubProtocol,
        ))) => Err(SERVER_WITHOUT_ENVELOPE.into()),
        Err(error) => Err(error.to_string()),
    }
}

fn tell_session(event: xlqy_app::SessionEvent) {
    crate::SESSION_INBOX.lock().unwrap().push(event);
}

#[allow(clippy::too_many_arguments)]
fn run_socket<S: Read + Write>(
    mut socket: WebSocket<S>,
    protocol: Protocol,
    account: &str,
    password: &str,
    resume_token: Option<&xlqy_app::ResumeToken>,
    receiver: Receiver<Command>,
    state: &AtomicU8,
    cancelled: &AtomicBool,
    last_frame: &Mutex<Option<Instant>>,
) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        let _ = socket.close(None);
        return Ok(());
    }
    // The engine link reassembles the server's frames and speaks the
    // protocol agreed at the upgrade.
    let mut link = ClientLink::new(protocol, MAX_FRAME_BODY_BYTES);
    socket
        .send(Message::binary(link.send(
            crate::runtime::locale_pref::encode_login_with_resume(
                account,
                password,
                resume_token,
                xlqy_wire::LOGIN_VERSION,
                xlqy_core::OnlineClient::Desktop,
                0,
            ),
        )))
        .map_err(|error| error.to_string())?;
    state.store(OPEN, Ordering::Release);

    loop {
        if cancelled.load(Ordering::Acquire) {
            let _ = socket.close(None);
            return Ok(());
        }
        loop {
            match receiver.try_recv() {
                Ok(Command::Frame(bytes)) => socket
                    .send(Message::binary(link.send(bytes)))
                    .map_err(|error| error.to_string())?,
                Ok(Command::Close) | Err(TryRecvError::Disconnected) => {
                    let _ = socket.close(None);
                    return Ok(());
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        match socket.read() {
            Ok(Message::Binary(bytes)) => {
                // Any message, also part of a split frame, proves the link alive.
                *last_frame.lock().unwrap() = Some(Instant::now());
                let received = match link.receive(bytes.as_ref()) {
                    Ok(received) => received,
                    Err(error) => {
                        let _ = socket.close(None);
                        return Err(format!("invalid server stream: {error}"));
                    }
                };
                for item in received {
                    if cancelled.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    // One game write may be a batch of game frames.
                    let write = match item {
                        Received::Game(write) => write,
                        Received::Reply(reply) => {
                            socket
                                .send(Message::binary(reply))
                                .map_err(|error| error.to_string())?;
                            continue;
                        }
                    };
                    let Some(frames) = xlqy_wire::split_frames(&write) else {
                        let _ = socket.close(None);
                        return Err("server sent a malformed game write".into());
                    };
                    for frame in frames {
                        super::inbound::dispatch_s2c(frame);
                        for notice in xlqy_wire::take_entity_visual_fallback_notices() {
                            bevy::log::warn!("{notice}");
                        }
                    }
                }
            }
            Ok(Message::Ping(_)) => socket.flush().map_err(|error| error.to_string())?,
            Ok(Message::Pong(_)) => {}
            Ok(Message::Close(why)) => {
                if why.is_some_and(|why| u16::from(why.code) == xlqy_app::RESTART_CLOSE_CODE) {
                    tell_session(xlqy_app::SessionEvent::ServerRestarting);
                }
                return Ok(());
            }
            Ok(Message::Text(_)) | Ok(Message::Frame(_)) => {
                let _ = socket.close(None);
                return Err("server sent a non-binary gameplay frame".into());
            }
            Err(Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        }
    }
}
