//! The game server inside another process: the Android client's 单机版
//! (single-player) mode links this crate and runs the same desktop-local
//! server the desktop shell starts as a child (`--desktop-local
//! --strict-accounts`), on its own threads, listening on 127.0.0.1 only.
//!
//! Android forbids executing files from app data, and a logic update ships
//! one library, so the server is linked into the client instead of being a
//! separate program: client and server always speak the same protocol.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use tokio::sync::{mpsc, oneshot};

use crate::runtime::{run_server_with, EmbeddedHooks, ServerConfig};

/// Where the embedded server reads its data and keeps its save.
#[derive(Clone, Debug)]
pub struct EmbeddedOptions {
    /// The server's `data/` directory (`--data`).
    pub data: PathBuf,
    /// The SQLite save file (one per device).
    pub save: PathBuf,
    /// The server log; `None` keeps the process's tracing setup.
    pub log_file: Option<PathBuf>,
    /// Tokio worker threads (the phone shares its cores with the client).
    pub worker_threads: usize,
}

/// What the embedded server is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmbeddedStatus {
    /// Loading the data and the world.
    Loading,
    /// Accepting players on `ws://127.0.0.1:<port>/ws`.
    Ready,
    /// The server stopped with an error before or while serving.
    Failed(String),
    /// The server stopped after saving every session.
    Stopped,
}

type FlushReply = oneshot::Sender<std::result::Result<(), String>>;

const EMBEDDED_FLUSH_CHANNEL_CAPACITY: usize = 16;

/// A running embedded server. Dropping it stops the server (without
/// waiting); call [`EmbeddedServer::shutdown`] to wait for the save.
pub struct EmbeddedServer {
    port: u16,
    status: Arc<(Mutex<EmbeddedStatus>, Condvar)>,
    shutdown: Option<oneshot::Sender<()>>,
    flush: mpsc::Sender<FlushReply>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl EmbeddedServer {
    /// Bind `127.0.0.1:0` and start loading the server on its own threads.
    /// Returns at once; [`EmbeddedServer::status`] says when it is ready.
    pub fn start(options: EmbeddedOptions) -> Result<Self> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let storage_url = format!("sqlite:{}", options.save.display());
        anyhow::ensure!(
            options.save.is_absolute(),
            "the embedded save path must be absolute"
        );
        if let Some(log_file) = &options.log_file {
            install_file_log(log_file);
        }
        crate::db::set_strict_accounts(true);
        let status = Arc::new((Mutex::new(EmbeddedStatus::Loading), Condvar::new()));
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let (flush_tx, flush_rx) = mpsc::channel(EMBEDDED_FLUSH_CHANNEL_CAPACITY);
        let (ready_tx, ready_rx) = oneshot::channel();
        let config = ServerConfig {
            ws_plain_bind: format!("127.0.0.1:{port}"),
            #[cfg(unix)]
            ws_unix_socket: None,
            #[cfg(unix)]
            admin_socket: None,
            data: options.data.clone(),
            storage_url,
            desktop_local: true,
            debug_simulation: false,
            debug_clock_unix_ms: None,
            debug_start_paused: false,
            debug_random_seed: None,
        };
        let hooks = EmbeddedHooks {
            listener,
            shutdown: shutdown_rx,
            flush: flush_rx,
            ready: ready_tx,
        };
        let thread_status = Arc::clone(&status);
        let workers = options.worker_threads.max(1);
        let thread = std::thread::Builder::new()
            .name("xlqy-solo-server".into())
            .spawn(move || {
                let outcome = run_embedded(config, hooks, ready_rx, &thread_status, workers);
                let next = match outcome {
                    Ok(()) => EmbeddedStatus::Stopped,
                    Err(error) => {
                        tracing::error!("embedded server stopped: {error:#}");
                        EmbeddedStatus::Failed(format!("{error:#}"))
                    }
                };
                set_status(&thread_status, next);
            })?;
        Ok(Self {
            port,
            status,
            shutdown: Some(shutdown_tx),
            flush: flush_tx,
            thread: Some(thread),
        })
    }

    /// The local port of `ws://127.0.0.1:<port>/ws`.
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn status(&self) -> EmbeddedStatus {
        self.status.0.lock().unwrap().clone()
    }

    /// Wait until the server is ready or stopped (at most `limit`).
    pub fn wait_ready(&self, limit: Duration) -> EmbeddedStatus {
        let (lock, changed) = &*self.status;
        let guard = lock.lock().unwrap();
        let (guard, _) = changed
            .wait_timeout_while(guard, limit, |status| *status == EmbeddedStatus::Loading)
            .unwrap();
        guard.clone()
    }

