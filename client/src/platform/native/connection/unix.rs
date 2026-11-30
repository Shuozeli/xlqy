//! The desktop-local game socket never opens a loopback or LAN listener.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use tungstenite::protocol::WebSocketConfig;
use tungstenite::WebSocket;

/// The virtual host is only an HTTP handshake header on an already-connected
/// Unix stream. No DNS lookup or TCP connection is made.
const VIRTUAL_WS_ORIGIN: &str = "ws://xlqy-local.invalid/ws";

pub(super) fn connect_socket(
    path: &Path,
    config: WebSocketConfig,
    poll_interval: Duration,
) -> Result<WebSocket<UnixStream>, String> {
    let stream = UnixStream::connect(path).map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| error.to_string())?;
    let (mut socket, _) =
        tungstenite::client::client_with_config(VIRTUAL_WS_ORIGIN, stream, Some(config))
            .map_err(|error| error.to_string())?;
    socket
        .get_mut()
        .set_read_timeout(Some(poll_interval))
        .map_err(|error| error.to_string())?;
    Ok(socket)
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

    #[test]
    fn private_unix_stream_upgrades_to_binary_websocket_without_tcp() {
        // Arrange
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("xq-uds-{}-{serial}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("game.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            assert!(matches!(ws.read().unwrap(), Message::Binary(_)));
            ws.send(Message::binary(vec![7_u8, 8])).unwrap();
        });

        // Act
        let mut client =
            connect_socket(&path, WebSocketConfig::default(), Duration::from_secs(1)).unwrap();
        client.send(Message::binary(vec![1_u8, 2])).unwrap();
        let reply = client.read().unwrap();

        // Assert
        assert_eq!(reply.into_data().as_ref(), &[7, 8]);
        server.join().unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
