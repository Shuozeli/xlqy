//! ws.rs — HTTP resource routes plus the binary-FlatBuffers `/ws` game socket.
//!
//! Served over plain `ws://` (dedicated server and desktop-local) or a private
//! Unix socket (desktop-local native client). HTTPS, when needed, is terminated
//! in front of this listener (for example Tailscale Serve); the server itself
//! no longer generates a self-signed certificate or runs a `wss://` listener.
//!
//! Each binary WebSocket message carries one encoded C2s/S2c payload.

mod latency_probe;
mod pickup_showcase;
mod resource_requests;
mod restart;
mod set_locale;
mod session_guard;
mod source_ai_step;
#[cfg(all(test, unix))]
mod loop_hooks_ws_tests;
#[cfg(all(test, unix))]
mod i18n_ws_tests;

use crate::{
    db, map_transport,
    session::state_update,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::{anyhow, Result};
use axum::{
    extract::{
        ws::{CloseFrame, WebSocket, WebSocketUpgrade},
        Path as AxumPath, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    middleware,
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex as StdMutex,
};
use tokio::sync::Notify;
use xlqy3_shared::{
    encode::{decode_c2s, encode_s2c},
    models::{EntityInteraction, PlayerState, S2cMsg},
};

// ── App state ─────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct AppState {
    pub world: SharedWorld,
    pub storage_url: String,
    web_origins: engine_net::origin::Policy,
    desktop_drain: Option<Arc<DesktopDrain>>,
}

#[derive(Default)]
struct DesktopDrain {
    state: StdMutex<DesktopDrainState>,
    idle: Notify,
}

#[derive(Default)]
struct DesktopDrainState {
    closing: bool,
    active_connections: usize,
    unsaved_session: bool,
}

impl DesktopDrain {
    fn register(self: &Arc<Self>) -> Option<Arc<DesktopConnectionGuard>> {
        let mut state = self.state.lock().unwrap();
        if state.closing {
            return None;
        }
        state.active_connections += 1;
        Some(Arc::new(DesktopConnectionGuard {
            owner: Arc::clone(self),
            admitted: AtomicBool::new(false),
            saved: AtomicBool::new(false),
        }))
    }

    fn begin_shutdown(&self) {
        let mut state = self.state.lock().unwrap();
        state.closing = true;
        if state.active_connections == 0 {
            self.idle.notify_waiters();
        }
    }

    async fn wait_for_saved_sessions(&self) -> Result<()> {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let state = self.state.lock().unwrap();
                if state.active_connections == 0 {
                    anyhow::ensure!(
                        !state.unsaved_session,
                        "desktop-local session exited without a successful durable save"
                    );
                    return Ok(());
                }
            }
            notified.await;
        }
    }

    fn finish_connection(&self, unsaved_session: bool) {
        let mut state = self.state.lock().unwrap();
        state.unsaved_session |= unsaved_session;
        state.active_connections -= 1;
        if state.active_connections == 0 {
            self.idle.notify_waiters();
        }
    }
}

struct DesktopConnectionGuard {
    owner: Arc<DesktopDrain>,
    admitted: AtomicBool,
    saved: AtomicBool,
}

impl DesktopConnectionGuard {
    fn admitted(&self) {
        self.admitted.store(true, Ordering::Release);
    }

    fn saved(&self) {
        self.saved.store(true, Ordering::Release);
    }
}

impl Drop for DesktopConnectionGuard {
    fn drop(&mut self) {
        self.owner.finish_connection(
            self.admitted.load(Ordering::Acquire) && !self.saved.load(Ordering::Acquire),
        );
    }
}

// ── Public entry point ────────────────────────────────────────────────────────

fn app(world: SharedWorld, storage_url: String, debug_simulation: bool) -> Result<Router> {
    app_with_desktop_drain(world, storage_url, debug_simulation, None)
}

/// The browser origins this deployment accepts, from `XLQY_WEB_ORIGINS`
/// (comma-separated exact origins; unset admits only non-browser clients).
fn web_origin_policy() -> anyhow::Result<engine_net::origin::Policy> {
    engine_net::origin::Policy::parse(&std::env::var("XLQY_WEB_ORIGINS").unwrap_or_default())
}

fn app_with_desktop_drain(
    world: SharedWorld,
    storage_url: String,
    debug_simulation: bool,
    desktop_drain: Option<Arc<DesktopDrain>>,
) -> Result<Router> {
    let web_origins = web_origin_policy()?;
    let mut router = Router::new()
        .route("/", get(index_handler))
        .route("/ws", get(ws_handler))
        .route("/path", get(map_path));
    if debug_simulation {
        router = router
            .route(
                "/debug/simulation/pickup/showcase",
                post(pickup_showcase::arrange),
            )
            .route("/debug/simulation/pause", post(debug_simulation_pause))
            .route("/debug/simulation/resume", post(debug_simulation_resume))
            .route("/debug/simulation/phase", get(source_ai_step::phase))
            .route(
                "/debug/simulation/source-npc-ai-step",
                post(source_ai_step::step),
            )
            .route(
                "/debug/simulation/source-npc-position",
                get(source_ai_step::position),
            )
            .route(
                "/debug/simulation/source-npc-ai-state",
                get(source_ai_step::actor_state),
            )
            .route(
                "/debug/simulation/advance/{milliseconds}",
                post(debug_simulation_advance),
            )
            .route(
                "/debug/simulation/set-unix-ms/{unix_ms}",
                post(debug_simulation_set_unix_ms),
            )
            .route(
                "/debug/simulation/resources/showcase",
                post(debug_resource_showcase),
            )
            .route(
                "/debug/simulation/resources/clear",
                post(debug_resource_showcase_clear),
            )
            .route(
                "/debug/simulation/map/restore",
                post(debug_source_map_restore),
            )
            .route(
                "/debug/simulation/combat/showcase",
                post(debug_combat_showcase),
            )
            .route(
                "/debug/simulation/combat/relocate",
                post(debug_combat_relocate),
            )
            .route(
                "/debug/simulation/dialogue/showcase",
                post(debug_dialogue_showcase),
            )
            .route("/debug/simulation/mailbox/send", post(debug_mailbox_send))
            .route("/debug/simulation/stage/clear", post(debug_stage_clear));
    }
    Ok(router
        .layer(middleware::from_fn(
            engine_net::serving::forbid_json_serving,
        ))
        .with_state(AppState {
            world,
            storage_url,
            web_origins,
            desktop_drain,
        }))
}

fn debug_control_response(result: anyhow::Result<()>) -> axum::response::Response {
    let (status, body) = match result {
        Ok(()) => (StatusCode::NO_CONTENT, String::new()),
        Err(error) => (StatusCode::CONFLICT, error.to_string()),
    };
    (status, [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], body).into_response()
}

async fn debug_simulation_pause(State(state): State<AppState>) -> impl IntoResponse {
    let clock = state.world.lock().await.simulation_clock.clone();
    debug_control_response(clock.pause())
}

async fn debug_simulation_resume(State(state): State<AppState>) -> impl IntoResponse {
    let clock = state.world.lock().await.simulation_clock.clone();
    debug_control_response(clock.resume())
}

