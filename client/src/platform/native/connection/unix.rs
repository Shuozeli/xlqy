//! The desktop-local game socket never opens a loopback or LAN listener.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use engine_wire::protocol::Protocol;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::WebSocket;

/// The virtual host is only an HTTP handshake header on an already-connected
/// Unix stream. No DNS lookup or TCP connection is made.
const VIRTUAL_WS_ORIGIN: &str = "ws://xlqy-local.invalid/ws";

pub(super) fn connect_socket(
    path: &Path,
    config: WebSocketConfig,
    poll_interval: Duration,
) -> Result<(WebSocket<UnixStream>, Protocol), String> {
    let (mut socket, protocol) = super::open_negotiated(|offer| {
        let stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        tungstenite::client::client_with_config(
            super::upgrade_request(VIRTUAL_WS_ORIGIN, offer)?,
            stream,
            Some(config),
        )
        .map_err(|error| match error {
            tungstenite::HandshakeError::Failure(error) => error,
            tungstenite::HandshakeError::Interrupted(_) => {
                tungstenite::Error::Io(std::io::ErrorKind::WouldBlock.into())
            }
        })
    })?;
    socket
        .get_mut()
        .set_read_timeout(Some(poll_interval))
        .map_err(|error| error.to_string())?;
    Ok((socket, protocol))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tungstenite::Message;

    #[test]
    fn virtual_socket_origin_has_game_route_without_real_network_endpoint() {
        // Arrange
        let virtual_url = url::Url::parse(VIRTUAL_WS_ORIGIN).unwrap();

        // Act
        let host = virtual_url.host_str();

        // Assert
        assert_eq!(host, Some("xlqy-local.invalid"));
        assert_eq!(virtual_url.path(), "/ws");
        assert!(!Path::new(VIRTUAL_WS_ORIGIN).is_absolute());
    }

    fn socket_path(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("xq-{label}-{}-{serial}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        (directory.join("game.sock"), directory)
    }

    #[test]
    fn private_unix_stream_upgrades_to_binary_websocket_without_tcp() {
        // Arrange: a server that agrees to the engine envelope's subprotocol.
        let (path, directory) = socket_path("uds");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let agree =
                |request: &tungstenite::handshake::server::Request,
                 mut response: tungstenite::handshake::server::Response| {
                    let offered = request.headers().get("Sec-WebSocket-Protocol").cloned();
                    if let Some(offered) = offered {
                        response
                            .headers_mut()
                            .insert("Sec-WebSocket-Protocol", offered);
                    }
                    Ok(response)
                };
            let mut ws = tungstenite::accept_hdr(stream, agree).unwrap();
            assert!(matches!(ws.read().unwrap(), Message::Binary(_)));
            ws.send(Message::binary(vec![7_u8, 8])).unwrap();
        });

        // Act
        let (mut client, protocol) =
            connect_socket(&path, WebSocketConfig::default(), Duration::from_secs(1)).unwrap();
        client.send(Message::binary(vec![1_u8, 2])).unwrap();
        let reply = client.read().unwrap();

        // Assert
        assert_eq!(protocol, Protocol::Engine);
        assert_eq!(reply.into_data().as_ref(), &[7, 8]);
        server.join().unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn a_server_without_the_envelope_is_opened_again_plain() {
        // Arrange: an older server that ignores the subprotocol offer.
        let (path, directory) = socket_path("uds-plain");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (refused, _) = listener.accept().unwrap();
            let _ = tungstenite::accept(refused);
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            assert!(matches!(ws.read().unwrap(), Message::Binary(_)));
            ws.send(Message::binary(vec![7_u8, 8])).unwrap();
        });

        // Act
        let (mut client, protocol) =
            connect_socket(&path, WebSocketConfig::default(), Duration::from_secs(1)).unwrap();
        client.send(Message::binary(vec![1_u8, 2])).unwrap();
        let reply = client.read().unwrap();

        // Assert
        assert_eq!(protocol, Protocol::Plain);
        assert_eq!(reply.into_data().as_ref(), &[7, 8]);
        server.join().unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