    /// Save every live session now (it stays connected) and flush the
    /// storage mirror. Blocks at most `limit`.
    pub fn flush(&self, limit: Duration) -> Result<()> {
        if self.status() != EmbeddedStatus::Ready {
            return Ok(());
        }
        let (reply, mut answer) = oneshot::channel();
        self.flush
            .try_send(reply)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => {
                    anyhow!("too many embedded flush requests pending")
                }
                mpsc::error::TrySendError::Closed(_) => {
                    anyhow!("the embedded server no longer runs")
                }
            })?;
        let deadline = Instant::now() + limit;
        loop {
            match answer.try_recv() {
                Ok(result) => return result.map_err(|error| anyhow!(error)),
                Err(oneshot::error::TryRecvError::Closed) => {
                    return Err(anyhow!("the embedded server stopped during the flush"))
                }
                Err(oneshot::error::TryRecvError::Empty) if Instant::now() >= deadline => {
                    return Err(anyhow!(
                        "the flush took longer than {} ms",
                        limit.as_millis()
                    ))
                }
                Err(oneshot::error::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(5))
                }
            }
        }
    }

    /// Save every session, stop serving and wait for the server thread
    /// (at most `limit`; a slower stop keeps running in the background).
    pub fn shutdown(mut self, limit: Duration) -> Result<()> {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        let (lock, changed) = &*self.status;
        let guard = lock.lock().unwrap();
        let (guard, timeout) = changed
            .wait_timeout_while(guard, limit, |status| {
                matches!(status, EmbeddedStatus::Loading | EmbeddedStatus::Ready)
            })
            .unwrap();
        let status = guard.clone();
        drop(guard);
        if timeout.timed_out() {
            return Err(anyhow!(
                "the server did not stop in {} ms",
                limit.as_millis()
            ));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        match status {
            EmbeddedStatus::Failed(error) => Err(anyhow!(error)),
            _ => Ok(()),
        }
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

fn set_status(status: &Arc<(Mutex<EmbeddedStatus>, Condvar)>, next: EmbeddedStatus) {
    let (lock, changed) = &**status;
    *lock.lock().unwrap() = next;
    changed.notify_all();
}

fn run_embedded(
    config: ServerConfig,
    hooks: EmbeddedHooks,
    ready: oneshot::Receiver<()>,
    status: &Arc<(Mutex<EmbeddedStatus>, Condvar)>,
    workers: usize,
) -> Result<()> {
    // A phone has no operator who could ask for the conversion.
    crate::old_save::check(&config.storage_url, false)?;
    // Same stack as the dedicated server's workers (see `main.rs`).
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(workers)
        .thread_name("xlqy-solo-worker")
        .thread_stack_size(16 * 1024 * 1024)
        .build()?;
    let ready_status = Arc::clone(status);
    runtime.spawn(async move {
        if ready.await.is_ok() {
            let (lock, changed) = &*ready_status;
            let mut current = lock.lock().unwrap();
            if *current == EmbeddedStatus::Loading {
                *current = EmbeddedStatus::Ready;
                changed.notify_all();
            }
        }
    });
    let started = Instant::now();
    tracing::info!(data = %config.data.display(), "embedded server starting");
    let result = runtime.block_on(run_server_with(config, Some(hooks)));
    tracing::info!(
        uptime_s = started.elapsed().as_secs(),
        ok = result.is_ok(),
        "embedded server finished"
    );
    runtime.shutdown_timeout(Duration::from_secs(2));
    result
}

/// Send the server's log to `path` (truncated), unless the process already
/// installed a tracing subscriber.
fn install_file_log(path: &std::path::Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::File::create(path) else {
        return;
    };
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into());
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .try_init();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_data_directory_fails_without_hanging() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("xlqy-embedded-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = EmbeddedOptions {
            data: dir.join("no-such-data"),
            save: dir.join("save.sqlite3"),
            log_file: None,
            worker_threads: 1,
        };

        // Act
        let server = EmbeddedServer::start(options).unwrap();
        let status = server.wait_ready(Duration::from_secs(30));

        // Assert
        assert!(matches!(status, EmbeddedStatus::Failed(_)), "{status:?}");
        assert!(server.port() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_from_before_3_0_is_refused_and_not_changed() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("xlqy-embedded-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save = dir.join("save.sqlite3");
        crate::db::init_schema(&format!("sqlite:{}", save.display())).unwrap();
        let old = rusqlite::Connection::open(&save).unwrap();
        old.execute_batch(
            "INSERT INTO characters (account, name, data, revision) VALUES ('a', 'b', '{}', 1);
             PRAGMA user_version = 3;",
        )
        .unwrap();
        let options = EmbeddedOptions {
            data: dir.join("no-such-data"),
            save,
            log_file: None,
            worker_threads: 1,
        };

        // Act
        let server = EmbeddedServer::start(options).unwrap();
        let status = server.wait_ready(Duration::from_secs(30));

        // Assert
        let refused = matches!(&status, EmbeddedStatus::Failed(why) if why.contains("before XLQY 3.0"));
        assert!(refused, "{status:?}");
        let version: i64 = old
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_real_data_serves_flushes_and_stops_cleanly() {
        // Arrange
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        if !data.join("maps").is_dir() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("xlqy-embedded-real-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = EmbeddedOptions {
            data,
            save: dir.join("save.sqlite3"),
            log_file: None,
            worker_threads: 2,
        };
        let server = EmbeddedServer::start(options).unwrap();
        assert_eq!(
            server.wait_ready(Duration::from_secs(120)),
            EmbeddedStatus::Ready
        );

        // Act
        let flushed = server.flush(Duration::from_secs(10));
        let reachable = std::net::TcpStream::connect(("127.0.0.1", server.port())).is_ok();
        let stopped = server.shutdown(Duration::from_secs(30));

        // Assert
        assert!(flushed.is_ok(), "{flushed:?}");
        assert!(reachable);
        assert!(stopped.is_ok(), "{stopped:?}");
        assert!(dir.join("save.sqlite3").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