async fn debug_simulation_advance(
    AxumPath(milliseconds): AxumPath<u64>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let clock = state.world.lock().await.simulation_clock.clone();
    debug_control_response(clock.advance(std::time::Duration::from_millis(milliseconds)))
}

async fn debug_simulation_set_unix_ms(
    AxumPath(unix_ms): AxumPath<u64>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let clock = state.world.lock().await.simulation_clock.clone();
    debug_control_response(clock.set_unix_time_ms(unix_ms))
}

#[derive(serde::Deserialize)]
struct DebugResourceShowcaseQuery {
    map: String,
    x: u16,
    y: u16,
    mode: String,
    index: usize,
    direction: Option<u8>,
    at_origin: Option<bool>,
    full: Option<bool>,
}

async fn debug_resource_showcase(
    State(state): State<AppState>,
    Query(query): Query<DebugResourceShowcaseQuery>,
) -> impl IntoResponse {
    let interaction = match query.mode.as_str() {
        "dig" => EntityInteraction::Dig,
        "gather" => EntityInteraction::Gather,
        "peel" => EntityInteraction::Item,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
                "unknown resource showcase mode",
            )
                .into_response();
        }
    };
    let result = state.world.lock().await.replace_debug_resource_showcase(
        &query.map,
        query.x,
        query.y,
        interaction,
        query.index,
        query.direction.unwrap_or(6),
        query.at_origin.unwrap_or(false),
        query.full.unwrap_or(true),
    );
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct DebugResourceShowcaseClearQuery {
    map: String,
}

async fn debug_resource_showcase_clear(
    State(state): State<AppState>,
    Query(query): Query<DebugResourceShowcaseClearQuery>,
) -> impl IntoResponse {
    let result = state
        .world
        .lock()
        .await
        .clear_debug_resource_showcase(&query.map);
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct DebugSourceMapRestoreQuery {
    map: String,
}

async fn debug_source_map_restore(
    State(state): State<AppState>,
    Query(query): Query<DebugSourceMapRestoreQuery>,
) -> impl IntoResponse {
    let result = state
        .world
        .lock()
        .await
        .restore_debug_source_map(&query.map);
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct DebugCombatShowcaseQuery {
    map: String,
    name: String,
    x: u16,
    y: u16,
    count: usize,
    reset: bool,
}

/// Build a deterministic combat-only population around one source actor.
///
/// This route is installed only for `--debug-simulation`. It retains fixed
/// NPCs (including task providers), removes unrelated enemies, and creates
/// real instances from the selected source template. Browser E2E can thereby
/// verify every required kill without random population placement or
/// unrelated route aggressors changing the result.
async fn debug_combat_showcase(
    State(state): State<AppState>,
    Query(query): Query<DebugCombatShowcaseQuery>,
) -> impl IntoResponse {
    let result = state.world.lock().await.replace_debug_combat_showcase(
        &query.map,
        &query.name,
        query.x,
        query.y,
        query.count,
        query.reset,
    );
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct DebugStageClearQuery {
    /// The map (or instance key) whose players see the fireworks.
    map: String,
    /// `stage_clear::{TOWER, BEAST_VALLEY, WIND_TERRACE}`.
    #[serde(default)]
    activity: u8,
    stage: u16,
    #[serde(default)]
    stages: u16,
    #[serde(default)]
    finished: bool,
    title: String,
}

/// Broadcast a 过关特效 to a map (`--debug-simulation` only), so browser and
/// device E2E can see the fireworks without finishing a dungeon stage.
async fn debug_stage_clear(
    State(state): State<AppState>,
    Query(query): Query<DebugStageClearQuery>,
) -> impl IntoResponse {
    let world = state.world.lock().await;
    let result = match world.maps.get(&query.map) {
        Some(map) => {
            map.broadcast(xlqy3_shared::models::S2cMsg::StageCleared {
                activity: query.activity,
                stage: query.stage,
                stages: query.stages,
                finished: query.finished,
                title: query.title,
            });
            Ok(())
        }
        None => Err(anyhow::anyhow!("no map '{}'", query.map)),
    };
    debug_control_response(result)
}

#[derive(serde::Deserialize)]
struct DebugMailboxSendQuery {
    /// The online character to mail.
    name: String,
    #[serde(default)]
    title: Option<String>,
    /// The item attachment (a catalogue name) and its count (2 by default).
    item: String,
    #[serde(default)]
    count: Option<u32>,
    /// 仙币 attachment (10000 by default; 0 for none).
    #[serde(default)]
    gold: Option<u64>,
}

/// Mail a reward to an online character (`--debug-simulation` only), so
/// browser and device E2E can drive the 邮箱 without finishing a dungeon.
async fn debug_mailbox_send(
    State(state): State<AppState>,
    Query(query): Query<DebugMailboxSendQuery>,
) -> impl IntoResponse {
    use crate::reward_grant::RewardEntry;
    let mut rewards = vec![RewardEntry::Item {
        name: query.item,
        count: query.count.unwrap_or(2).max(1),
    }];
    let gold = query.gold.unwrap_or(10_000);
    if gold > 0 {
        rewards.push(RewardEntry::Gold { amount: gold });
    }
    let order = crate::dungeon::MailOrder {
        title: query.title.unwrap_or_else(|| xlqy3_shared::tr!("测试奖励").into()),
        body: xlqy3_shared::tr!("调试模拟发出的测试邮件。").into(),
        source: "debug.mail".into(),
        rewards,
    };
    let world = state.world.lock().await;
    let sent = crate::dungeon::dispatch(&world, &query.name, crate::dungeon::DungeonSessionEvent::Mail(order));
    debug_control_response(if sent {
        Ok(())
    } else {
        Err(anyhow::anyhow!("character '{}' has no session", query.name))
    })
}

#[derive(serde::Deserialize)]
struct DebugCombatRelocateQuery {
    map: String,
    name: String,
    index: usize,
    x: u16,
    y: u16,
}

/// Move one deterministic combat-showcase actor without replacing its identity.
///
/// Browser E2E uses this debug-only route to prove that the source assistant
/// replans an in-flight chase when its authoritative target position changes.
async fn debug_combat_relocate(
    State(state): State<AppState>,
    Query(query): Query<DebugCombatRelocateQuery>,
) -> impl IntoResponse {
    let result = state.world.lock().await.relocate_debug_combat_showcase(
        &query.map,
        &query.name,
        query.index,
        query.x,
        query.y,
    );
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct DebugDialogueShowcaseQuery {
    source_map: String,
    map: String,
    name: String,
    x: u16,
    y: u16,
}

/// Mirror one selected-source task provider onto a task target map.
///
/// This route exists only under `--debug-simulation`. The provider keeps its
/// original source template and dialogue instructions, so browser commands
/// still cross the production typed protocol and authoritative task VM.
async fn debug_dialogue_showcase(
    State(state): State<AppState>,
    Query(query): Query<DebugDialogueShowcaseQuery>,
) -> impl IntoResponse {
    let result = state.world.lock().await.replace_debug_dialogue_showcase(
        &query.source_map,
        &query.map,
        &query.name,
        query.x,
        query.y,
    );
    debug_control_response(result.map(|_| ()))
}

#[derive(serde::Deserialize)]
struct MapPathQuery {
    map: String,
    start_x: u16,
    start_y: u16,
    end_x: u16,
    end_y: u16,
    #[serde(default)]
    mounted: bool,
}

/// `GET /path` — typed authoritative path response using the same obstacle
/// registry that validates Move checkpoints.
async fn map_path(
    State(state): State<AppState>,
    Query(query): Query<MapPathQuery>,
) -> impl IntoResponse {
    let world = state.world.lock().await;
    let occupancy = crate::world::source_player_path_occupancy(&world, &query.map, query.mounted);
    let path = world.passability.find_source_path_with_occupancy(
        &query.map,
        query.start_x,
        query.start_y,
        query.end_x,
        query.end_y,
        query.mounted,
        &occupancy,
    );
    // Source KmNpc::FindPath failure means DoStand: no straight-line
    // substitute that can end between source path cells.
    let (waypoints, effective_end, target_was_blocked) = if let Some(path) = path {
        (path.waypoints, path.effective_end, path.target_was_blocked)
    } else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            "no passable path",
        )
            .into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/vnd.google.flatbuffers"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        map_transport::path_response_frame(
            (query.end_x, query.end_y),
            effective_end,
            target_was_blocked,
            &waypoints,
        ),
    )
        .into_response()
}

/// Serve an unencrypted WebSocket endpoint for the local HTTP client.
pub async fn serve_plain(
    bind: &str,
    world: SharedWorld,
    storage_url: String,
    debug_simulation: bool,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("WebSocket server on ws://{bind}/ws");
    let stopping = world.clone();
    axum::serve(listener, app(world, storage_url, debug_simulation)?)
        .with_graceful_shutdown(async move {
            restart::stop_requested().await;
            restart::save_everyone(&stopping).await;
        })
        .await
        .map_err(|e| anyhow!("serve: {e}"))
}

/// Managed desktop child: stop new upgrades on a parent shutdown request and
/// do not return until every admitted game session has completed its durable
/// disconnect save. Runtime flushes the snapshot sink after this returns.
pub async fn serve_plain_desktop(
    bind: &str,
    world: SharedWorld,
    storage_url: String,
    debug_simulation: bool,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let drain = Arc::new(DesktopDrain::default());
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("Desktop-local WebSocket server on ws://{bind}/ws");
    let router = app_with_desktop_drain(world, storage_url, debug_simulation, Some(drain.clone()))?;
    let shutdown_drain = drain.clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown.await;
            shutdown_drain.begin_shutdown();
        })
        .await
        .map_err(|error| anyhow!("serve: {error}"))?;
    drain.wait_for_saved_sessions().await
}

