use anyhow::{anyhow, Context, Result};
use axum::http::Uri;
use futures_util::{SinkExt, StreamExt};
use rusqlite::OptionalExtension;
#[cfg(feature = "test-world-harness")]
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
#[cfg(feature = "test-world-harness")]
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
#[cfg(feature = "test-world-harness")]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio_tungstenite::tungstenite::Message;
#[cfg(feature = "test-world-harness")]
use xlqy3_server::test_world_harness::{
    self, SeedTestWorldOptions, SeededTestWorld, TestWorldProvenance,
};
use xlqy3_shared::encode::{decode_s2c, encode_c2s, is_world_snapshot_frame};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

const START_TIMEOUT: Duration = Duration::from_secs(90);
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(5);
/// Default number of live production server children per test binary.
const DEFAULT_MAX_LIVE_SERVERS: usize = 4;

/// Each child loads the complete production data set (~730 MB resident), and
/// libtest runs every test of a binary in parallel. Unbounded, a suite such as
/// `production_e2e` starts a dozen children at once; on a memory-constrained
/// host the swap storm then pushes the long `starter_pack` journey past its
/// per-message deadlines. Children are therefore admitted through a bounded
/// pool (`XLQY_E2E_MAX_SERVERS`, default 4). The wait happens before any
/// readiness or message deadline starts, so it never counts against them.
async fn live_server_permit() -> Result<tokio::sync::SemaphorePermit<'static>> {
    static PERMITS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    let permits = PERMITS.get_or_init(|| {
        let limit = std::env::var("XLQY_E2E_MAX_SERVERS")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_MAX_LIVE_SERVERS);
        tokio::sync::Semaphore::new(limit)
    });
    permits
        .acquire()
        .await
        .map_err(|_| anyhow!("production server pool closed"))
}

fn child_web_origins(configured: Option<&str>, review_url: Option<&str>) -> Result<Option<String>> {
    if let Some(configured) = configured.map(str::trim).filter(|value| !value.is_empty()) {
        return Ok(Some(configured.to_string()));
    }
    let Some(review_url) = review_url.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let uri: Uri = review_url
        .parse()
        .with_context(|| format!("parse XLQY_REVIEW_URL {review_url:?}"))?;
    let scheme = uri.scheme_str().unwrap_or_default();
    let authority = uri
        .authority()
        .map(|value| value.as_str())
        .unwrap_or_default();
    anyhow::ensure!(
        matches!(scheme, "http" | "https") && !authority.is_empty(),
        "XLQY_REVIEW_URL must be an absolute HTTP(S) URL"
    );
    Ok(Some(format!("{scheme}://{authority}")))
}

/// A free port below the range the system hands to outgoing connections
/// (32768 on Linux, 49152 on macOS). A port from that range could be taken by
/// one of the test clients before the server binds it. Each process starts at
/// its own place and never offers a port twice in a row.
fn unused_tcp_address() -> Result<SocketAddr> {
    const FIRST: u32 = 20_000;
    const COUNT: u32 = 12_000;
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let bind_ip = std::env::var("XLQY_E2E_BIND_IP").unwrap_or_else(|_| "127.0.0.1".into());
    let start = std::process::id().wrapping_mul(97);
    for _ in 0..COUNT {
        let step = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let port = FIRST + start.wrapping_add(step) % COUNT;
        if let Ok(listener) = StdTcpListener::bind(format!("{bind_ip}:{port}")) {
            return Ok(listener.local_addr()?);
        }
    }
    Err(anyhow!("no free port on {bind_ip} for a test server"))
}

/// Prefix of every throwaway storage directory; `clear_storage` refuses any
/// other directory.
const STORAGE_DIR_PREFIX: &str = "xlqy3-e2e-";

/// The SQLite file behind a `sqlite:` storage URL.
fn storage_file(storage_url: &str) -> PathBuf {
    PathBuf::from(
        storage_url
            .strip_prefix("sqlite://")
            .or_else(|| storage_url.strip_prefix("sqlite:"))
            .unwrap_or(storage_url),
    )
}

/// The test server's save, for evidence reads and fixture edits; `None`
/// before the server (or the test-world seeder) has created it.
fn open_storage(storage_url: &str) -> Result<Option<rusqlite::Connection>> {
    let path = storage_file(storage_url);
    if !path.exists() {
        return Ok(None);
    }
    let connection = rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("open test storage {}", path.display()))?;
    connection.busy_timeout(Duration::from_secs(10))?;
    Ok(Some(connection))
}

/// The stored save envelope (JSON) of one character.
fn stored_character_data(storage_url: &str, account: &str, name: &str) -> Result<Option<String>> {
    let Some(connection) = open_storage(storage_url)? else {
        return Ok(None);
    };
    Ok(connection
        .query_row(
            "SELECT data FROM characters WHERE account = ?1 AND name = ?2",
            [account, name],
            |row| row.get(0),
        )
        .optional()?)
}

