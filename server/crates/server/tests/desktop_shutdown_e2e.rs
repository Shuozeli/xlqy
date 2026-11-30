//! Opt-in desktop-local persistence and resource proofs. Redis tests use an
//! isolated DB15 namespace; SQLite uses one unique temporary file. Set
//! `XLQY_E2E_BIND_IP` to this machine's Tailscale IPv4 address.

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use redis::Commands;
#[cfg(unix)]
use std::os::unix::{
    ffi::OsStrExt,
    fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
};
use std::{
    fs,
    io::Write,
    net::{IpAddr, SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[cfg(unix)]
use tokio::net::UnixStream;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use xlqy3_shared::{
    encode::{decode_s2c, encode_c2s, is_world_snapshot_frame},
    models::{C2sMsg, S2cMsg},
    proto::wrapper::xlqy3::proto as p,
};

const REDIS_DB15_URL: &str = "redis://127.0.0.1:6379/15";
const READY_TIMEOUT: Duration = Duration::from_secs(90);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(45);
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
/// Readiness probe: the plain index page (the server serves no assets).
const READY_PATH: &str = "/";

type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

struct IsolatedServer {
    prefix: String,
    bind_ip: IpAddr,
    child: Option<Child>,
}

impl IsolatedServer {
    fn new(bind_ip: IpAddr) -> Result<Self> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let prefix = format!("xlqy-desktop-shutdown-e2e-{}-{unique}", std::process::id());
        let scope = Self {
            prefix,
            bind_ip,
            child: None,
        };
        if !scope.keys()?.is_empty() {
            bail!("isolated DB15 namespace unexpectedly already exists");
        }
        Ok(scope)
    }

    fn storage_url(&self) -> String {
        format!("{REDIS_DB15_URL}#{}", self.prefix)
    }

    fn keys(&self) -> Result<Vec<String>> {
        let mut conn = redis::Client::open(REDIS_DB15_URL)?.get_connection()?;
        let keys = conn
            .scan_match::<_, String>(format!("{}:*", self.prefix))?
            .collect();
        Ok(keys)
    }

    fn character_revision(&self, account: &str, name: &str) -> Result<i64> {
        let mut conn = redis::Client::open(REDIS_DB15_URL)?.get_connection()?;
        let key = format!("{}:char:{account}:{name}", self.prefix);
        conn.hget::<_, _, Option<i64>>(&key, "revision")?
            .with_context(|| format!("missing saved character revision at {key}"))
    }

    fn cleanup(&self) -> Result<usize> {
        let keys = self.keys()?;
        let mut conn = redis::Client::open(REDIS_DB15_URL)?.get_connection()?;
        for key in &keys {
            anyhow::ensure!(
                key.starts_with(&format!("{}:", self.prefix)),
                "refusing to delete a key outside the isolated namespace"
            );
            let deleted: usize = conn.del(key)?;
            anyhow::ensure!(deleted == 1, "isolated key vanished before exact deletion");
        }
        anyhow::ensure!(
            self.keys()?.is_empty(),
            "isolated namespace remains after cleanup"
        );
        Ok(keys.len())
    }

    fn spawn(&mut self, port: u16) -> Result<()> {
        anyhow::ensure!(self.child.is_none(), "previous server is still owned");
        let game_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let child = Command::new(env!("CARGO_BIN_EXE_server"))
            .arg("--desktop-local")
            .arg("--data")
            .arg(game_root.join("data"))
            .arg("--ws-plain-bind")
            .arg(SocketAddr::new(self.bind_ip, port).to_string())
            .arg("--redis-url")
            .arg(self.storage_url())
            .env("RUST_LOG", "error")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .context("start isolated desktop-local server")?;
        self.child = Some(child);
        Ok(())
    }

    async fn wait_ready(&mut self, port: u16) -> Result<()> {
        let deadline = Instant::now() + READY_TIMEOUT;
        let addr = SocketAddr::new(self.bind_ip, port);
        loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait()? {
                bail!("desktop-local server exited before map readiness: {status}");
            }
            if server_is_ready(addr).await {
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("desktop-local map did not become ready within 90 seconds");
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    async fn shutdown_and_wait(&mut self, port: u16) -> Result<()> {
        let child = self.child.as_mut().context("server was not started")?;
        child
            .stdin
            .take()
            .context("server shutdown pipe missing")?
            .write_all(b"shutdown\n")?;
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        loop {
            if let Some(status) = child.try_wait()? {
                anyhow::ensure!(
                    status.success(),
                    "server denied save acknowledgement: {status}"
                );
                self.child.take();
                anyhow::ensure!(
                    TcpStream::connect(SocketAddr::new(self.bind_ip, port))
                        .await
                        .is_err(),
                    "desktop-local port remains open after acknowledged shutdown"
                );
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("server did not acknowledge durable save within 45 seconds");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl Drop for IsolatedServer {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Err(error) = self.cleanup() {
            eprintln!("isolated DB15 namespace cleanup failed: {error:#}");
        }
    }
}

struct LocalSqliteServer {
    directory: PathBuf,
    database: PathBuf,
    bind_ip: IpAddr,
    child: Option<Child>,
}

impl LocalSqliteServer {
    fn new(bind_ip: IpAddr) -> Result<Self> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "xlqy-desktop-sqlite-e2e-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).context("create unique local SQLite test directory")?;
        let database = directory.join("save.sqlite3");
        Ok(Self {
            directory,
            database,
            bind_ip,
            child: None,
        })
    }

    fn storage_url(&self) -> String {
        format!("sqlite:{}", self.database.display())
    }

    fn character_revision(&self, account: &str, name: &str) -> Result<i64> {
        let connection = rusqlite::Connection::open_with_flags(
            &self.database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        connection
            .query_row(
                "SELECT revision FROM characters WHERE account = ?1 AND name = ?2",
                rusqlite::params![account, name],
                |row| row.get(0),
            )
            .context("read saved SQLite character revision")
    }

    #[cfg(unix)]
    fn assert_private_file_mode(&self) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let mode = fs::metadata(&self.database)?.permissions().mode() & 0o777;
        anyhow::ensure!(mode == 0o600, "SQLite save mode was {mode:o}, not 600");
        Ok(())
    }

    #[cfg(not(unix))]
    fn assert_private_file_mode(&self) -> Result<()> {
        anyhow::ensure!(self.database.is_file(), "SQLite save file is absent");
        Ok(())
    }

    fn cleanup(&self) -> Result<usize> {
        anyhow::ensure!(
            self.directory.file_name().is_some_and(|name| name
                .to_string_lossy()
                .starts_with("xlqy-desktop-sqlite-e2e-")),
            "refusing to clean an unexpected test directory"
        );
        let mut removed = 0;
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let file = self.directory.join(format!("save.sqlite3{suffix}"));
            if file.is_file() {
                fs::remove_file(&file)?;
                removed += 1;
            }
        }
        fs::remove_dir(&self.directory)
            .context("test directory contains unexpected files; left intact for inspection")?;
        Ok(removed)
    }

    fn spawn(&mut self, port: u16) -> Result<()> {
        anyhow::ensure!(self.child.is_none(), "previous server is still owned");
        let game_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let child = Command::new(env!("CARGO_BIN_EXE_server"))
            .arg("--desktop-local")
            .arg("--data")
            .arg(game_root.join("data"))
            .arg("--ws-plain-bind")
            .arg(SocketAddr::new(self.bind_ip, port).to_string())
            .arg("--redis-url")
            .arg(self.storage_url())
            .env("RUST_LOG", "error")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .context("start SQLite-backed desktop-local server")?;
        self.child = Some(child);
        Ok(())
    }

    async fn wait_ready(&mut self, port: u16) -> Result<()> {
        let deadline = Instant::now() + READY_TIMEOUT;
        let addr = SocketAddr::new(self.bind_ip, port);
        loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait()? {
                bail!("SQLite-backed server exited before map readiness: {status}");
            }
            if server_is_ready(addr).await {
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("SQLite-backed map did not become ready within 90 seconds");
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    async fn shutdown_and_wait(&mut self, port: u16) -> Result<()> {
        let child = self
            .child
            .as_mut()
            .context("SQLite server was not started")?;
        child
            .stdin
            .take()
            .context("SQLite server shutdown pipe missing")?
            .write_all(b"shutdown\n")?;
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        loop {
            if let Some(status) = child.try_wait()? {
                anyhow::ensure!(
                    status.success(),
                    "SQLite server denied save acknowledgement: {status}"
                );
                self.child.take();
                anyhow::ensure!(
                    TcpStream::connect(SocketAddr::new(self.bind_ip, port))
                        .await
                        .is_err(),
                    "SQLite server port remains open after acknowledged shutdown"
                );
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("SQLite server did not acknowledge durable save within 45 seconds");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl Drop for LocalSqliteServer {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if self.directory.exists() {
            if let Err(error) = self.cleanup() {
                eprintln!("isolated SQLite save cleanup failed: {error:#}");
            }
        }
    }
}

#[cfg(unix)]
struct PrivateUnixServer {
    directory: PathBuf,
    socket: PathBuf,
    database: PathBuf,
    child: Option<Child>,
}

#[cfg(unix)]
impl PrivateUnixServer {
    fn new() -> Result<Self> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let directory =
            std::env::temp_dir().join(format!("xq-uds-{:x}-{unique:x}", std::process::id()));
        let socket = directory.join("game.sock");
        anyhow::ensure!(
            socket.as_os_str().as_bytes().len() < 100,
            "temporary path is too long for Unix socket"
        );
        fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let database = directory.join("save.sqlite3");
        Ok(Self {
            directory,
            socket,
            database,
            child: None,
        })
    }

    fn spawn(&mut self) -> Result<()> {
        anyhow::ensure!(self.child.is_none(), "previous Unix server is still owned");
        let game_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        self.child = Some(
            Command::new(env!("CARGO_BIN_EXE_server"))
                .arg("--desktop-local")
                .arg("--data")
                .arg(game_root.join("data"))
                .arg("--ws-unix-socket")
                .arg(&self.socket)
                .arg("--redis-url")
                .arg(format!("sqlite:{}", self.database.display()))
                .env("RUST_LOG", "error")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .context("start private Unix desktop server")?,
        );
        Ok(())
    }

    async fn wait_ready(&mut self) -> Result<()> {
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait()? {
                bail!("private Unix server exited before map readiness: {status}");
            }
            if server_is_ready_unix(&self.socket).await {
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("private Unix map did not become ready within 90 seconds");
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    async fn shutdown_and_wait(&mut self) -> Result<()> {
        let child = self
            .child
            .as_mut()
            .context("private Unix server not started")?;
        child
            .stdin
            .take()
            .context("private Unix shutdown pipe missing")?
            .write_all(b"shutdown\n")?;
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        loop {
            if let Some(status) = child.try_wait()? {
                anyhow::ensure!(status.success(), "private Unix save was not acknowledged");
                self.child.take();
                anyhow::ensure!(
                    UnixStream::connect(&self.socket).await.is_err(),
                    "private Unix socket is still accepting after shutdown"
                );
                anyhow::ensure!(
                    !self.socket.exists(),
                    "owned Unix socket path remains after shutdown"
                );
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("private Unix server did not acknowledge shutdown within 45 seconds");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn cleanup(&self) -> Result<usize> {
        anyhow::ensure!(
            self.directory
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("xq-uds-")),
            "refusing to clean an unexpected Unix test directory"
        );
        let mut removed = 0;
        if let Ok(metadata) = fs::symlink_metadata(&self.socket) {
            anyhow::ensure!(
                metadata.file_type().is_socket(),
                "unexpected socket file type"
            );
            fs::remove_file(&self.socket)?;
            removed += 1;
        }
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let file = self.directory.join(format!("save.sqlite3{suffix}"));
            if file.is_file() {
                fs::remove_file(&file)?;
                removed += 1;
            }
        }
        fs::remove_dir(&self.directory)
            .context("Unix test directory contains unexpected files; left intact")?;
        Ok(removed)
    }
}

#[cfg(unix)]
impl Drop for PrivateUnixServer {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if self.directory.exists() {
            if let Err(error) = self.cleanup() {
                eprintln!("private Unix test cleanup failed: {error:#}");
            }
        }
    }
}

async fn server_is_ready(addr: SocketAddr) -> bool {
    let attempt = async {
        let mut stream = TcpStream::connect(addr).await?;
        stream
            .write_all(
                format!("GET {READY_PATH} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await?;
        let mut bytes = Vec::with_capacity(1024);
        while bytes.len() < 8192 && !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
            let mut chunk = [0_u8; 1024];
            let count = stream.read(&mut chunk).await?;
            if count == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..count]);
        }
        let headers = String::from_utf8_lossy(&bytes);
        Ok::<_, std::io::Error>(headers.starts_with("HTTP/1.1 200 "))
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(2), attempt).await,
        Ok(Ok(true))
    )
}

#[cfg(unix)]
async fn server_is_ready_unix(path: &std::path::Path) -> bool {
    let attempt = async {
        let mut stream = UnixStream::connect(path).await?;
        stream
            .write_all(
                format!(
                    "GET {READY_PATH} HTTP/1.1\r\nHost: xlqy-private-socket\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await?;
        let mut bytes = Vec::with_capacity(1024);
        while bytes.len() < 8192 && !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
            let mut chunk = [0_u8; 1024];
            let count = stream.read(&mut chunk).await?;
            if count == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..count]);
        }
        let headers = String::from_utf8_lossy(&bytes);
        Ok::<_, std::io::Error>(headers.starts_with("HTTP/1.1 200 "))
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(2), attempt).await,
        Ok(Ok(true))
    )
}

async fn send(ws: &mut WsStream, message: C2sMsg) -> Result<()> {
    ws.send(Message::Binary(encode_c2s(&message).into()))
        .await?;
    Ok(())
}

async fn receive_until(ws: &mut WsStream, wanted: impl Fn(&S2cMsg) -> bool) -> Result<S2cMsg> {
    tokio::time::timeout(FRAME_TIMEOUT, async {
        let mut pending = Vec::new();
        loop {
            let frame = ws.next().await.context("game WebSocket closed")??;
            match frame {
                Message::Binary(chunk) => {
                    pending.extend_from_slice(&chunk);
                    while let Some(bytes) = take_split_frame(&mut pending) {
                        if is_world_snapshot_frame(&bytes) {
                            continue;
                        }
                        let message = decode_s2c(&bytes)?;
                        if wanted(&message) {
                            return Ok(message);
                        }
                    }
                }
                Message::Text(_) => bail!("game emitted a forbidden JSON/text network frame"),
                Message::Close(_) => bail!("game WebSocket closed before required event"),
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| anyhow!("timed out waiting for a typed game event"))?
}

async fn receive_resource(ws: &mut WsStream) -> Result<Vec<u8>> {
    tokio::time::timeout(FRAME_TIMEOUT, async {
        let mut pending = Vec::new();
        loop {
            let frame = ws.next().await.context("game WebSocket closed")??;
            match frame {
                Message::Binary(chunk) => {
                    pending.extend_from_slice(&chunk);
                    while let Some(bytes) = take_split_frame(&mut pending) {
                        if is_world_snapshot_frame(&bytes) {
                            continue;
                        }
                        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)?;
                        if matches!(
                            wrapper.msg_type(),
                            p::AnyS2c::S2cMapResource
                                | p::AnyS2c::S2cPathResponse
                                | p::AnyS2c::S2cResourceError
                        ) {
                            return Ok(bytes);
                        }
                    }
                }
                Message::Text(_) => bail!("game emitted a forbidden JSON/text network frame"),
                Message::Close(_) => bail!("game WebSocket closed before resource response"),
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| anyhow!("timed out waiting for a typed resource response"))?
}

async fn move_to_nearby(ws: &mut WsStream, start_x: u16, start_y: u16) -> Result<(u16, u16)> {
    let speed = match receive_until(ws, |msg| matches!(msg, S2cMsg::StateUpdate { .. })).await? {
        S2cMsg::StateUpdate { speed, .. } => speed,
        _ => unreachable!(),
    };
    anyhow::ensure!(speed > 0, "starter character has no movement speed");
    send(
        ws,
        C2sMsg::Run {
            x: start_x,
            y: start_y,
            dest_x: start_x.saturating_add(32),
            dest_y: start_y,
            speed,
        },
    )
    .await?;
    for offset in [1_i32, -1, 2, -2, 4, -4, 8, -8, 16, -16, 32, -32] {
        let candidate_x = i32::from(start_x)
            .saturating_add(offset)
            .clamp(0, i32::from(u16::MAX)) as u16;
        if candidate_x == start_x {
            continue;
        }
        send(
            ws,
            C2sMsg::Move {
                dest_x: candidate_x,
                dest_y: start_y,
            },
        )
        .await?;
        if let S2cMsg::MoveResult {
            x,
            y,
            accepted: true,
        } = receive_until(ws, |msg| matches!(msg, S2cMsg::MoveResult { .. })).await?
        {
            if (x, y) != (start_x, start_y) {
                return Ok((x, y));
            }
        }
    }
    bail!("no nearby movement checkpoint was accepted")
}

fn reserve_port(bind_ip: IpAddr) -> Result<u16> {
    let listener = TcpListener::bind(SocketAddr::new(bind_ip, 0))?;
    Ok(listener.local_addr()?.port())
}

#[tokio::test]
#[ignore = "requires local Redis DB15 and XLQY_E2E_BIND_IP"]
async fn authenticated_game_transport_refuses_maps_and_serves_bounded_typed_paths() -> Result<()> {
    // Arrange: admit a real character to the authoritative current map on a
    // unique Redis namespace. Resource replies share the binary game WS.
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("set XLQY_E2E_BIND_IP to the Mac's Tailscale IPv4")?
        .parse()?;
    anyhow::ensure!(
        !bind_ip.is_loopback(),
        "bind must use the Tailscale interface"
    );
    let mut server = IsolatedServer::new(bind_ip)?;
    let account = format!("resource-e2e-{}", std::process::id());
    let character = format!("资源{:05}", std::process::id() % 100_000);
    let port = reserve_port(bind_ip)?;
    server.spawn(port)?;
    server.wait_ready(port).await?;
    let (mut ws, _) = connect_async(format!("ws://{bind_ip}:{port}/ws")).await?;
    send(
        &mut ws,
        C2sMsg::Login {
            account,
            password: "isolated-resource-e2e-password".into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
    )
    .await?;
    receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await?;
    send(
        &mut ws,
        C2sMsg::CreateChar {
            name: character,
            gender: 0,
            portrait: 0,
            profession: 0,
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| {
        matches!(msg, S2cMsg::CreateCharResult { .. })
    })
    .await?
    {
        S2cMsg::CreateCharResult { ok: true, .. } => {}
        other => bail!("resource test character creation failed: {other:?}"),
    }
    let (current_map, x, y) =
        match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
            S2cMsg::EnterMap { map_id, x, y, .. } => (map_id, x, y),
            _ => unreachable!(),
        };

    // Act: request the current map three times (maps are client-local
    // package resources since db643371b; the server never serves them),
    // query a correlated source path, then request a foreign map.
    for request_id in [101, 102, 103] {
        send(
            &mut ws,
            C2sMsg::MapRequest {
                request_id,
                map: current_map.clone(),
            },
        )
        .await?;
    }
    let first_map = receive_resource(&mut ws).await?;
    let second_map = receive_resource(&mut ws).await?;
    let limited_map = receive_resource(&mut ws).await?;

    let mut path_result = None;
    for (index, offset) in [32_i32, -32, 64, -64, 96, -96].into_iter().enumerate() {
        let end_x = i32::from(x)
            .saturating_add(offset)
            .clamp(0, i32::from(u16::MAX)) as u16;
        if end_x == x {
            continue;
        }
        let request_id = 200 + index as u64;
        send(
            &mut ws,
            C2sMsg::PathRequest {
                request_id,
                map: current_map.clone(),
                start_x: x,
                start_y: y,
                end_x,
                end_y: y,
                mounted: false,
                strict_source: false,
            },
        )
        .await?;
        let bytes = receive_resource(&mut ws).await?;
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)?;
        match wrapper.msg_type() {
            p::AnyS2c::S2cPathResponse => {
                let response = wrapper.msg_as_s2c_path_response().context("path payload")?;
                anyhow::ensure!(response.request_id() == request_id, "path ID mismatch");
                anyhow::ensure!(
                    response.map() == Some(current_map.as_str()),
                    "path map mismatch"
                );
                anyhow::ensure!(
                    response
                        .request_end()
                        .is_some_and(|end| end.x() == i32::from(end_x)),
                    "path request end mismatch"
                );
                anyhow::ensure!(
                    response
                        .waypoints()
                        .is_some_and(|points| !points.is_empty()),
                    "path returned no source waypoints"
                );
                path_result = Some(request_id);
                break;
            }
            p::AnyS2c::S2cResourceError => {
                let error = wrapper
                    .msg_as_s2c_resource_error()
                    .context("path error payload")?;
                anyhow::ensure!(error.request_id() == request_id, "path error ID mismatch");
                anyhow::ensure!(
                    error.kind() == p::ResourceErrorKind::NoPath,
                    "unexpected path error"
                );
            }
            other => bail!("unexpected path resource kind: {other:?}"),
        }
    }
    // This query exercises authorization rather than the previous map quota.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    send(
        &mut ws,
        C2sMsg::MapRequest {
            request_id: 104,
            map: format!("{current_map}-foreign"),
        },
    )
    .await?;
    let denied_map = receive_resource(&mut ws).await?;

    // Assert: every map request gets a typed, correlated MapUnavailable
    // refusal (current or foreign map alike), and the path identifies the
    // exact request.
    for (request_id, bytes) in [
        (101, &first_map),
        (102, &second_map),
        (103, &limited_map),
        (104, &denied_map),
    ] {
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)?;
        let refusal = wrapper
            .msg_as_s2c_resource_error()
            .context("map reply is not a typed resource error")?;
        anyhow::ensure!(
            refusal.request_id() == request_id,
            "wrong map refusal request ID"
        );
        anyhow::ensure!(
            refusal.kind() == p::ResourceErrorKind::MapUnavailable,
            "server served or misclassified a map request"
        );
    }
    anyhow::ensure!(
        path_result.is_some(),
        "no reachable authoritative path was returned"
    );

    send(&mut ws, C2sMsg::Quit).await?;
    drop(ws);
    server.shutdown_and_wait(port).await?;
    let removed = server.cleanup()?;
    eprintln!("authenticated resource E2E passed; cleaned {removed} exact DB15 keys");
    Ok(())
}

#[tokio::test]
#[ignore = "requires local Redis DB15 and XLQY_E2E_BIND_IP"]
async fn desktop_local_disconnect_save_survives_graceful_shutdown_and_restart() -> Result<()> {
    // Arrange: only this unique DB15 prefix is writable; no browser or GUI is
    // involved. The same authoritative binary is restarted for the read-back.
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("set XLQY_E2E_BIND_IP to the Mac's Tailscale IPv4")?
        .parse()?;
    anyhow::ensure!(
        !bind_ip.is_loopback(),
        "bind must use the Tailscale interface"
    );
    let mut server = IsolatedServer::new(bind_ip)?;
    let account = format!("solo-e2e-{}", std::process::id());
    let character = format!("单机{:05}", std::process::id() % 100_000);
    let port = reserve_port(bind_ip)?;
    server.spawn(port)?;
    server.wait_ready(port).await?;

    // Act: create and admit a real character over binary FlatBuffers WS, then
    // close it while the child is asked to perform its durable shutdown.
    let (mut ws, _) = connect_async(format!("ws://{bind_ip}:{port}/ws")).await?;
    send(
        &mut ws,
        C2sMsg::Login {
            account: account.clone(),
            password: "isolated-desktop-e2e-password".into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await? {
        S2cMsg::LoginOk { chars } => anyhow::ensure!(chars.is_empty(), "account was not new"),
        _ => unreachable!(),
    }
    send(
        &mut ws,
        C2sMsg::CreateChar {
            name: character.clone(),
            gender: 0,
            portrait: 0,
            profession: 0,
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| {
        matches!(msg, S2cMsg::CreateCharResult { .. })
    })
    .await?
    {
        S2cMsg::CreateCharResult {
            ok: true,
            character: Some(created),
            ..
        } => anyhow::ensure!(created.name == character, "created a different character"),
        other => bail!("character creation failed: {other:?}"),
    }
    let (start_x, start_y) =
        match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
            S2cMsg::EnterMap { x, y, .. } => (x, y),
            _ => unreachable!(),
        };
    let (moved_x, moved_y) = move_to_nearby(&mut ws, start_x, start_y).await?;
    let revision_before_disconnect = server.character_revision(&account, &character)?;
    send(&mut ws, C2sMsg::Quit).await?;
    drop(ws);
    server.shutdown_and_wait(port).await?;
    let revision_after_disconnect = server.character_revision(&account, &character)?;

    // Assert: exit 0 followed a *new* durable disconnect save, and the next
    // server process can list and select that character from the same store.
    anyhow::ensure!(
        revision_after_disconnect > revision_before_disconnect,
        "disconnect did not advance durable character revision"
    );
    server.spawn(port)?;
    server.wait_ready(port).await?;
    let (mut ws, _) = connect_async(format!("ws://{bind_ip}:{port}/ws")).await?;
    send(
        &mut ws,
        C2sMsg::Login {
            account: account.clone(),
            password: "isolated-desktop-e2e-password".into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await? {
        S2cMsg::LoginOk { chars } => anyhow::ensure!(
            chars.iter().any(|entry| entry.name == character),
            "saved character absent from restart lobby"
        ),
        _ => unreachable!(),
    }
    send(
        &mut ws,
        C2sMsg::SelectChar {
            name: character.clone(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
        S2cMsg::EnterMap { x, y, .. } => anyhow::ensure!(
            (x, y) == (moved_x, moved_y),
            "restart recovered ({x}, {y}) instead of saved ({moved_x}, {moved_y})"
        ),
        _ => unreachable!(),
    }
    send(&mut ws, C2sMsg::Quit).await?;
    drop(ws);
    server.shutdown_and_wait(port).await?;
    anyhow::ensure!(
        server.character_revision(&account, &character)? > revision_after_disconnect,
        "restart session did not save on disconnect"
    );
    let removed = server.cleanup()?;
    eprintln!("desktop-local persistence E2E passed; cleaned {removed} exact DB15 keys");
    Ok(())
}

#[tokio::test]
#[ignore = "requires XLQY_E2E_BIND_IP; uses one unique temporary SQLite file"]
async fn desktop_local_sqlite_save_survives_shutdown_and_restart_without_redis() -> Result<()> {
    // Arrange: the only persistent state is a unique SQLite file under a
    // temporary directory. No Redis connection is created by this test.
    let bind_ip: IpAddr = std::env::var("XLQY_E2E_BIND_IP")
        .context("set XLQY_E2E_BIND_IP to the Mac's Tailscale IPv4")?
        .parse()?;
    anyhow::ensure!(
        !bind_ip.is_loopback(),
        "bind must use the Tailscale interface"
    );
    let mut server = LocalSqliteServer::new(bind_ip)?;
    let account = format!("sqlite-solo-e2e-{}", std::process::id());
    let character = format!("本地{:05}", std::process::id() % 100_000);
    let password = "isolated-sqlite-e2e-password";
    let port = reserve_port(bind_ip)?;
    server.spawn(port)?;
    server.wait_ready(port).await?;

    // Act: create and move a real character over the typed game transport,
    // then require an exit-0 save acknowledgement before restarting.
    let (mut ws, _) = connect_async(format!("ws://{bind_ip}:{port}/ws")).await?;
    send(
        &mut ws,
        C2sMsg::Login {
            account: account.clone(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await? {
        S2cMsg::LoginOk { chars } => anyhow::ensure!(chars.is_empty(), "account was not new"),
        _ => unreachable!(),
    }
    send(
        &mut ws,
        C2sMsg::CreateChar {
            name: character.clone(),
            gender: 0,
            portrait: 0,
            profession: 0,
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| {
        matches!(msg, S2cMsg::CreateCharResult { .. })
    })
    .await?
    {
        S2cMsg::CreateCharResult {
            ok: true,
            character: Some(created),
            ..
        } => anyhow::ensure!(created.name == character, "created a different character"),
        other => bail!("SQLite character creation failed: {other:?}"),
    }
    let (start_x, start_y) =
        match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
            S2cMsg::EnterMap { x, y, .. } => (x, y),
            _ => unreachable!(),
        };
    let (moved_x, moved_y) = move_to_nearby(&mut ws, start_x, start_y).await?;
    let revision_before_disconnect = server.character_revision(&account, &character)?;
    send(&mut ws, C2sMsg::Quit).await?;
    drop(ws);
    server.shutdown_and_wait(port).await?;
    let revision_after_disconnect = server.character_revision(&account, &character)?;

    // Assert: a durable disconnect save, private file permissions, and a
    // second process restoring the exact authoritative position from SQLite.
    anyhow::ensure!(
        revision_after_disconnect > revision_before_disconnect,
        "SQLite disconnect did not advance durable character revision"
    );
    server.assert_private_file_mode()?;
    server.spawn(port)?;
    server.wait_ready(port).await?;
    let (mut ws, _) = connect_async(format!("ws://{bind_ip}:{port}/ws")).await?;
    send(
        &mut ws,
        C2sMsg::Login {
            account: account.clone(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::LoginOk { .. })).await? {
        S2cMsg::LoginOk { chars } => anyhow::ensure!(
            chars.iter().any(|entry| entry.name == character),
            "SQLite character absent from restart lobby"
        ),
        _ => unreachable!(),
    }
    send(
        &mut ws,
        C2sMsg::SelectChar {
            name: character.clone(),
        },
    )
    .await?;
    match receive_until(&mut ws, |msg| matches!(msg, S2cMsg::EnterMap { .. })).await? {
        S2cMsg::EnterMap { x, y, .. } => anyhow::ensure!(
            (x, y) == (moved_x, moved_y),
            "SQLite restart recovered ({x}, {y}) instead of saved ({moved_x}, {moved_y})"
        ),
        _ => unreachable!(),
    }
    send(&mut ws, C2sMsg::Quit).await?;
    drop(ws);
    server.shutdown_and_wait(port).await?;
    anyhow::ensure!(
        server.character_revision(&account, &character)? > revision_after_disconnect,
        "SQLite restart session did not save on disconnect"
    );
    let removed = server.cleanup()?;
    eprintln!("desktop-local SQLite persistence E2E passed; cleaned {removed} exact files");
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "private Unix transport smoke; creates one unique temporary SQLite file"]
async fn desktop_private_unix_socket_serves_typed_map_and_binary_game_websocket() -> Result<()> {
    // Arrange: no IP address, TCP port, Redis service, or browser is involved.
    let mut server = PrivateUnixServer::new()?;
    let directory_mode = fs::metadata(&server.directory)?.permissions().mode() & 0o777;
    server.spawn()?;
    server.wait_ready().await?;
    let socket_mode = fs::metadata(&server.socket)?.permissions().mode() & 0o777;

    // Act: perform a real WebSocket upgrade over the private Unix stream,
    // receive a typed login response, then require acknowledged shutdown.
    let stream = UnixStream::connect(&server.socket).await?;
    let (mut ws, _) =
        tokio_tungstenite::client_async("ws://xlqy-private-socket/ws", stream).await?;
    ws.send(Message::Binary(
        encode_c2s(&C2sMsg::Login {
            account: format!("unix-smoke-{}", std::process::id()),
            password: "unix-smoke-password".into(),
            version: 1,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .into(),
    ))
    .await?;
    let login = tokio::time::timeout(FRAME_TIMEOUT, async {
        let mut pending = Vec::new();
        'frames: loop {
            let frame = ws.next().await.context("Unix WebSocket closed")??;
            match frame {
                Message::Binary(chunk) => {
                    pending.extend_from_slice(&chunk);
                    while let Some(bytes) = take_split_frame(&mut pending) {
                        if is_world_snapshot_frame(&bytes) {
                            continue;
                        }
                        let message = decode_s2c(&bytes)?;
                        if matches!(message, S2cMsg::LoginOk { .. }) {
                            break 'frames Ok::<_, anyhow::Error>(message);
                        }
                    }
                }
                Message::Text(_) => bail!("Unix game socket emitted JSON/text"),
                Message::Close(_) => bail!("Unix game socket closed before typed login"),
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| anyhow!("typed Unix login timed out"))??;
    ws.send(Message::Binary(encode_c2s(&C2sMsg::Quit).into()))
        .await?;
    drop(ws);
    server.shutdown_and_wait().await?;

    // Assert: the private socket was 0600, mapped the same typed router, and
    // vanished after exit 0. SQLite state was local and exact-file cleanup.
    anyhow::ensure!(
        matches!(login, S2cMsg::LoginOk { .. }),
        "login was not typed"
    );
    anyhow::ensure!(directory_mode == 0o700, "Unix parent was not private");
    anyhow::ensure!(socket_mode == 0o600, "Unix socket was not private");
    anyhow::ensure!(server.database.is_file(), "SQLite file was not created");
    let removed = server.cleanup()?;
    anyhow::ensure!(removed == 1, "unexpected Unix test cleanup count {removed}");
    eprintln!("private Unix desktop smoke passed; cleaned {removed} exact file");
    Ok(())
}

/// The server sends a frame larger than 32 KiB as several binary WebSocket
/// messages (2ef4a6f5d); split one complete size-prefixed frame off `pending`.
fn take_split_frame(pending: &mut Vec<u8>) -> Option<Vec<u8>> {
    let body_len = u32::from_le_bytes(pending.get(..4)?.try_into().ok()?) as usize;
    (pending.len() >= 4 + body_len).then(|| pending.drain(..4 + body_len).collect())
}