#[cfg(unix)]
fn validate_private_unix_socket_path(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    anyhow::ensure!(
        path.is_absolute() && path.file_name().is_some(),
        "desktop Unix socket path must be an absolute file path"
    );
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Unix socket has no parent"))?;
    let metadata = std::fs::symlink_metadata(parent)?;
    anyhow::ensure!(
        metadata.file_type().is_dir(),
        "Unix socket parent must be a real directory"
    );
    anyhow::ensure!(
        metadata.permissions().mode() & 0o077 == 0,
        "Unix socket parent must deny group and other access"
    );
    anyhow::ensure!(
        !path.exists()
            && std::fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),
        "refusing to replace an existing Unix socket path"
    );
    Ok(())
}

#[cfg(unix)]
struct UnixSocketGuard {
    path: std::path::PathBuf,
    device: u64,
    inode: u64,
}

#[cfg(unix)]
impl UnixSocketGuard {
    fn new(path: &std::path::Path) -> Result<Self> {
        use std::os::unix::fs::MetadataExt;

        let metadata = std::fs::symlink_metadata(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

#[cfg(unix)]
impl Drop for UnixSocketGuard {
    fn drop(&mut self) {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};

        if let Ok(metadata) = std::fs::symlink_metadata(&self.path) {
            if metadata.file_type().is_socket()
                && metadata.dev() == self.device
                && metadata.ino() == self.inode
            {
                if let Err(error) = std::fs::remove_file(&self.path) {
                    tracing::warn!(path = %self.path.display(), %error, "Could not remove owned Unix socket");
                }
            }
        }
    }
}

/// Offline desktop transport: the same authenticated HTTP and binary `/ws`
/// router, but reachable only through a private Unix-domain socket instead of
/// the TCP `ws://` listener.
#[cfg(unix)]
pub async fn serve_unix_desktop(
    path: &std::path::Path,
    world: SharedWorld,
    storage_url: String,
    debug_simulation: bool,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    validate_private_unix_socket_path(path)?;
    let listener = tokio::net::UnixListener::bind(path)?;
    let _socket_guard = UnixSocketGuard::new(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    tracing::info!(path = %path.display(), "Desktop-local Unix HTTP/WebSocket server");
    let drain = Arc::new(DesktopDrain::default());
    let router = app_with_desktop_drain(world, storage_url, debug_simulation, Some(drain.clone()))?;
    let shutdown_drain = drain.clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown.await;
            shutdown_drain.begin_shutdown();
        })
        .await
        .map_err(|error| anyhow!("serve Unix socket: {error}"))?;
    drain.wait_for_saved_sessions().await
}

// ── HTTP handlers ─────────────────────────────────────────────────────────────

async fn index_handler() -> impl IntoResponse {
    axum::response::Html(
        r#"<!DOCTYPE html>
<html>
<head><title>xlqy3 WS server</title></head>
<body>
  <h1>xlqy3 WebSocket Server</h1>
  <p>Game socket: <code>ws://&lt;host&gt;:7003/ws</code> (binary FlatBuffers frames)</p>
</body>
</html>"#,
    )
}

/// Hard cap on inbound client WebSocket frames/messages (256 KiB). Every valid
/// `C2s*` FlatBuffers command is well under a few KiB; capping this prevents
/// unauthenticated peers from allocating large per-connection buffers.
const MAX_WS_CLIENT_MESSAGE_BYTES: usize = 256 * 1024;

async fn ws_handler(
    headers: HeaderMap,
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    if !state.web_origins.allows(&headers) {
        return (StatusCode::FORBIDDEN, "WebSocket origin is not allowed").into_response();
    }
    if state.world.lock().await.restarting {
        return (StatusCode::SERVICE_UNAVAILABLE, "server is restarting").into_response();
    }
    let guard = match &state.desktop_drain {
        Some(drain) => match drain.register() {
            Some(guard) => Some(guard),
            None => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "desktop server is shutting down",
                )
                    .into_response();
            }
        },
        None => None,
    };
    // Axum spawns the upgrade callback separately from its HTTP connection.
    // Register before spawning; retain the guard in both success and failure
    // paths so shutdown cannot mistake a pending upgrade for an idle server.
    let failed_upgrade_guard = guard.clone();
    ws.max_message_size(MAX_WS_CLIENT_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_CLIENT_MESSAGE_BYTES)
        .on_failed_upgrade(move |error| {
            tracing::warn!(%error, "WebSocket upgrade failed");
            drop(failed_upgrade_guard);
        })
        .on_upgrade(move |socket| handle_ws(socket, state, guard))
        .into_response()
}

