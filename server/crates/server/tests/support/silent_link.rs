//! A TCP relay that can turn client links into half-open connections.
//!
//! Real players lose their link without a FIN: Wi-Fi drops, a laptop sleeps,
//! a NAT forgets the mapping. The server then still sees an open TCP stream
//! that never sends again and never reads what the server writes. This relay
//! forwards bytes in both directions until [`SilentLink::go_silent`], after
//! which the links open at that moment stop reading from either side while
//! both sockets stay open, so the server observes exactly that half-open
//! link. Links accepted later (the client reconnecting) relay normally.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

pub struct SilentLink {
    pub address: SocketAddr,
    links: Arc<Mutex<Vec<watch::Sender<bool>>>>,
    held: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl SilentLink {
    /// Relay every connection made to [`SilentLink::address`] to `upstream`,
    /// listening on the upstream's interface.
    pub async fn start(upstream: SocketAddr) -> Result<Self> {
        Self::start_on(SocketAddr::new(upstream.ip(), 0), upstream).await
    }

    /// Like [`SilentLink::start`], listening on `listen`.
    pub async fn start_on(listen: SocketAddr, upstream: SocketAddr) -> Result<Self> {
        let listener = TcpListener::bind(listen).await?;
        let address = listener.local_addr()?;
        let links = Arc::new(Mutex::new(Vec::new()));
        let accepted = Arc::clone(&links);
        let held = Arc::new(AtomicBool::new(false));
        let hold_new = Arc::clone(&held);
        let task = tokio::spawn(async move {
            let mut relays = Relays(Vec::new());
            while let Ok((client, _)) = listener.accept().await {
                let Ok(server) = TcpStream::connect(upstream).await else {
                    continue;
                };
                let (silent, watcher) = watch::channel(hold_new.load(Ordering::Relaxed));
                accepted.lock().unwrap().push(silent);
                relays.0.push(tokio::spawn(relay(client, server, watcher)));
            }
        });
        Ok(Self {
            address,
            links,
            held,
            task,
        })
    }

    /// From now on nothing crosses the currently open links in either
    /// direction, but no socket is closed: no FIN, no RST.
    pub fn go_silent(&self) {
        for link in self.links.lock().unwrap().iter() {
            let _ = link.send(true);
        }
    }

    /// [`SilentLink::go_silent`], for every later connection as well until
    /// [`SilentLink::release`].
    pub fn hold(&self) {
        self.held.store(true, Ordering::Relaxed);
        self.go_silent();
    }

    /// Connections made from now on work again.
    pub fn release(&self) {
        self.held.store(false, Ordering::Relaxed);
    }
}

impl Drop for SilentLink {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Relay tasks, aborted (and their sockets closed) with the accept loop.
struct Relays(Vec<tokio::task::JoinHandle<()>>);

impl Drop for Relays {
    fn drop(&mut self) {
        for relay in &self.0 {
            relay.abort();
        }
    }
}

async fn relay(client: TcpStream, server: TcpStream, silent: watch::Receiver<bool>) {
    let (client_read, client_write) = client.into_split();
    let (server_read, server_write) = server.into_split();
    let upstream = pump(client_read, server_write, silent.clone());
    let downstream = pump(server_read, client_write, silent);
    let _ = tokio::join!(upstream, downstream);
}

/// Copy `from` to `to` until the link goes silent, then hold both halves
/// open forever without reading.
async fn pump(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    mut silent: watch::Receiver<bool>,
) {
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        if *silent.borrow() {
            break;
        }
        tokio::select! {
            read = from.read(&mut buffer) => match read {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    if *silent.borrow() {
                        break;
                    }
                    if to.write_all(&buffer[..n]).await.is_err() {
                        return;
                    }
                }
            },
            changed = silent.changed() => {
                if changed.is_err() {
                    break;
                }
            }
        }
    }
    // Half-open: keep the sockets alive until the test drops the relay.
    let _held = (from, to);
    std::future::pending::<()>().await;
}
