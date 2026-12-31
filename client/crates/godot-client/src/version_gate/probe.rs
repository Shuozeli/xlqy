//! Asking the server for its version.

use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;

use engine_wire::{
    link::{ClientLink, Received},
    protocol::{Protocol, SUBPROTOCOL},
};
use tungstenite::{
    http::{header::SEC_WEBSOCKET_PROTOCOL, HeaderValue},
    Message,
};

use super::{is_outdated_reason, OUTDATED_DEFAULT};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProbeOutcome {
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
pub(super) fn probe_payload(login_version: u32) -> Vec<u8> {
    xlqy_wire::resume_link::encode_resume(
        "",
        login_version,
        xlqy_core::OnlineClient::Desktop,
        xlqy_core::i18n::Locale::ZhCn,
    )
}

/// What the server's first game write says about this client's version.
pub(super) fn classify_reply(write: &[u8]) -> ProbeOutcome {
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

pub(super) fn probe_once(ws_url: &str, login_version: u32) -> ProbeOutcome {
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