/// The stored guild registry envelope (JSON).
fn stored_guild_registry_data(storage_url: &str) -> Result<Option<String>> {
    let Some(connection) = open_storage(storage_url)? else {
        return Ok(None);
    };
    Ok(connection
        .query_row("SELECT data FROM guild_registry WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()?)
}

/// Delete the throwaway storage directory: the save and its side files.
fn clear_storage(storage_url: &str) -> Result<()> {
    let path = storage_file(storage_url);
    let Some(directory) = path.parent() else {
        return Ok(());
    };
    anyhow::ensure!(
        directory
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(STORAGE_DIR_PREFIX)),
        "refusing to remove non-test storage directory {}",
        directory.display()
    );
    match std::fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            Err(error).with_context(|| format!("remove test storage {}", directory.display()))
        }
    }
}

struct StorageNamespaceGuard {
    storage_url: String,
    armed: bool,
}

impl StorageNamespaceGuard {
    fn new(storage_url: String) -> Self {
        Self {
            storage_url,
            armed: true,
        }
    }

    fn cleanup(&mut self) -> Result<()> {
        if self.armed {
            clear_storage(&self.storage_url)?;
            self.armed = false;
        }
        Ok(())
    }
}

impl Drop for StorageNamespaceGuard {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn spawn_child(
    ws_plain_addr: SocketAddr,
    storage_url: &str,
    debug_clock_unix_ms: Option<u64>,
    debug_random_seed: Option<u64>,
) -> Result<Child> {
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data")
        .canonicalize()
        .context("locate production data directory")?;

    let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
    if let Some(web_origins) = child_web_origins(
        std::env::var("XLQY_WEB_ORIGINS").ok().as_deref(),
        std::env::var("XLQY_REVIEW_URL").ok().as_deref(),
    )? {
        command.env("XLQY_WEB_ORIGINS", web_origins);
    }
    // A test that asserts on the server's own log names a file for it.
    let stdout = if let Some(path) = std::env::var_os("XLQY_E2E_SERVER_LOG") {
        std::fs::File::create(path)
            .context("create the server log")?
            .into()
    } else if std::env::var_os("XLQY_E2E_SERVER_STDOUT").is_some() {
        Stdio::inherit()
    } else {
        Stdio::null()
    };
    command
        .arg("--ws-plain-bind")
        .arg(ws_plain_addr.to_string())
        .arg("--data")
        .arg(data_dir)
        .arg("--storage-url")
        .arg(storage_url)
        // The production binary and router remain under test, while the E2E
        // harness gains the same controllable clock used by deterministic
        // browser timelines. This flag is test-process-local.
        .arg("--debug-simulation");
    // A test of the admin tool names the socket for it.
    if let Some(socket) = std::env::var_os("XLQY_E2E_ADMIN_SOCKET") {
        command.arg("--admin-socket").arg(socket);
    }
    if let Some(unix_ms) = debug_clock_unix_ms {
        command
            .arg("--debug-clock-unix-ms")
            .arg(unix_ms.to_string());
    }
    if let Some(seed) = debug_random_seed {
        command.arg("--debug-random-seed").arg(seed.to_string());
    }
    command
        .env(
            "RUST_LOG",
            std::env::var("XLQY_E2E_RUST_LOG").unwrap_or_else(|_| "warn".into()),
        )
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .context("spawn production server binary")
}

#[cfg(test)]
mod tests {
    use super::child_web_origins;

    #[test]
    fn explicit_web_origins_override_the_review_url() {
        // Arrange
        let configured = "https://game.example.test,http://dev.example.test:9394";

        // Act
        let origins = child_web_origins(
            Some(configured),
            Some("https://ignored.example.test/review/"),
        )
        .unwrap();

        // Assert
        assert_eq!(origins.as_deref(), Some(configured));
    }

    #[test]
    fn browser_test_origin_is_derived_from_the_review_url() {
        // Arrange
        let review_url = "http://dev.example.com:9394/build/?v=2";

        // Act
        let origins = child_web_origins(None, Some(review_url)).unwrap();

        // Assert
        assert_eq!(
            origins.as_deref(),
            Some("http://dev.example.com:9394")
        );
    }

    #[test]
    fn non_browser_test_keeps_fail_closed_origin_policy() {
        // Arrange / Act
        let origins = child_web_origins(None, None).unwrap();

        // Assert
        assert_eq!(origins, None);
    }