// ── WebSocket session ─────────────────────────────────────────────────────────

async fn handle_ws(
    socket: WebSocket,
    state: AppState,
    desktop_guard: Option<Arc<DesktopConnectionGuard>>,
) {
    tracing::info!("[ws] new connection");

    // Channels bridge the WebSocket and the channel-backed AsyncRead/AsyncWrite.
    let (send_tx, send_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let (recv_tx, recv_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();

    // Run the WebSocket I/O pump in a separate task. It is aborted whenever
    // this connection ends, also by a panic, so the socket never outlives
    // its session. It also owns transport liveness (see `engine_net::liveness`):
    // a peer that stops reading or answering pings is dropped, which ends
    // the session through its normal save path.
    let (close_tx, close_rx) = tokio::sync::oneshot::channel::<CloseFrame>();
    let io_task = session_guard::AbortOnDrop(tokio::spawn(async move {
        engine_net::liveness::pump(socket, send_rx, recv_tx, close_rx).await;
    }));

    let world = state.world;
    let storage_url = state.storage_url;
    let source_connection_id = world.lock().await.register_source_connection();
    let mut ws_send = ChannelWriter {
        tx: send_tx,
        locale: xlqy3_shared::i18n::SessionLocale::default(),
    };
    // Shared with the writer: `C2sSetLocale` changes the language of every
    // later frame of this connection.
    let session_locale = ws_send.locale.clone();
    let mut ws_recv = ChannelReader {
        rx: recv_rx,
        buf: Vec::new(),
    };

    // The session runs in its own task so a panic is contained: it is
    // logged, the character is released (session_guard::ReleaseOnPanic) and
    // the socket closes below instead of hanging half-open.
    let session_task_slot = Arc::new(std::sync::OnceLock::new());
    let session = tokio::spawn({
        let world = world.clone();
        let source_connection_id = source_connection_id.clone();
        let session_task = Arc::clone(&session_task_slot);
        async move {
            match login_phase(&mut ws_send, &mut ws_recv, &world, &storage_url).await {
                Err(e) if engine_net::disconnect::is_expected_close(&e) => {
                    tracing::info!("[ws] closed before login: {e:#}")
                }
                Err(e) => tracing::warn!("[ws] login: {e:#}"),
                Ok((account, player, revision, client_kind, locale, catalogue_hash)) => {
                    // Per-recipient i18n at the send boundary: every frame
                    // of this session is localized for its own locale.
                    session_locale.set(locale);
                    if let Err(e) = game_loop(
                        ws_send,
                        ws_recv,
                        world.clone(),
                        storage_url,
                        account,
                        player,
                        revision,
                        client_kind,
                        catalogue_hash,
                        &session_locale,
                        &source_connection_id,
                        desktop_guard.as_deref(),
                        &session_task,
                    )
                    .await
                    {
                        if engine_net::disconnect::is_expected_close(&e) {
                            tracing::info!("[ws] game loop ended: {e:#}");
                        } else {
                            tracing::warn!("[ws] game loop: {e:#}");
                        }
                    }
                }
            }
        }
    });
    let _ = session_task_slot.set(session.abort_handle());
    if let Err(error) = session.await {
        tracing::error!(
            "[ws] session task failed: {}",
            session_guard::panic_message(error)
        );
    }
    let restarting = {
        let mut world = world.lock().await;
        world.unregister_source_connection(&source_connection_id);
        world.restarting
    };
    // Close politely: flush the last queued frames (a kick reason) and send
    // the close code; a restart uses 1012 so the client reconnects quietly.
    let frame = if restarting {
        CloseFrame {
            code: engine_net::liveness::RESTART_CLOSE_CODE,
            reason: "restarting".into(),
        }
    } else {
        CloseFrame {
            code: 1000,
            reason: "".into(),
        }
    };
    let mut io_task = io_task;
    if close_tx.send(frame).is_ok() {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), &mut io_task.0).await;
    }
    drop(io_task);
}

// ── Channel-backed AsyncRead/AsyncWrite wrappers ──────────────────────────────

struct ChannelWriter {
    tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
    /// The session's display language. Chinese sessions pass every buffer
    /// through untouched; see `xlqy3_shared::i18n::outbound`.
    locale: xlqy3_shared::i18n::SessionLocale,
}

struct ChannelReader {
    rx: tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    buf: Vec<u8>,
}

impl tokio::io::AsyncWrite for ChannelWriter {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let n = buf.len();
        let frame = xlqy3_shared::i18n::outbound::localize_frame(self.locale.get(), buf.to_vec());
        let _ = self.tx.send(frame);
        std::task::Poll::Ready(Ok(n))
    }
    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

impl tokio::io::AsyncRead for ChannelReader {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        read_buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        // Drain existing buffer first.
        if !self.buf.is_empty() {
            let n = read_buf.remaining().min(self.buf.len());
            read_buf.put_slice(&self.buf[..n]);
            self.buf.drain(..n);
            return std::task::Poll::Ready(Ok(()));
        }
        // Wait for next message from channel.
        match self.rx.poll_recv(cx) {
            std::task::Poll::Ready(Some(data)) => {
                let n = read_buf.remaining().min(data.len());
                read_buf.put_slice(&data[..n]);
                if n < data.len() {
                    self.buf.extend_from_slice(&data[n..]);
                }
                std::task::Poll::Ready(Ok(()))
            }
            std::task::Poll::Ready(None) => std::task::Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "channel closed",
            ))),
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }
}

// ── Frame helpers ─────────────────────────────────────────────────────────────

async fn read_frame<R: tokio::io::AsyncReadExt + Unpin>(r: &mut R) -> anyhow::Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).await?;
    let len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(len > 0 && len <= 4 * 1024 * 1024, "frame too large: {len}");
    let mut buf = Vec::with_capacity(4 + len);
    buf.extend_from_slice(&len_buf);
    buf.resize(4 + len, 0);
    r.read_exact(&mut buf[4..]).await?;
    Ok(buf)
}

async fn write_frame<W: tokio::io::AsyncWriteExt + Unpin>(
    w: &mut W,
    data: &[u8],
) -> anyhow::Result<()> {
    // `data` already starts with FlatBuffers' native size prefix. Never add a
    // transport-specific second prefix: every transport uses the same blob.
    w.write_all(data).await?;
    Ok(())
}

// ── Login phase ───────────────────────────────────────────────────────────────

