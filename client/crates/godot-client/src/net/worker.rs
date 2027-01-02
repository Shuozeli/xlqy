//! The thread that reads and writes the connection.

use std::{
    io::ErrorKind,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
use tungstenite::client::IntoClientRequest;

use engine_wire::{
    link::{ClientLink, Received},
    protocol::{Protocol, SUBPROTOCOL},
};
use tungstenite::{
    http::{header::SEC_WEBSOCKET_PROTOCOL, HeaderValue},
    Error, Message,
};

use super::{
    keep_catalogue, prepare_catalogue,
    socket::{
        connect_tcp, read_wait, set_nonblocking_timeout, tcp_of, OutboundCmd, APP_PAUSED, OPEN,
    },
};
use crate::error_report::{note, Topic};

/// In the world the client pings every 2 s and the server answers, so this
/// much silence is a dead link. Same rule as desktop and web
/// (`client/src/runtime/reconnect/liveness.rs` `STALL_CLOSE_MS`).
pub(super) const STALL_CLOSE: Duration = Duration::from_secs(12);

/// On the character list and the creation page nothing but the server's
/// WebSocket ping arrives, every 15 s (`engine_net::liveness`), so a link is
/// dead there only after the silence the server itself allows a peer.
pub(super) const LOBBY_STALL_CLOSE: Duration = Duration::from_secs(45);

/// How long the link may be silent. Only a character's world counts as being
/// in the game: a button on the login screens also fills the world slot, with
/// an empty world (`apply_ui_event`).
pub(super) fn stall_limit(world: Option<&crate::ui::WorldSnapshot>) -> Duration {
    if world.is_some_and(|world| !world.char.name.is_empty()) {
        STALL_CLOSE
    } else {
        LOBBY_STALL_CLOSE
    }
}

type GameSocket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

fn handshake(url: &str) -> Result<(GameSocket, tungstenite::handshake::client::Response), String> {
    let mut req = url.into_client_request().map_err(|e| e.to_string())?;
    if let Ok(hv) = HeaderValue::from_str(SUBPROTOCOL) {
        req.headers_mut().insert(SEC_WEBSOCKET_PROTOCOL, hv);
    }
    let ws_cfg = tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(16 * 1024 * 1024))
        .max_frame_size(Some(16 * 1024 * 1024));
    let tcp = connect_tcp(&req)?;
    let (ws, resp) = tungstenite::client_tls_with_config(req, tcp, Some(ws_cfg), None)
        .map_err(|e| format!("websocket handshake: {e}"))?;
    Ok((ws, resp))
}

pub(super) fn send_revoke(url: &str, frame: Vec<u8>) -> Result<(), String> {
    let (mut ws, resp) = handshake(url)?;
    if resp
        .headers()
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|h| h.to_str().ok())
        != Some(SUBPROTOCOL)
    {
        return Err("missing engine protocol".into());
    }
    ws.send(Message::binary(engine_wire::envelope::wrap_game(frame)))
        .map_err(|err| err.to_string())?;
    let _ = ws.close(None);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_ws_worker(
    url: &str,
    account: &str,
    password: &str,
    resume_token: Option<&xlqy_app::ResumeToken>,
    locale: xlqy_core::i18n::Locale,
    rx: Receiver<OutboundCmd>,
    state: &AtomicU8,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    // Before the socket opens, so the login follows the handshake at once.
    let catalogue_hash = prepare_catalogue(locale);
    let (mut ws, resp) = handshake(url)?;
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

    note(Topic::Connection, "open");
    let mut link = ClientLink::new(Protocol::Engine, 16 * 1024 * 1024);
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
                    if code == xlqy_app::RESTART_CLOSE_CODE {
                        crate::SESSION_INBOX
                            .lock()
                            .unwrap()
                            .push(xlqy_app::SessionEvent::ServerRestarting);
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
pub(super) fn dispatch_game_write(write: &[u8]) -> bool {
    let Some(frames) = xlqy_wire::split_frames(write) else {
        return false;
    };
    for frame in frames {
        dispatch_inbound(frame);
    }
    true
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
    keep_catalogue(frame);
}