    #[test]
    fn unsupported_review_url_scheme_is_rejected() {
        // Arrange / Act
        let error = child_web_origins(None, Some("ftp://game.example.test/build/")).unwrap_err();

        // Assert
        assert!(error
            .to_string()
            .contains("must be an absolute HTTP(S) URL"));
    }
}

async fn wait_until_ready(child: &mut Child, ws_plain_addr: SocketAddr) -> Result<()> {
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if TcpStream::connect(ws_plain_addr).await.is_ok() {
            return Ok(());
        }
        if let Some(status) = child.try_wait()? {
            return Err(anyhow!(
                "production server exited before readiness with {status}"
            ));
        }
        if Instant::now() >= deadline {
            let _ = child.start_kill();
            return Err(anyhow!(
                "production server did not listen on {ws_plain_addr} within {START_TIMEOUT:?}"
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A real `xlqy3-server` child process with its own throwaway SQLite save.
///
/// This deliberately launches Cargo's compiled server binary. It must not
/// depend on, or route through, the standalone `xlqy3-e2e` test server.
pub struct ProductionServer {
    child: Child,
    storage_guard: StorageNamespaceGuard,
    #[cfg(feature = "test-world-harness")]
    seeded_world: Option<SeededTestWorld>,
    pub ws_plain_addr: SocketAddr,
    pub storage_url: String,
    // Declared last so the child is killed before its pool slot is released.
    _live_permit: tokio::sync::SemaphorePermit<'static>,
}

impl ProductionServer {
    /// A new save in its own temp directory. The file name (at least 8
    /// characters) is the test world's storage namespace in its provenance.
    fn isolated_storage_url(label: &str) -> String {
        let id = uuid::Uuid::new_v4().simple();
        let directory = std::env::temp_dir().join(format!("{STORAGE_DIR_PREFIX}{id}"));
        format!(
            "sqlite://{}",
            directory
                .join(format!("xlqy3_{label}_{id}.sqlite3"))
                .display()
        )
    }

    pub async fn spawn() -> Result<Self> {
        let live_permit = live_server_permit().await?;
        let ws_plain_addr = unused_tcp_address()?;
        let storage_url = Self::isolated_storage_url("production_e2e");
        let storage_guard = StorageNamespaceGuard::new(storage_url.clone());

        let mut child = spawn_child(ws_plain_addr, &storage_url, None, None)?;
        if let Err(error) = wait_until_ready(&mut child, ws_plain_addr).await {
            clear_storage(&storage_url)?;
            return Err(error);
        }

        Ok(Self {
            child,
            storage_guard,
            #[cfg(feature = "test-world-harness")]
            seeded_world: None,
            ws_plain_addr,
            storage_url,
            _live_permit: live_permit,
        })
    }

    /// Materialize the complete Arrange state before starting the real server.
    #[cfg(feature = "test-world-harness")]
    pub async fn spawn_with_world(source: &str, credentials: TestWorldCredentials) -> Result<Self> {
        let live_permit = live_server_permit().await?;
        let ws_plain_addr = unused_tcp_address()?;
        let storage_url = Self::isolated_storage_url("test_world");
        let storage_guard = StorageNamespaceGuard::new(storage_url.clone());
        let data_dir = production_data_dir()?;
        let seeded_world = test_world_harness::seed_world_source(
            &storage_url,
            &data_dir,
            source,
            &SeedTestWorldOptions {
                test_default_password: credentials.test_default_password,
                environment: credentials.environment,
                build_identity: option_env!("XLQY_BUILD_IDENTITY")
                    .unwrap_or(env!("CARGO_PKG_VERSION"))
                    .to_string(),
            },
        )?;

        let debug_clock_unix_ms = match &seeded_world.provenance.clock {
            xlqy3_test_world::ClockSeed::Controlled { unix_ms } => Some(*unix_ms),
            xlqy3_test_world::ClockSeed::System => None,
        };
        let mut child = spawn_child(
            ws_plain_addr,
            &storage_url,
            debug_clock_unix_ms,
            Some(seeded_world.provenance.random_seed),
        )?;
        wait_until_ready(&mut child, ws_plain_addr).await?;
        let server = Self {
            child,
            storage_guard,
            seeded_world: Some(seeded_world),
            ws_plain_addr,
            storage_url,
            _live_permit: live_permit,
        };
        server.ready().await?;
        Ok(server)
    }

    /// Listener and process readiness barrier used after seed read-back.
    #[cfg(feature = "test-world-harness")]
    pub async fn ready(&self) -> Result<()> {
        TcpStream::connect(self.ws_plain_addr)
            .await
            .with_context(|| format!("production server is not ready on {}", self.ws_plain_addr))?;
        Ok(())
    }

    #[cfg(feature = "test-world-harness")]
    pub fn provenance(&self) -> Result<&TestWorldProvenance> {
        self.seeded_world
            .as_ref()
            .map(|world| &world.provenance)
            .context("production server was not spawned from a test world")
    }

    #[cfg(feature = "test-world-harness")]
    pub fn write_provenance(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .context("test-world provenance path has no parent")?;
        std::fs::create_dir_all(parent)?;
        std::fs::write(path, serde_json::to_vec_pretty(self.provenance()?)?)?;
        Ok(())
    }

    /// OS process id of the spawned server (RSS sampling in soak tests).
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    #[cfg(feature = "test-world-harness")]
    pub fn fixture_handles(&self) -> Result<Vec<&str>> {
        Ok(self
            .seeded_world
            .as_ref()
            .context("production server was not spawned from a test world")?
            .handles()
            .collect())
    }

    /// Resolve a declaration handle, perform real binary FlatBuffers login,
    /// select the declared character, and wait for EnterMap.
    #[cfg(feature = "test-world-harness")]
    pub async fn login(&self, character_handle: &str) -> Result<ProductionClient> {
        let identity = self
            .seeded_world
            .as_ref()
            .and_then(|world| world.login(character_handle))
            .with_context(|| format!("unknown test-world character handle {character_handle:?}"))?
            .clone();
        let mut client = self.connect().await?;
        client
            .send(C2sMsg::Login {
                account: identity.account.clone(),
                password: identity.password().to_string(),
                version: xlqy3_shared::LOGIN_VERSION,
                client_kind: xlqy3_shared::models::ClientKind::Unspecified,
                locale: Default::default(),
            })
            .await?;
        match client.receive().await? {
            S2cMsg::LoginOk { chars }
                if chars.iter().any(|entry| entry.name == identity.character) => {}
            other => {
                return Err(anyhow!(
                    "fixture handle {character_handle:?} character missing during login: {other:?}"
                ));
            }
        }
        client
            .send(C2sMsg::SelectChar {
                name: identity.character.clone(),
            })
            .await?;
        client
            .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
            .await
            .map_err(|error| {
                anyhow!(
                    "fixture handle {character_handle:?} did not enter map as {}: {error:#}",
                    identity.character
                )
            })?;
        Ok(client)
    }

    /// The seeded (account, password, character) of a declaration handle.
    #[cfg(feature = "test-world-harness")]
    pub fn login_identity(&self, character_handle: &str) -> Result<(String, String, String)> {
        let identity = self
            .seeded_world
            .as_ref()
            .and_then(|world| world.login(character_handle))
            .with_context(|| format!("unknown test-world character handle {character_handle:?}"))?;
        Ok((
            identity.account.clone(),
            identity.password().to_string(),
            identity.character.clone(),
        ))
    }

    pub async fn connect(&self) -> Result<ProductionClient> {
        ProductionClient::connect(self.ws_plain_addr).await
    }

    #[cfg(feature = "test-world-harness")]
    async fn debug_clock_post(&self, path: &str) -> Result<()> {
        let mut stream = TcpStream::connect(self.ws_plain_addr).await?;
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            self.ws_plain_addr
        );
        stream.write_all(request.as_bytes()).await?;
        let mut response = Vec::new();
        tokio::time::timeout(MESSAGE_TIMEOUT, stream.read_to_end(&mut response))
            .await
            .context("timed out advancing production simulation clock")??;
        let status = String::from_utf8_lossy(&response);
        if !status.starts_with("HTTP/1.1 204") {
            return Err(anyhow!(
                "debug simulation request {path} failed: {} ({})",
                status.lines().next().unwrap_or("empty response"),
                status.lines().last().unwrap_or_default()
            ));
        }
        Ok(())
    }

    /// Pause and advance the production server's injected logical clock
    /// through the real debug-only HTTP control boundary.
    #[cfg(feature = "test-world-harness")]
    pub async fn pause_clock(&self) -> Result<()> {
        self.debug_clock_post("/debug/simulation/pause").await
    }

    #[cfg(feature = "test-world-harness")]
    pub async fn advance_clock(&self, milliseconds: u64) -> Result<()> {
        self.debug_clock_post(&format!("/debug/simulation/advance/{milliseconds}"))
            .await
    }

    #[cfg(feature = "test-world-harness")]
    pub async fn resume_clock(&self) -> Result<()> {
        self.debug_clock_post("/debug/simulation/resume").await
    }

    /// Replace `map`'s enemies with one `name` through the debug-only combat
    /// showcase; talk NPCs stay. The grid's first cell is 392 px left of `x`.
    #[cfg(feature = "test-world-harness")]
    pub async fn debug_combat_showcase(&self, map: &str, name: &str, x: u16, y: u16) -> Result<()> {
        let query = format!(
            "map={}&name={}&x={x}&y={y}&count=1&reset=true",
            query_value(map),
            query_value(name)
        );
        self.debug_clock_post(&format!("/debug/simulation/combat/showcase?{query}"))
            .await
    }

    /// Place `name`'s talk NPC at (`x`, `y`) on `map` through the debug-only
    /// dialogue showcase route, with the dialogue of `source_map`.
    #[cfg(feature = "test-world-harness")]
    pub async fn debug_dialogue_showcase(
        &self,
        source_map: &str,
        map: &str,
        name: &str,
        x: u16,
        y: u16,
    ) -> Result<()> {
        let query = format!(
            "source_map={}&map={}&name={}&x={x}&y={y}",
            query_value(source_map),
            query_value(map),
            query_value(name)
        );
        self.debug_clock_post(&format!("/debug/simulation/dialogue/showcase?{query}"))
            .await
    }

    /// Replace `map`'s actors with resource `index` of `mode` (`dig`,
    /// `gather`, `peel`) at (`x`, `y`) through the debug-only route.
    #[cfg(feature = "test-world-harness")]
    pub async fn debug_resource_showcase(
        &self,
        map: &str,
        (x, y): (u16, u16),
        mode: &str,
        index: usize,
    ) -> Result<()> {
        let query = format!(
            "map={}&x={x}&y={y}&mode={mode}&index={index}&full=false&at_origin=true",
            query_value(map)
        );
        self.debug_clock_post(&format!("/debug/simulation/resources/showcase?{query}"))
            .await
    }

    /// Wait until the server ends by itself.
    pub async fn wait_exit(&mut self) -> Result<std::process::ExitStatus> {
        let ended = tokio::time::timeout(Duration::from_secs(20), self.child.wait()).await;
        Ok(ended.context("the server still runs")??)
    }

    /// Restart the real server process while preserving its isolated
    /// storage. This exercises startup recovery rather than constructing a
    /// second in-memory test world.
    pub async fn restart(mut self) -> Result<Self> {
        if self.child.try_wait()?.is_none() {
            self.child.start_kill()?;
            let _ = self.child.wait().await?;
        }
        let ws_plain_addr = unused_tcp_address()?;
        let debug_clock_unix_ms = {
            #[cfg(feature = "test-world-harness")]
            {
                self.seeded_world
                    .as_ref()
                    .and_then(|world| match &world.provenance.clock {
                        xlqy3_test_world::ClockSeed::Controlled { unix_ms } => Some(*unix_ms),
                        xlqy3_test_world::ClockSeed::System => None,
                    })
            }
            #[cfg(not(feature = "test-world-harness"))]
            {
                None
            }
        };
        let debug_random_seed = {
            #[cfg(feature = "test-world-harness")]
            {
                self.seeded_world
                    .as_ref()
                    .map(|world| world.provenance.random_seed)
            }
            #[cfg(not(feature = "test-world-harness"))]
            {
                None
            }
        };
        let mut child = spawn_child(
            ws_plain_addr,
            &self.storage_url,
            debug_clock_unix_ms,
            debug_random_seed,
        )?;
        wait_until_ready(&mut child, ws_plain_addr).await?;
        self.child = child;
        self.ws_plain_addr = ws_plain_addr;
        Ok(self)
    }

    /// Stop the server like `systemctl stop` (SIGTERM), then start it again
    /// on the same storage. Returns the stopped process's exit status.
    pub async fn graceful_restart(mut self) -> Result<(Self, std::process::ExitStatus)> {
        let pid = self.child.id().context("production server already exited")?;
        let signalled = std::process::Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status()?;
        anyhow::ensure!(signalled.success(), "kill -TERM {pid} failed");
        let exit = tokio::time::timeout(Duration::from_secs(40), self.child.wait())
            .await
            .context("production server did not stop after SIGTERM")??;
        let restarted = self.restart().await?;
        Ok((restarted, exit))
    }

    /// Stop the server (SIGTERM when `graceful`, else SIGKILL like a crash)
    /// and start it again on the same address and storage, so a browser page
    /// that keeps its `ws-url` can reconnect. Returns the stop's exit status.
    #[allow(dead_code)] // reconnect_browser_e2e only
    pub async fn restart_in_place(&mut self, graceful: bool) -> Result<std::process::ExitStatus> {
        let pid = self.child.id().context("production server already exited")?;
        let signal = if graceful { "-TERM" } else { "-KILL" };
        let signalled = std::process::Command::new("kill")
            .arg(signal)
            .arg(pid.to_string())
            .status()?;
        anyhow::ensure!(signalled.success(), "kill {signal} {pid} failed");
        let exit = tokio::time::timeout(Duration::from_secs(40), self.child.wait())
            .await
            .context("production server did not stop")??;
        let (debug_clock_unix_ms, debug_random_seed) = {
            #[cfg(feature = "test-world-harness")]
            {
                let provenance = self.seeded_world.as_ref().map(|world| &world.provenance);
                (
                    provenance.and_then(|provenance| match &provenance.clock {
                        xlqy3_test_world::ClockSeed::Controlled { unix_ms } => Some(*unix_ms),
                        xlqy3_test_world::ClockSeed::System => None,
                    }),
                    provenance.map(|provenance| provenance.random_seed),
                )
            }
            #[cfg(not(feature = "test-world-harness"))]
            {
                (None, None)
            }
        };
        let mut child = spawn_child(
            self.ws_plain_addr,
            &self.storage_url,
            debug_clock_unix_ms,
            debug_random_seed,
        )?;
        wait_until_ready(&mut child, self.ws_plain_addr).await?;
        self.child = child;
        Ok(exit)
    }

    /// Wait until the asynchronous snapshot contains the exact player field.
    pub async fn wait_for_player_field(
        &self,
        account: &str,
        name: &str,
        field: &str,
        expected: u64,
    ) -> Result<()> {
        self.wait_for_player_field_in(account, name, field, expected..=expected)
            .await
    }

    /// As [`Self::wait_for_player_field`], for a value that chance adds to.
    pub async fn wait_for_player_field_in(
        &self,
        account: &str,
        name: &str,
        field: &str,
        expected: std::ops::RangeInclusive<u64>,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let observed = self.player_field(account, name, field)?;
            if observed.is_some_and(|value| expected.contains(&value)) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(anyhow!(
                    "stored player field {field} did not become {expected:?}; last value was {observed:?}"
                ));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn player_field(&self, account: &str, name: &str, field: &str) -> Result<Option<u64>> {
        let Some(data) = stored_character_data(&self.storage_url, account, name)? else {
            return Ok(None);
        };
        let envelope: serde_json::Value = serde_json::from_str(&data)?;
        Ok(envelope
            .get("player")
            .and_then(|player| player.get(field))
            .and_then(serde_json::Value::as_u64))
    }

    /// Read one durable selected-server sectioned task value after a browser
    /// workflow. This is evidence-only: fixture mutation still goes through
    /// the production protocol and source scripts.
    #[cfg(feature = "test-world-harness")]
    pub fn player_task_source_value(
        &self,
        account: &str,
        name: &str,
        section: &str,
        key: &str,
    ) -> Result<Option<i64>> {
        let Some(data) = stored_character_data(&self.storage_url, account, name)? else {
            return Ok(None);
        };
        let envelope: serde_json::Value = serde_json::from_str(&data)?;
        Ok(envelope
            .pointer(&format!(
                "/player/task_state/source_values/{}/{}",
                section.replace('~', "~0").replace('/', "~1"),
                key.replace('~', "~0").replace('/', "~1"),
            ))
            .and_then(serde_json::Value::as_i64))
    }

    /// The stored save envelope (JSON) of one character, as the server wrote it.
    #[allow(dead_code)]
    pub fn stored_player_envelope(
        &self,
        account: &str,
        name: &str,
    ) -> Result<Option<serde_json::Value>> {
        stored_character_data(&self.storage_url, account, name)?
            .map(|data| serde_json::from_str(&data).map_err(anyhow::Error::from))
            .transpose()
    }

    /// Arrange-only: replace one offline character's stored save envelope.
    #[allow(dead_code)]
    pub fn replace_stored_player_envelope(
        &self,
        account: &str,
        name: &str,
        envelope: &serde_json::Value,
    ) -> Result<()> {
        let connection = open_storage(&self.storage_url)?.context("test storage missing")?;
        let updated = connection.execute(
            "UPDATE characters SET data = ?3 WHERE account = ?1 AND name = ?2",
            [account, name, envelope.to_string().as_str()],
        )?;
        anyhow::ensure!(
            updated == 1,
            "player fixture {account}/{name} is not stored"
        );
        Ok(())
    }

    /// The stored guild registry envelope (JSON).
    #[allow(dead_code)]
    pub fn stored_guild_registry(&self) -> Result<Option<serde_json::Value>> {
        stored_guild_registry_data(&self.storage_url)?
            .map(|data| serde_json::from_str(&data).map_err(anyhow::Error::from))
            .transpose()
    }

    pub fn set_player_gold(&self, account: &str, name: &str, gold: u64) -> Result<()> {
        let data = stored_character_data(&self.storage_url, account, name)?
            .with_context(|| format!("load player fixture {account}/{name}"))?;
        let mut envelope: serde_json::Value = serde_json::from_str(&data)?;
        let player = envelope
            .get_mut("player")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or_else(|| anyhow!("player fixture has no typed player object"))?;
        player.insert("gold".to_string(), serde_json::Value::from(gold));
        let data = serde_json::to_string(&envelope)?;
        let connection = open_storage(&self.storage_url)?.context("test storage missing")?;
        let updated = connection.execute(
            "UPDATE characters SET data = ?3 WHERE account = ?1 AND name = ?2",
            [account, name, data.as_str()],
        )?;
        anyhow::ensure!(
            updated == 1,
            "player fixture {account}/{name} is not stored"
        );
        Ok(())
    }

    /// Wait for the complete guild snapshot mirrored by the nonblocking worker.
    pub async fn wait_for_guild_member_presence(
        &self,
        guild_name: &str,
        member_name: &str,
        expected: bool,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let observed = self.guild_member_presence(guild_name, member_name)?;
            if observed == Some(expected) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(anyhow!(
                    "stored guild member {guild_name}/{member_name} did not become {expected}; last value was {observed:?}"
                ));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn guild_member_presence(&self, guild_name: &str, member_name: &str) -> Result<Option<bool>> {
        let Some(data) = stored_guild_registry_data(&self.storage_url)? else {
            return Ok(None);
        };
        let envelope: serde_json::Value = serde_json::from_str(&data)?;
        Ok(envelope
            .get("registry")
            .and_then(|registry| registry.get("guilds"))
            .and_then(|guilds| guilds.get(guild_name))
            .and_then(|guild| guild.get("members"))
            .and_then(|members| members.get(member_name))
            .and_then(|member| member.get("online"))
            .and_then(serde_json::Value::as_bool))
    }

    #[cfg(feature = "test-world-harness")]
    pub async fn wait_for_guild_absent(&self, guild_name: &str) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let data = stored_guild_registry_data(&self.storage_url)?;
            let absent = data
                .as_deref()
                .map(serde_json::from_str::<serde_json::Value>)
                .transpose()?
                .and_then(|envelope| {
                    envelope
                        .get("registry")
                        .and_then(|registry| registry.get("guilds"))
                        .and_then(|guilds| guilds.get(guild_name))
                        .cloned()
                })
                .is_none();
            if absent {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(anyhow!("stored guild {guild_name} was not removed"));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    pub async fn shutdown(mut self) -> Result<()> {
        if self.child.try_wait()?.is_none() {
            self.child.start_kill()?;
            let _ = self.child.wait().await?;
        }
        self.storage_guard.cleanup()
    }
}

impl Drop for ProductionServer {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

#[cfg(feature = "test-world-harness")]
fn production_data_dir() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data")
        .canonicalize()
        .context("locate production data directory")
}

#[cfg(feature = "test-world-harness")]
pub struct TestWorldCredentials {
    test_default_password: String,
    environment: BTreeMap<String, String>,
}

#[cfg(feature = "test-world-harness")]
impl TestWorldCredentials {
    pub fn new(test_default_password: impl Into<String>) -> Self {
        Self {
            test_default_password: test_default_password.into(),
            environment: BTreeMap::new(),
        }
    }

    pub fn with_environment(
        mut self,
        variable: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.environment.insert(variable.into(), value.into());
        self
    }
}

type ProductionSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;
type InboundMessage = std::result::Result<Message, tokio_tungstenite::tungstenite::Error>;

/// A real binary-FlatBuffers WebSocket session against the production `/ws`
/// route (the same `ws::game_loop` the desktop and web clients use).
///
/// Like the shipped clients, it treats the binary messages as a byte stream
/// of size-prefixed FlatBuffers frames: the server may batch several frames
/// of one command response into a single WebSocket message. It also drains the
/// socket continuously in a background task, as a real client does: the
/// server's per-connection WebSocket task does not read inbound frames while
/// an outbound send is blocked on an unread socket (e.g. the login
/// catalogue/snapshot burst to a second client the test is not reading yet).
pub struct ProductionClient {
    sink: futures_util::stream::SplitSink<ProductionSocket, Message>,
    inbound: tokio::sync::mpsc::UnboundedReceiver<InboundMessage>,
    reader: tokio::task::JoinHandle<()>,
    pending: Vec<u8>,
    /// The engine envelope, as the shipped clients speak it.
    link: engine_wire::link::ClientLink,
}

impl Drop for ProductionClient {
    fn drop(&mut self) {
        // Dropping both halves closes the connection, as the TCP client did.
        self.reader.abort();
    }
}

#[cfg(feature = "test-world-harness")]
pub fn storage_namespace_is_empty(storage_url: &str) -> Result<bool> {
    let Some(connection) = open_storage(storage_url)? else {
        return Ok(true);
    };
    let mut total = 0_i64;
    for table in [
        "accounts",
        "characters",
        "active_names",
        "restore_commands",
        "guild_registry",
        "reward_ledger",
    ] {
        total += connection.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get::<_, i64>(0)
        })?;
    }
    Ok(total == 0)
}

impl ProductionClient {
    /// Connect to `address` instead of the server itself, e.g. a relay.
    pub async fn connect_to(address: SocketAddr) -> Result<Self> {
        Self::connect(address).await
    }

    async fn connect(address: SocketAddr) -> Result<Self> {
        let url = format!("ws://{address}/ws");
        let (socket, response) =
            tokio_tungstenite::connect_async(super::engine_ws::engine_request(&url))
                .await
                .with_context(|| format!("connect production WebSocket {url}"))?;
        let selected = response
            .headers()
            .get("Sec-WebSocket-Protocol")
            .map(|value| value.as_bytes());
        let link = engine_wire::link::ClientLink::new(
            engine_wire::protocol::Protocol::from_handshake(selected),
            8 * 1024 * 1024,
        );
        let (sink, mut stream) = socket.split();
        let (sender, inbound) = tokio::sync::mpsc::unbounded_channel();
        let reader = tokio::spawn(async move {
            while let Some(message) = stream.next().await {
                let closed = !matches!(
                    message,
                    Ok(Message::Binary(_)
                        | Message::Ping(_)
                        | Message::Pong(_)
                        | Message::Frame(_))
                );
                if sender.send(message).is_err() || closed {
                    break;
                }
            }
        });
        Ok(Self {
            sink,
            inbound,
            reader,
            pending: Vec::new(),
            link,
        })
    }

    pub async fn send(&mut self, message: C2sMsg) -> Result<()> {
        self.sink
            .send(Message::Binary(self.link.send(encode_c2s(&message)).into()))
            .await
            .context("send production WebSocket frame")
    }

    /// Send an already encoded size-prefixed C2s frame (e.g. a login with
    /// the appended `catalogue_hash`).
    #[cfg(feature = "test-world-harness")]
    pub async fn send_frame(&mut self, frame: Vec<u8>) -> Result<()> {
        self.sink
            .send(Message::Binary(self.link.send(frame).into()))
            .await
            .context("send production WebSocket frame")
    }

    /// Split one complete size-prefixed frame off the buffered byte stream.
    fn take_buffered_frame(&mut self) -> Result<Option<Vec<u8>>> {
        let Some(prefix) = self.pending.get(..4) else {
            return Ok(None);
        };
        let body_len = u32::from_le_bytes(prefix.try_into().expect("four-byte prefix")) as usize;
        anyhow::ensure!(
            body_len <= 4 * 1024 * 1024,
            "FlatBuffer frame too large: {body_len}"
        );
        if self.pending.len() < 4 + body_len {
            return Ok(None);
        }
        Ok(Some(self.pending.drain(..4 + body_len).collect()))
    }

    /// Next size-prefixed game frame, or `None` once `deadline` passes.
    /// Control frames are skipped; a text frame violates the no-JSON contract.
    async fn next_frame(&mut self, deadline: Instant) -> Result<Option<Vec<u8>>> {
        loop {
            if let Some(frame) = self.take_buffered_frame()? {
                return Ok(Some(frame));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let Ok(next) = tokio::time::timeout(remaining, self.inbound.recv()).await else {
                return Ok(None);
            };
            match next.ok_or_else(|| anyhow!("production WebSocket closed"))?? {
                Message::Binary(bytes) => {
                    let received = self
                        .link
                        .receive(&bytes)
                        .map_err(|error| anyhow!("engine link: {error:?}"))?;
                    for item in received {
                        match item {
                            engine_wire::link::Received::Game(game) => {
                                self.pending.extend_from_slice(&game)
                            }
                            engine_wire::link::Received::Reply(reply) => self
                                .sink
                                .send(Message::Binary(reply.into()))
                                .await
                                .context("answer the engine ping")?,
                        }
                    }
                }
                Message::Text(_) => {
                    return Err(anyhow!("production WebSocket emitted a text frame"))
                }
                Message::Close(frame) => {
                    return Err(anyhow!("production WebSocket closed: {frame:?}"))
                }
                _ => {}
            }
        }
    }

    pub async fn receive(&mut self) -> Result<S2cMsg> {
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for production server message"));
            };
            if is_world_snapshot_frame(&frame) {
                continue;
            }
            return decode_s2c(&frame);
        }
    }

    /// The next frame `decode` understands (a status frame outside
    /// `S2cMsg`), skipping every other frame.
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_frame<T>(&mut self, decode: fn(&[u8]) -> Option<T>) -> Result<T> {
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for a status frame"));
            };
            if let Some(status) = decode(&frame) {
                return Ok(status);
            }
        }
    }

    /// The self-presence (`SnapChar.online_client`) of the next
    /// `S2cWorldSnapshot` baseline, skipping every other frame.
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_snapshot_online_client(&mut self) -> Result<u8> {
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for a world snapshot"));
            };
            let wrapper = flatbuffers::size_prefixed_root::<
                xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper,
            >(&frame)?;
            if let Some(snapshot) = wrapper.msg_as_s2c_world_snapshot() {
                let character = snapshot.char().context("snapshot without character")?;
                return Ok(character.online_client().0);
            }
        }
    }