async fn login_phase<S, R>(
    send: &mut S,
    recv: &mut R,
    world: &SharedWorld,
    storage_url: &str,
) -> anyhow::Result<(
    String,
    PlayerState,
    i64,
    xlqy3_shared::models::ClientKind,
    xlqy3_shared::i18n::Locale,
    u64,
)>
where
    S: tokio::io::AsyncWriteExt + Unpin,
    R: tokio::io::AsyncReadExt + Unpin,
{
    let mut pings = latency_probe::PingLimiter::new();
    loop {
        let frame = session_guard::read_frame_within(recv).await?;
        let msg = decode_c2s(&frame)?;
        // The catalogue asset the client holds (appended login field; 0 for
        // older clients, which then get the in-band catalogue).
        let catalogue_hash = xlqy3_shared::catalogue_asset::requested_hash(&frame);
        if latency_probe::consume(send, &msg, &mut pings).await? {
            continue;
        }
        if revoke_remembered_login(&msg, storage_url).await {
            continue;
        }
        // Login and Register share one source-order check for every transport.
        let (account, client_kind, locale, issue_resume_token) =
            match crate::session::login_step(msg, world, storage_url).await? {
                crate::session::LoginStep::Authenticated {
                    account,
                    client_kind,
                    locale,
                    issue_resume_token,
                } => (account, client_kind, locale, issue_resume_token),
                crate::session::LoginStep::Refused(reply) => {
                    write_frame(send, &encode_s2c(&reply)).await?;
                    continue;
                }
                crate::session::LoginStep::Ignored => continue,
            };
        // Off the async workers: SQLite may wait on another writer.
        let chars = {
            let (storage_url, account) = (storage_url.to_owned(), account.clone());
            tokio::task::spawn_blocking(move || db::list_chars(&storage_url, &account)).await??
        };
        write_frame(send, &encode_s2c(&S2cMsg::LoginOk { chars })).await?;
        if issue_resume_token {
            // A password login replaces the account's resume token; the
            // client keeps it in memory for the automatic reconnect.
            let issued = {
                let (storage_url, account) = (storage_url.to_owned(), account.clone());
                tokio::task::spawn_blocking(move || {
                    db::resume_tokens::issue(&storage_url, &account)
                })
                .await?
            };
            match issued {
                Ok(token) => {
                    write_frame(send, &xlqy3_shared::resume::token_frame(&token)).await?
                }
                Err(error) => tracing::warn!(account = %account, "resume token: {error:#}"),
            }
        }
        loop {
            let msg = decode_c2s(&session_guard::read_frame_within(recv).await?)?;
            if latency_probe::consume(send, &msg, &mut pings).await? {
                continue;
            }
            if revoke_remembered_login(&msg, storage_url).await {
                continue;
            }
            let result =
                crate::session::handle_authenticated_lobby(world, storage_url, &account, msg)
                    .await?;
            for reply in result.replies {
                write_frame(send, &encode_s2c(&reply)).await?;
            }
            if let Some(loaded) = result.selected {
                return Ok((
                    account,
                    loaded.player,
                    loaded.revision,
                    client_kind,
                    locale,
                    catalogue_hash,
                ));
            }
        }
    }
}

/// `C2sRevokeResume`: forget exactly the presented token on the server.
/// Never answered; storage errors are logged. Returns whether `msg` was one.
async fn revoke_remembered_login(msg: &xlqy3_shared::models::C2sMsg, storage_url: &str) -> bool {
    let xlqy3_shared::models::C2sMsg::RevokeResume { token } = msg else {
        return false;
    };
    let (storage_url, token) = (storage_url.to_owned(), token.clone());
    match tokio::task::spawn_blocking(move || db::resume_tokens::revoke_token(&storage_url, &token))
        .await
    {
        Ok(Ok(())) => tracing::info!("[ws] a client forgot its remembered login"),
        Ok(Err(error)) => tracing::warn!("[ws] remembered login revoke: {error:#}"),
        Err(error) => tracing::warn!("[ws] remembered login revoke task: {error}"),
    }
    true
}

// ── Game loop ─────────────────────────────────────────────────────────────────

