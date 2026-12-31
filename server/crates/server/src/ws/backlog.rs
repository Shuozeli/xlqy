//! How much of what the server wrote to one client is still on this machine.
//!
//! A slow link does not slow the server down: the system takes megabytes for
//! a connection before a write waits. What is optional
//! (`session::v3_state`) asks here first whether the last one has left.
//!
//! The answer is only about this server's own connection. Behind a proxy that
//! one ends at the proxy, which takes what it can hold and says nothing about
//! the client: `is_behind` then turns true late, or never for a client that is
//! only a little slow. So nothing may rely on it alone.

use std::net::SocketAddr;

use axum::extract::connect_info::{ConnectInfo, Connected};
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use axum::serve::{IncomingStream, Listener};
use tokio::net::{TcpListener, TcpStream};

/// More than this waits: the client is behind.
const BEHIND: usize = 16 * 1024;

/// One client's connection, for [`Backlog::is_behind`].
#[derive(Debug, Clone, Default)]
pub(crate) struct Backlog {
    #[cfg(target_os = "linux")]
    socket: Option<std::sync::Arc<std::os::fd::OwnedFd>>,
    #[cfg(test)]
    pretended: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Backlog {
    /// Whether earlier messages are known to wait for the client. False says
    /// little (see above), and the system tells it only on Linux.
    pub(crate) fn is_behind(&self) -> bool {
        #[cfg(test)]
        if let Some(pretended) = &self.pretended {
            return pretended.load(std::sync::atomic::Ordering::Relaxed);
        }
        self.bytes() > BEHIND
    }

    #[cfg(target_os = "linux")]
    fn of(stream: &TcpStream) -> Self {
        use std::os::fd::AsFd;
        Self {
            socket: stream
                .as_fd()
                .try_clone_to_owned()
                .ok()
                .map(std::sync::Arc::new),
            #[cfg(test)]
            pretended: None,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn of(_stream: &TcpStream) -> Self {
        Self::default()
    }

    /// Bytes that the other end of this connection has not confirmed.
    #[cfg(target_os = "linux")]
    fn bytes(&self) -> usize {
        use std::os::fd::AsRawFd;
        let Some(socket) = &self.socket else {
            return 0;
        };
        let mut waiting: libc::c_int = 0;
        // SAFETY: the descriptor is ours and open, and the call writes one
        // `c_int` to the address it gets.
        let told = unsafe { libc::ioctl(socket.as_raw_fd(), libc::TIOCOUTQ, &mut waiting) };
        if told < 0 {
            return 0;
        }
        usize::try_from(waiting).unwrap_or(0)
    }

    #[cfg(not(target_os = "linux"))]
    fn bytes(&self) -> usize {
        0
    }

    #[cfg(test)]
    pub(crate) fn pretend(behind: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self {
            pretended: Some(behind.clone()),
            ..Self::default()
        }
    }
}

/// The listener's connections, which send at once: by default a small frame
/// waits until the client has confirmed the one before, on Linux up to 40 ms.
pub(super) struct Connections(pub TcpListener);

impl Listener for Connections {
    type Io = TcpStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (stream, address) = Listener::accept(&mut self.0).await;
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "a connection keeps its delay");
        }
        (stream, address)
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

impl Connected<IncomingStream<'_, Connections>> for Backlog {
    fn connect_info(stream: IncomingStream<'_, Connections>) -> Self {
        Self::of(stream.io())
    }
}

tokio::task_local! {
    static OF_REQUEST: Backlog;
}

/// Lets the endpoint, which sees only a request's headers, know its
/// connection ([`of_request`]).
pub(super) async fn know(request: Request, next: Next) -> Response {
    let backlog = request
        .extensions()
        .get::<ConnectInfo<Backlog>>()
        .map(|ConnectInfo(backlog)| backlog.clone())
        .unwrap_or_default();
    OF_REQUEST.scope(backlog, next.run(request)).await
}

/// The connection of the request that is being answered.
pub(super) fn of_request() -> Backlog {
    OF_REQUEST.try_with(Clone::clone).unwrap_or_default()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn a_client_that_reads_nothing_is_behind_until_it_reads() {
        // Arrange
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut server, _) = listener.accept().await.unwrap();
        let backlog = Backlog::of(&server);
        let at_first = backlog.is_behind();
        let sent = vec![7u8; 8 * 1024 * 1024];
        let writing = tokio::spawn(async move {
            server.write_all(&sent).await.unwrap();
            (server, sent.len())
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        // Act
        let unread = backlog.is_behind();
        let mut read = vec![0u8; 8 * 1024 * 1024];
        client.read_exact(&mut read).await.unwrap();
        let (_server, _) = writing.await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let after = backlog.is_behind();

        // Assert
        assert_eq!((at_first, unread, after), (false, true, false));
    }
}
