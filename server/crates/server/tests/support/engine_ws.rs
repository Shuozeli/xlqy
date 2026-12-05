//! A test client's WebSocket that speaks the engine envelope, like the
//! shipped clients: it offers the `eng1` subprotocol, seals every binary
//! frame it sends, reassembles and opens the server's envelope frames
//! (`engine_wire::link::ClientLink`) and answers the engine's pings. Tests
//! keep using `send(Message::Binary(frame))` and `next()`; binary messages
//! they read are the game's writes, as before.

use std::collections::VecDeque;

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::{Request, Response};
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::WebSocketStream;

/// The largest game frame body a test client accepts.
const MAX_BODY: usize = 8 * 1024 * 1024;

pub struct EngineWs<S> {
    inner: WebSocketStream<S>,
    link: ClientLink,
    ready: VecDeque<Vec<u8>>,
}

/// A request for `url` that offers the engine envelope.
pub fn engine_request(url: &str) -> Request {
    let mut request = url.into_client_request().expect("WebSocket URL");
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        SUBPROTOCOL.parse().expect("subprotocol header"),
    );
    request
}

impl<S> EngineWs<S> {
    /// Wrap a socket whose handshake answered with `response`.
    pub fn new(inner: WebSocketStream<S>, response: &Response) -> Self {
        let selected = response
            .headers()
            .get("Sec-WebSocket-Protocol")
            .map(|value| value.as_bytes());
        Self {
            inner,
            link: ClientLink::new(Protocol::from_handshake(selected), MAX_BODY),
            ready: VecDeque::new(),
        }
    }

    /// Whether the server agreed to the envelope.
    #[allow(dead_code)]
    pub fn speaks_envelope(&self) -> bool {
        self.link.protocol().is_engine()
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> EngineWs<S> {
    /// Send `message`; a binary message is one game frame.
    pub async fn send(&mut self, message: Message) -> Result<(), Error> {
        let message = match message {
            Message::Binary(frame) => Message::Binary(self.link.send(frame.to_vec()).into()),
            other => other,
        };
        self.inner.send(message).await
    }

    /// The next message: a binary message is one write of the game.
    pub async fn next(&mut self) -> Option<Result<Message, Error>> {
        loop {
            if let Some(game) = self.ready.pop_front() {
                return Some(Ok(Message::Binary(game.into())));
            }
            let message = match self.inner.next().await? {
                Ok(message) => message,
                Err(error) => return Some(Err(error)),
            };
            let Message::Binary(bytes) = message else {
                return Some(Ok(message));
            };
            let received = match self.link.receive(&bytes) {
                Ok(received) => received,
                Err(error) => {
                    return Some(Err(Error::Io(std::io::Error::other(format!(
                        "engine link: {error:?}"
                    )))))
                }
            };
            for item in received {
                match item {
                    Received::Game(game) => self.ready.push_back(game),
                    Received::Reply(reply) => {
                        if let Err(error) = self.inner.send(Message::Binary(reply.into())).await {
                            return Some(Err(error));
                        }
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    pub async fn close(
        &mut self,
        frame: Option<tokio_tungstenite::tungstenite::protocol::CloseFrame>,
    ) -> Result<(), Error> {
        self.inner.close(frame).await
    }
}

/// Connect to `url` over TCP, offering the engine envelope.
#[allow(dead_code)]
pub async fn connect(
    url: &str,
) -> Result<EngineWs<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, Error> {
    let (socket, response) = tokio_tungstenite::connect_async(engine_request(url)).await?;
    Ok(EngineWs::new(socket, &response))
}