async fn game_loop<S, R>(
    mut send: S,
    recv: R,
    world: SharedWorld,
    storage_url: String,
    account: String,
    mut player: PlayerState,
    mut revision: i64,
    client_kind: xlqy3_shared::models::ClientKind,
    catalogue_hash: u64,
    session_locale: &xlqy3_shared::i18n::SessionLocale,
    source_connection_id: &str,
    desktop_guard: Option<&DesktopConnectionGuard>,
    session_task: &std::sync::OnceLock<tokio::task::AbortHandle>,
) -> anyhow::Result<()>
where
    S: tokio::io::AsyncWriteExt + Unpin + Send + 'static,
    R: tokio::io::AsyncReadExt + Unpin + Send + 'static,
{
    let locale = session_locale.get();
    let (simulation_clock, debug_simulation) = {
        let world = world.lock().await;
        (world.simulation_clock.clone(), world.debug_simulation)
    };
    let ownership = match crate::session::admit_character_session(
        &world,
        &storage_url,
        &account,
        player,
        revision,
        simulation_clock.now(),
        client_kind,
    )
    .await
    {
        Ok(ownership) => ownership,
        Err(error) => {
            write_frame(
                &mut send,
                &encode_s2c(&S2cMsg::LoginFail {
                    reason: error.to_string(),
                }),
            )
            .await?;
            return Err(error);
        }
    };
    player = ownership.player;
    revision = ownership.revision;
    if let Some(guard) = desktop_guard {
        guard.admitted();
    }
    let session_token = ownership.session_token;
    let takeover = world
        .lock()
        .await
        .character_sessions
        .get_mut(&player.name)
        .filter(|session| session.token == session_token)
        .map(|session| {
            session.locale = locale;
            session.takeover.clone()
        })
        .unwrap_or_default();
    if let Some(task) = session_task.get() {
        takeover.attach_task(task.clone());
    }
    let _release_on_panic =
        session_guard::ReleaseOnPanic::new(&world, &account, &player.name, &session_token);
    // Live friend-list updates must reach every WebSocket session.
    let friend_list_rx =
        match crate::session::take_friend_list_receiver(&world, &account, &player, &session_token)
            .await
        {
            Ok(receiver) => receiver,
            Err(error) => {
                crate::session::unregister_online_player(&world, &account, &player, &session_token)
                    .await;
                return Err(error);
            }
        };
    let mut channels = crate::session::SessionChannels {
        npc_hit_rx: ownership.npc_hit_rx,
        combat_reward_rx: ownership.combat_reward_rx,
        vending_rx: ownership.vending_rx,
        gold_update_rx: ownership.gold_update_rx,
        remote_recall_rx: ownership.remote_recall_rx,
        friend_list_rx,
        session_message_rx: ownership.session_message_rx,
    };
    let source_connection_associated = world
        .lock()
        .await
        .associate_source_connection(source_connection_id, &player.name);
    debug_assert!(
        source_connection_associated,
        "authenticated source connection must remain registered",
    );
    let (mut inbound_frames, inbound_reader_task) = xlqy3_shared::codec::spawn_frame_reader(recv);
    let mut loop_hooks = crate::session::loop_hooks::SessionLoopHooks::new(&player);
    // A takeover that the loop does not answer (a handler stuck in an await)
    // is forced: the body below is dropped wherever it waits, and the normal
    // save/leave path after it runs with this session's own state.
    let mut logged_out = false;
    let session_body = Box::pin(async {
        let initial_view;
        let (initial_npcs, initial_items, initial_pk_mode, mut map_rx, initial_poses) = {
            let w = world.lock().await;
            initial_view = w.client_view(&player.map, player.x, player.y);
            match w.maps.get(&player.map) {
                Some(map) => {
                    let npcs = w.visible_entities_in(&player.map, &initial_view, &player.name);
                    let poses = crate::session::visible_appearance_poses(&w.online, &npcs);
                    (
                        npcs,
                        map.floor_item_views_in(&initial_view),
                        map.pk_mode,
                        Some(map.subscribe()),
                        poses,
                    )
                }
                None => (vec![], vec![], 1, None, vec![]),
            }
        };
        // Owned before the statement: a guard temporary would live through it.
        let portals = world.lock().await.source_portals.portal_markers(&player.map);
        let enter_map = S2cMsg::EnterMap {
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            direction: Some(player.move_direction),
            npcs: initial_npcs.clone(),
            items: initial_items.clone(),
            pk_mode: initial_pk_mode,
            portals,
        };
        write_frame(&mut send, &encode_s2c(&enter_map)).await?;
        // Initial snapshot for the fbs client (xlqy-bevy): one consolidated
        // S2cWorldSnapshot baseline alongside the granular messages above.
        // Steady-state updates must use typed messages/heartbeat rather than
        // replacing the whole client state each tick.
        // The static catalogue goes out as a separate S2cCatalogue frame,
        // and only when the client does not already hold the build asset
        // with the same hash (`login_catalogue`); the per-tick snapshot never
        // carries it.
        let (catalogue, login_snapshot) = {
            let world = world.lock().await;
            let convo_msg =
                world.task_dialogues.get(&player.name).and_then(|s| s.pending_message());
            let convo = convo_msg.as_ref().and_then(crate::snapshot::dialogue_convo);
            (
                crate::login_catalogue::frame_for_session(&world, locale, catalogue_hash),
                crate::snapshot::encode_world_snapshot(
                    &player,
                    &initial_npcs,
                    convo.as_ref(),
                    &world.items,
                    &world.source_portals.portal_markers(&player.map),
                ),
            )
        };
        if let Some(catalogue) = catalogue {
            write_frame(&mut send, &catalogue).await?;
        }
        write_frame(&mut send, &login_snapshot).await?;
        // The login snapshot has no map PK mode; clients need it for the PK
        // exit countdown (`NM_MAP_PK_MODE` on entry, GameMain.cpp:11533-11540).
        write_frame(
            &mut send,
            &encode_s2c(&S2cMsg::MapPkMode {
                map_id: player.map.clone(),
                pk_mode: initial_pk_mode,
            }),
        )
        .await?;
        // AppearanceMenu poses are persistent source state. They are not part
        // of the legacy NpcView projection, so replay them only after the full
        // world baseline has created the visible player entities. Sending the
        // same events before WorldSnapshot makes the WASM reducer correctly
        // drop them because no authoritative world exists yet.
        for pose in initial_poses {
            write_frame(&mut send, &encode_s2c(&pose)).await?;
        }
        // Active NPC paths of the entry entities; like the poses they need
        // the baseline to exist first.
        crate::session::loop_hooks::write_entry_motion_plans(&world, &player, &mut send, &enter_map)
            .await?;
        write_frame(&mut send, &encode_s2c(&crate::session::spawn_effect::publish_login_spawn_effect(&player, &world).await)).await?;
        // A resumed offline-trust character keeps its in-memory PK mode; the
        // source re-sends `SendSpcPk`「防止离线PK无敌」(GameMain.cpp:6983-6987).
        if player.pk != crate::social::PK_MODE_PEACE {
            write_frame(
                &mut send,
                &encode_s2c(&S2cMsg::PkUpdate {
                    pk: player.pk,
                    honor: player.honor,
                    fame: player.fame,
                }),
            )
            .await?;
        }
        // Every typed domain projection must follow the initial baseline. The
        // WASM client deliberately fails closed when an incremental event
        // arrives before its WorldSnapshot; sending these first used to make
        // the later baseline erase warehouse/currency state during login.
        write_frame(
            &mut send,
            &encode_s2c(&state_update(&player, &world).await),
        )
        .await?;
        write_frame(
            &mut send,
            &encode_s2c(&crate::session::attr_update(&player, &world).await),
        )
        .await?;
        write_frame(
            &mut send,
            &encode_s2c(&S2cMsg::Inventory {
                inv: player.inventory.clone(),
                gold: player.gold,
                store_gold: player.store_gold,
                item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
            }),
        )
        .await?;
        write_frame(
            &mut send,
            &encode_s2c(&S2cMsg::SkillList {
                skills: player.skills.clone(),
                quick_skill_ids: player.quick_skill_ids.to_vec(),
            }),
        )
        .await?;
        // S2cWorldSnapshot deliberately does not own social presence. Send the
        // complete event-driven friend projection after every WebSocket
        // admission/reclaim so a reconnect never starts with an empty list.
        write_frame(
            &mut send,
            &encode_s2c(&crate::session::friend_list_snapshot(&world, &player).await),
        )
        .await?;
        write_frame(
            &mut send,
            &encode_s2c(&crate::session::friend_relations_snapshot(&player)),
        )
        .await?;
        // Incremental typed events require an existing client world projection.
        // In particular, the task snapshot is not part of S2cWorldSnapshot. It
        // must follow the baseline or a reconnecting client correctly discards
        // it and then renders an empty task log.
        write_frame(
            &mut send,
            &encode_s2c(&crate::session::loop_hooks::task_snapshot(
                &player,
                simulation_clock.as_ref(),
            )),
        )
        .await?;
        let assistant_snapshot = {
            let mut world = world.lock().await;
            let runtime = world
                .assistant_runtimes
                .entry(player.name.clone())
                .or_default();
            crate::assistant::snapshot(runtime, &player.assistant_profile)
        };
        write_frame(&mut send, &encode_s2c(&assistant_snapshot)).await?;
        // 离线挂机结算: pay the offline time since the last logout.
        crate::session::afk_requests::settle_on_login(
            &account,
            &mut revision,
            &mut player,
            &world,
            &mut send,
        )
        .await?;
        // 邮箱: the full status, so the HUD button blinks for waiting rewards.
        player.mailbox.prune(world.lock().await.simulation_clock.unix_time_ms() as i64);
        write_frame(
            &mut send,
            &crate::mailbox::status_frame(
                &player,
                xlqy3_shared::mailbox::MailboxResult::Ok,
                String::new(),
            ),
        )
        .await?;
        let mut visibility = SessionVisibility::new_with_items(
            &player.name,
            &player.map,
            initial_view,
            &initial_npcs,
            &initial_items,
        );
        tracing::info!("[ws] '{}' in '{}'", player.name, player.map);
        let mut effect_tick_deadline = crate::session::next_effect_tick_deadline(
            &world,
            simulation_clock.as_ref(),
        )
        .await;
        let mut assistant_tick_deadline =
            simulation_clock.now() + std::time::Duration::from_millis(100);
        if debug_simulation {
            let mut world = world.lock().await;
            world.debug_assistant_poll_phase.insert(
                player.name.clone(),
                crate::world::DebugAssistantPollPhase {
                    session_token: session_token.clone(),
                    last_poll_ms: None,
                    next_deadline: assistant_tick_deadline,
                },
            );
        }
        let mut heartbeat_sequence: u32 = 0;
        let mut heartbeat_interval = tokio::time::interval(std::time::Duration::from_secs(1));
        heartbeat_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut resource_limiter = resource_requests::ResourceRequestLimiter::new();
        let mut ping_limiter = latency_probe::PingLimiter::new();
        let inbound_idle = session_guard::inbound_idle_timeout(&player.name);
        let mut last_inbound = tokio::time::Instant::now();
        loop {
            #[cfg(test)]
            session_guard::test_hooks::panic_if_armed(&player.name);
            // Shared hooks: speed, 聚气 preparation, receipt context.
            loop_hooks.before_event(&world, &mut player, &mut send).await?;
            let attack_deadline = crate::session::next_basic_attack_deadline(&player);
            let skill_deadline = crate::session::next_skill_deadline(&player);
            let source_sleep_deadline =
                crate::session::next_source_sleep_deadline(&world, &player.name).await;
            let screen_fade_deadline =
                crate::session::next_screen_fade_deadline(&world, &player.name).await;
            tokio::select! {
                biased;
                _ = takeover.requested() => {
                    if takeover.is_restart() {
                        // Server restart: save and leave; the close frame
                        // tells the client to reconnect quietly.
                        tracing::info!("[ws] '{}' saving for a server restart", player.name);
                        break;
                    }
                    // A newer login of this account took over: tell this
                    // client why, then leave through the normal save path.
                    tracing::info!("[ws] '{}' taken over by a newer login", player.name);
                    let kick = S2cMsg::Kick {
                        reason: crate::session::takeover::TAKEN_OVER.into(),
                    };
                    if let Err(error) = write_frame(&mut send, &encode_s2c(&kick)).await {
                        tracing::warn!("[ws] takeover kick: {error}");
                    }
                    break;
                }
                result = inbound_frames.recv() => {
                    last_inbound = tokio::time::Instant::now();
                    match result {
                        None | Some(Err(_)) => break,
                        Some(Ok(buf)) => match decode_c2s(&buf) {
                            Err(e) => { tracing::warn!("[ws] decode: {e}"); break; }
                            Ok(msg) => {
                                match latency_probe::consume(&mut send, &msg, &mut ping_limiter).await {
                                    Ok(true) => continue,
                                    Ok(false) => {}
                                    Err(e) => { tracing::warn!("[ws] pong: {e}"); break; }
                                }
                                match loop_hooks.consume_log_request(&msg, &player, &mut send).await {
                                    Ok(true) => continue,
                                    Ok(false) => {}
                                    Err(e) => { tracing::warn!("[ws] player log page: {e}"); break; }
                                }
                                match set_locale::respond(
                                    &msg,
                                    xlqy3_shared::catalogue_asset::requested_hash(&buf),
                                    &mut send,
                                    session_locale,
                                    &world,
                                    &player,
                                    simulation_clock.as_ref(),
                                ).await {
                                    Ok(true) => continue,
                                    Ok(false) => {}
                                    Err(e) => { tracing::warn!("[ws] set locale: {e}"); break; }
                                }
                                if let Some(frame) = resource_requests::respond(
                                    &msg,
                                    &player.map,
                                    &world,
                                    &mut resource_limiter,
                                ).await {
                                    if let Err(e) = write_frame(&mut send, &frame).await {
                                        tracing::warn!("[ws] resource response: {e}");
                                        break;
                                    }
                                    continue;
                                }
                                if let Err(e) = crate::session::handle_authenticated_msg(
                                    msg,
                                    &account,
                                    &mut revision,
                                    &mut player,
                                    &world,
                                    &storage_url,
                                    &mut send,
                                    &mut map_rx,
                                    &mut visibility,
                                ).await {
                                    logged_out |= e.is::<engine_net::disconnect::ClientQuit>();
                                    if engine_net::disconnect::is_expected_close(&e) {
                                        tracing::info!("[ws] '{}' left: {e}", player.name);
                                    } else {
                                        tracing::warn!("[ws] handler: {e}");
                                    }
                                    break;
                                }
                                if player.trust_manage_requested {
                                    break;
                                }
                            }
                        }
                    }
                }
                Some(event) = channels.recv() => {
                    if let Err(error) = crate::session::deliver_session_channel_event(
                        event,
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] session channel: {error:#}");
                        break;
                    }
                }
                Some(Ok(ev)) = async {
                    if let Some(rx) = map_rx.as_mut() { Some(rx.recv().await) } else { None }
                } => {
                    if let S2cMsg::NpcChanged { npc } = &ev {
                        tracing::debug!(
                            viewer = %player.name,
                            actor = %npc.name,
                            on_sale = npc.on_sale,
                            "WebSocket received map player projection"
                        );
                    }
                    crate::session::loop_hooks::forward_map_event(
                        &world,
                        &mut player,
                        &mut visibility,
                        &mut send,
                        ev,
                    ).await;
                }
                _ = crate::session::wait_for_optional_deadline(simulation_clock.as_ref(), attack_deadline) => {
                    if let Err(error) = crate::session::advance_basic_attack(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                    ).await {
                        tracing::warn!("[ws] attack timer: {error}");
                        break;
                    }
                }
                _ = crate::session::wait_for_optional_deadline(simulation_clock.as_ref(), skill_deadline) => {
                    if let Err(error) = crate::session::advance_skill_deadline(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] skill timer: {error}");
                        break;
                    }
                }
                _ = crate::session::wait_for_wall_deadline(source_sleep_deadline) => {
                    if let Err(error) = crate::session::handle_source_sleep_timer(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] source Sleep timer: {error}");
                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                    }
                }
                _ = crate::session::wait_for_wall_deadline(screen_fade_deadline) => {
                    if let Err(error) = crate::session::handle_screen_fade_timer(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] source screen-fade timer: {error}");
                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                    }
                }
                _ = simulation_clock.sleep_until(assistant_tick_deadline) => {
                    assistant_tick_deadline += std::time::Duration::from_millis(100);
                    let assistant_poll_ms = debug_simulation.then(|| simulation_clock.unix_time_ms());
                    if let Err(error) = crate::session::handle_assistant_tick(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] assistant tick: {error}");
                        break;
                    }
                    if let Some(assistant_poll_ms) = assistant_poll_ms {
                        let mut world = world.lock().await;
                        if let Some(poll) = world.debug_assistant_poll_phase.get_mut(&player.name)
                            .filter(|poll| poll.session_token == session_token)
                        {
                            poll.last_poll_ms = Some(assistant_poll_ms);
                            poll.next_deadline = assistant_tick_deadline;
                        }
                    }
                }
                _ = crate::session::wait_for_effect_tick(simulation_clock.as_ref(), effect_tick_deadline) => {
                    effect_tick_deadline += std::time::Duration::from_secs(1);
                    loop_hooks.effect_tick_ran();
                    if let Err(error) = crate::session::advance_effect_tick(
                        &account,
                        &mut revision,
                        &mut player,
                        &world,
                        &storage_url,
                        &mut send,
                        &mut map_rx,
                        &mut visibility,
                    ).await {
                        tracing::warn!("[ws] effect timer: {error}");
                        break;
                    }
                }
                _ = tokio::time::sleep_until(last_inbound + inbound_idle) => {
                    tracing::info!(
                        "[ws] '{}' sent nothing for {} s; closing the idle connection",
                        player.name,
                        inbound_idle.as_secs()
                    );
                    break;
                }
                _ = heartbeat_interval.tick() => {
                    // Transport liveness is wall-clock infrastructure, not game
                    // simulation. It must continue while debug time is paused.
                    heartbeat_sequence = heartbeat_sequence.wrapping_add(1);
                    if let Err(error) = write_frame(
                        &mut send,
                        &crate::snapshot::encode_heartbeat_at(
                            heartbeat_sequence,
                            revision.max(0) as u64,
                            simulation_clock.unix_time_ms(),
                        ),
                    )
                    .await
                    {
                        tracing::warn!("[ws] heartbeat push: {error}");
                        break;
                    }
                }
            }
        }
        Ok::<(), anyhow::Error>(())
    });
    let session_result = tokio::select! {
        biased;
        result = session_body => result,
        _ = takeover.forced() => Err(anyhow::Error::new(engine_net::disconnect::ForcedRelease)),
    };
    if session_result
        .as_ref()
        .is_err_and(|error| error.is::<engine_net::disconnect::ForcedRelease>())
    {
        tracing::warn!(
            "[ws] '{}' did not answer a takeover; cancelled its pending work to save it",
            player.name
        );
        if !takeover.is_restart() {
            let kick = S2cMsg::Kick {
                reason: crate::session::takeover::TAKEN_OVER.into(),
            };
            let _ = write_frame(&mut send, &encode_s2c(&kick)).await;
        }
    }
    inbound_reader_task.abort();
    // 离线托管 hands the character to trust and returns to the login screen:
    // the resume token no longer logs in. 退出游戏 keeps it (记住登录状态):
    // only 切换账号, unchecking the box (C2sRevokeResume) or a refusal ends it.
    if player.trust_manage_requested {
        let (storage_url, account) = (storage_url.clone(), account.clone());
        if let Ok(Err(error)) = tokio::task::spawn_blocking(move || {
            db::resume_tokens::revoke(&storage_url, &account)
        })
        .await
        {
            tracing::warn!("[ws] resume token revoke: {error:#}");
        }
    }
    // 退出游戏 leaves the team now; other exits keep the slot for a reconnect.
    if logged_out {
        world
            .lock()
            .await
            .team_leaves_on_logout
            .insert(player.name.clone());
    }
    // Every exit path, including a write error, retires the delayed item use.
    loop_hooks.retire_on_disconnect(&world, &mut player).await;
    if debug_simulation {
        let mut world = world.lock().await;
        if world
            .debug_assistant_poll_phase
            .get(&player.name)
            .is_some_and(|poll| poll.session_token == session_token)
        {
            world.debug_assistant_poll_phase.remove(&player.name);
        }
    }
    if player.trust_manage_requested {
        match crate::session::transition_connected_to_managed(
            &world,
            &storage_url,
            &account,
            player.clone(),
            revision,
            &session_token,
            channels.combat_reward_rx,
            channels.vending_rx,
            channels.remote_recall_rx,
        )
        .await
        {
            Ok(()) => {
                session_result?;
                tracing::info!("[ws] '{}' entered process-local offline trust", player.name);
                return Ok(());
            }
            Err(error) => {
                tracing::warn!(
                    "[ws] '{}' offline-trust handoff failed: {error}",
                    player.name
                );
                player.trust_manage_requested = false;
            }
        }
    }
    let save_result = crate::session::save_and_unregister_online_player(
        &world,
        &storage_url,
        &account,
        &session_token,
        revision,
        &player,
    )
    .await;
    if save_result.is_ok() {
        if let Some(guard) = desktop_guard {
            guard.saved();
        }
    }
    session_result?;
    save_result?;
    tracing::info!("[ws] '{}' saved", player.name);
    Ok(())
}