    /// The self-presence and the portal-marker destinations (`SnapPortal`)
    /// of the next `S2cWorldSnapshot` baseline, skipping every other frame.
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_snapshot_presence_and_portals(&mut self) -> Result<(u8, Vec<String>)> {
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for a world snapshot"));
            };
            let wrapper = flatbuffers::size_prefixed_root::<
                xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper,
            >(&frame)?;
            if let Some(snapshot) = wrapper.msg_as_s2c_world_snapshot() {
                let character = snapshot.char().context("snapshot without character")?;
                let portals = snapshot
                    .portals()
                    .map(|portals| {
                        portals
                            .iter()
                            .map(|portal| portal.to().unwrap_or("").to_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                return Ok((character.online_client().0, portals));
            }
        }
    }

    /// The waypoints of the correlated in-band path reply `request_id`
    /// (`S2cPathResponse` is a resource frame outside `S2cMsg`), skipping
    /// every other frame; `None` for a `S2cResourceError`.
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_path_reply(&mut self, request_id: u64) -> Result<Option<Vec<(i32, i32)>>> {
        use xlqy3_shared::proto::wrapper::xlqy3::proto as p;
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for path reply {request_id}"));
            };
            let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)?;
            if let Some(path) = wrapper.msg_as_s2c_path_response() {
                if path.request_id() == request_id {
                    let points = path
                        .waypoints()
                        .map(|points| points.iter().map(|point| (point.x(), point.y())).collect())
                        .unwrap_or_default();
                    return Ok(Some(points));
                }
            }
            if let Some(error) = wrapper.msg_as_s2c_resource_error() {
                if error.request_id() == request_id {
                    return Ok(None);
                }
            }
        }
    }

    /// The next raw size-prefixed frame `predicate` accepts (for frames
    /// outside `S2cMsg`, e.g. 日志 pages), skipping every other frame.
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_frame_until(
        &mut self,
        mut predicate: impl FnMut(&[u8]) -> bool,
    ) -> Result<Vec<u8>> {
        let deadline = Instant::now() + MESSAGE_TIMEOUT;
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!("timed out waiting for a matching raw frame"));
            };
            if predicate(&frame) {
                return Ok(frame);
            }
        }
    }

    /// Every raw size-prefixed frame that arrives within `window`, with its
    /// arrival time (login payload measurement).
    #[cfg(feature = "test-world-harness")]
    pub async fn receive_raw_frames_for(
        &mut self,
        window: Duration,
    ) -> Result<Vec<(Instant, Vec<u8>)>> {
        let deadline = Instant::now() + window;
        let mut frames = Vec::new();
        while let Some(frame) = self.next_frame(deadline).await? {
            frames.push((Instant::now(), frame));
        }
        Ok(frames)
    }

    pub async fn receive_until(
        &mut self,
        mut predicate: impl FnMut(&S2cMsg) -> bool,
    ) -> Result<S2cMsg> {
        self.receive_until_with_timeout(MESSAGE_TIMEOUT, &mut predicate)
            .await
    }

    pub async fn receive_until_with_timeout(
        &mut self,
        timeout: Duration,
        mut predicate: impl FnMut(&S2cMsg) -> bool,
    ) -> Result<S2cMsg> {
        let deadline = Instant::now() + timeout;
        let mut observed = Vec::new();
        loop {
            let Some(frame) = self.next_frame(deadline).await? else {
                return Err(anyhow!(
                    "timed out waiting for matching production message; observed {observed:?}"
                ));
            };
            if is_world_snapshot_frame(&frame) {
                continue;
            }
            let message = decode_s2c(&frame)?;
            if predicate(&message) {
                return Ok(message);
            }
            if observed.len() == 12 {
                observed.remove(0);
            }
            observed.push(format!("{message:?}"));
        }
    }
}

/// `value` percent-encoded for a URL query.
#[cfg(feature = "test-world-harness")]
fn query_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