#[cfg(test)]
mod desktop_drain_tests {
    use super::DesktopDrain;
    use std::sync::Arc;

    #[tokio::test]
    async fn shutdown_waits_for_the_last_saved_upgrade_and_rejects_new_ones() {
        // Arrange
        let drain = Arc::new(DesktopDrain::default());
        let guard = drain.register().expect("first upgrade");
        let pending_upgrade = guard.clone();
        guard.admitted();
        drain.begin_shutdown();
        let waiting = {
            let drain = drain.clone();
            tokio::spawn(async move { drain.wait_for_saved_sessions().await })
        };

        // Act
        guard.saved();
        drop(guard);
        tokio::task::yield_now().await;
        let still_waiting = !waiting.is_finished();
        let rejected = drain.register().is_none();
        drop(pending_upgrade);

        // Assert
        assert!(still_waiting, "upgrade callback still owns its guard");
        assert!(rejected, "closing prevents new game admissions");
        assert!(waiting.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn admitted_session_without_durable_save_fails_shutdown() {
        // Arrange
        let drain = Arc::new(DesktopDrain::default());
        let guard = drain.register().expect("upgrade");
        guard.admitted();
        drain.begin_shutdown();

        // Act
        drop(guard);
        let result = drain.wait_for_saved_sessions().await;

        // Assert
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("without a successful durable save"));
    }

    #[tokio::test]
    async fn failed_upgrade_without_an_admitted_character_does_not_fake_a_save_failure() {
        // Arrange
        let drain = Arc::new(DesktopDrain::default());
        let guard = drain.register().expect("upgrade");
        drain.begin_shutdown();

        // Act
        drop(guard);
        let result = drain.wait_for_saved_sessions().await;

        // Assert
        assert!(result.is_ok());
    }
}

#[cfg(all(test, unix))]
mod desktop_unix_socket_tests {
    use super::validate_private_unix_socket_path;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn socket_path_rejects_a_group_readable_parent() {
        // Arrange
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("xq-socket-policy-{}-{unique}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o750)).unwrap();
        let path = directory.join("game.sock");

        // Act
        let result = validate_private_unix_socket_path(&path);

        // Assert
        assert!(result.is_err());
        fs::remove_dir(&directory).unwrap();
    }
}

#[cfg(test)]
mod strict_source_path_tests {
    use super::{map_path, AppState, MapPathQuery};
    use axum::{
        extract::{Query, State},
        http::StatusCode,
        response::IntoResponse,
    };
    use std::sync::Arc;
    use tokio::sync::Mutex;

    async fn same_cell_path_status() -> StatusCode {
        let mut world = crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        world.passability.insert_test_map("test", 4, 4, vec![0; 16]);
        let state = AppState {
            world: Arc::new(Mutex::new(world)),
            storage_url: String::new(),
            web_origins: super::web_origin_policy().expect("test origin policy"),
            desktop_drain: None,
        };
        // Source KmMapPath returns None for start==end, while the old
        // direct-segment fallback accepts that same passable cell.
        map_path(
            State(state),
            Query(MapPathQuery {
                map: "test".into(),
                start_x: 96,
                start_y: 48,
                end_x: 96,
                end_y: 48,
                mounted: false,
            }),
        )
        .await
        .into_response()
        .status()
    }

    #[tokio::test]
    async fn path_refuses_when_source_finds_no_route() {
        // Arrange: same passable source cell. Clients may still send the
        // legacy `strict_source=true` query key; it is ignored because every
        // path request is already fail-closed.
        // Act
        let status = same_cell_path_status().await;
        // Assert: source FindPath failure means DoStand, never a direct segment.
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
