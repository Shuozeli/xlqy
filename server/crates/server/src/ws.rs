//! ws.rs — HTTP resource routes plus the binary-FlatBuffers `/ws` game socket.
//!
//! Served over plain `ws://` (dedicated server and desktop-local) or a private
//! Unix socket (desktop-local native client). HTTPS, when needed, is terminated
//! in front of this listener (for example Tailscale Serve); the server itself
//! no longer generates a self-signed certificate or runs a `wss://` listener.
//!
//! Each binary WebSocket message carries one encoded C2s/S2c payload.

#[cfg(all(test, unix))]
mod admin_ws_tests;
pub(crate) mod backlog;
#[cfg(all(test, unix))]
mod crowded_map_ws_tests;
#[cfg(all(test, unix))]
mod client_route_ws_tests;
#[cfg(all(test, unix))]
mod feedback_ws_tests;
#[cfg(all(test, unix))]
mod failed_save_ws_tests;
#[cfg(all(test, unix))]
mod i18n_ws_tests;
mod idle_timer;
mod latency_probe;
mod login_nearby;
#[cfg(all(test, unix))]
mod loop_hooks_ws_tests;
mod pickup_showcase;
mod portal_auth;
mod resource_requests;
mod restart;
mod session_guard;
mod session_handler;
mod set_locale;
mod source_ai_step;
#[cfg(all(test, unix))]
mod checkpoint_ws_tests;
#[cfg(all(test, unix))]
mod slow_while_riding_ws_tests;

use crate::commands::Handler;
use crate::game_thread::GameHandle;
use crate::login_guard::{ActiveSessionLease, LoginGuard, LoginOrigin};
use crate::{
    db,
    session::{state_update, v3_state::StateLink},
    world::{SessionVisibility, SharedWorld},
};
use anyhow::{anyhow, Result};
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    middleware,
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use engine_net::endpoint::{Accepted, LinkSetup, Refusal};
use engine_session::commands::Phase;
use engine_session::lobby::{Admitted, LoginStep, SelectStep};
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
    /// Everything that touches `world` runs there.
    game: GameHandle,
    web_origins: engine_net::origin::Policy,
    desktop_drain: Option<Arc<DesktopDrain>>,
    login_guard: Arc<LoginGuard>,
    /// Who of 2.0 may see which 礼包码; `None` where nobody may.
    old_players: Option<Arc<crate::gift_codes::Claims>>,
}

impl AppState {
    /// Whether this is the game on a player's own computer, with no player
    /// but its owner.
    fn runs_on_the_players_computer(&self) -> bool {
        self.desktop_drain.is_some()
    }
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
    fn lock_state(&self) -> std::sync::MutexGuard<'_, DesktopDrainState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn register(self: &Arc<Self>) -> Option<Arc<DesktopConnectionGuard>> {
        let mut state = self.lock_state();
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
        let mut state = self.lock_state();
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
                let state = self.lock_state();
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
        let mut state = self.lock_state();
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

#[cfg(test)]
fn app(world: SharedWorld, storage_url: String, debug_simulation: bool) -> Result<Router> {
    let game = GameHandle::current();
    app_with_desktop_drain(world, game, storage_url, debug_simulation, None)
}

/// The browser origins this deployment accepts, from `XLQY_WEB_ORIGINS`
/// (comma-separated exact origins; unset admits only non-browser clients).
fn web_origin_policy() -> anyhow::Result<engine_net::origin::Policy> {
    engine_net::origin::Policy::parse(&std::env::var("XLQY_WEB_ORIGINS").unwrap_or_default())
}

/// The list of 2.0 players in the file `XLQY_OLD_PLAYER_CLAIMS` names. A server
/// told to use one does not start without it.
fn old_players() -> Result<Option<Arc<crate::gift_codes::Claims>>> {
    let Some(path) = std::env::var_os("XLQY_OLD_PLAYER_CLAIMS").filter(|path| !path.is_empty())
    else {
        return Ok(None);
    };
    let claims = crate::gift_codes::Claims::load(path.as_ref())?;
    tracing::info!(accounts = claims.len(), "old players can fetch their codes");
    Ok(Some(Arc::new(claims)))
}

fn app_with_desktop_drain(
    world: SharedWorld,
    game: GameHandle,
    storage_url: String,
    debug_simulation: bool,
    desktop_drain: Option<Arc<DesktopDrain>>,
) -> Result<Router> {
    let state = AppState {
        world,
        storage_url,
        game,
        web_origins: web_origin_policy()?,
        desktop_drain,
        login_guard: Arc::default(),
        old_players: old_players()?,
    };
    let mut router = Router::new()
        .route("/", get(index_handler))
        .route("/account", get(portal_auth::portal_page))
        .route("/portal", get(portal_auth::portal_page))
        .route(
            "/api/auth/register",
            post(portal_auth::register).options(portal_auth::cors_preflight),
        )
        .route(
            "/api/auth/login",
            post(portal_auth::login).options(portal_auth::cors_preflight),
        )
        .route(
            "/api/gift/claim",
            post(portal_auth::old_player::claim).options(portal_auth::cors_preflight),
        )
        .route(
            "/v1/diag-log",
            post(diag_log_upload).options(diag_log_cors_preflight),
        )
        .route(
            "/ws",
            engine_net::endpoint::route(
                Arc::new(XlqyEndpoint(state.clone())),
                MAX_WS_CLIENT_MESSAGE_BYTES,
            )
            .layer(middleware::from_fn(backlog::know)),
        );
    if debug_simulation {
        let debug = Router::new()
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
            .route("/debug/simulation/stage/clear", post(debug_stage_clear))
            .route_layer(middleware::from_fn_with_state(
                state.clone(),
                on_game_thread,
            ));
        router = router.merge(debug);
    }
    Ok(router
        .layer(middleware::from_fn(
            engine_net::serving::forbid_json_serving,
        ))
        .with_state(state))
}

/// Runs a whole request on the game thread, for routes that read or change
/// the world.
async fn on_game_thread(
    State(state): State<AppState>,
    request: axum::extract::Request,
    next: middleware::Next,
) -> axum::response::Response {
    match state.game.run(next.run(request)).await {
        Ok(response) => response,
        Err(error) => {
            tracing::error!(%error, "a request failed on the game thread");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn debug_control_response(result: anyhow::Result<()>) -> axum::response::Response {
    let (status, body) = match result {
        Ok(()) => (StatusCode::NO_CONTENT, String::new()),
        Err(error) => (StatusCode::CONFLICT, error.to_string()),
    };
    (status, [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], body).into_response()
}

async fn debug_simulation_pause(State(state): State<AppState>) -> impl IntoResponse {
    let clock = state.world.simulation_clock().clone();
    debug_control_response(clock.pause())
}

async fn debug_simulation_resume(State(state): State<AppState>) -> impl IntoResponse {
    let clock = state.world.simulation_clock().clone();
    debug_control_response(clock.resume())
}

async fn debug_simulation_advance(
    AxumPath(milliseconds): AxumPath<u64>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let clock = state.world.simulation_clock().clone();
    debug_control_response(clock.advance(std::time::Duration::from_millis(milliseconds)))
}

async fn debug_simulation_set_unix_ms(
    AxumPath(unix_ms): AxumPath<u64>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let clock = state.world.simulation_clock().clone();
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
    let result = state.world.lease().await.replace_debug_resource_showcase(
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
        .lease()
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
        .lease()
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
    let result = state.world.lease().await.replace_debug_combat_showcase(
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
    let world = state.world.lease().await;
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
        title: query
            .title
            .unwrap_or_else(|| xlqy3_shared::tr!("测试奖励").into()),
        body: xlqy3_shared::tr!("调试模拟发出的测试邮件。").into(),
        source: "debug.mail".into(),
        rewards,
    };
    let world = state.world.lease().await;
    let sent = crate::dungeon::dispatch(
        &world,
        &query.name,
        crate::dungeon::DungeonSessionEvent::Mail(order),
    );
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
    let result = state.world.lease().await.relocate_debug_combat_showcase(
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
    let result = state.world.lease().await.replace_debug_dialogue_showcase(
        &query.source_map,
        &query.map,
        &query.name,
        query.x,
        query.y,
    );
    debug_control_response(result.map(|_| ()))
}

/// `router`, whose sessions know what still waits on their connection.
fn with_backlog(
    router: Router,
) -> axum::extract::connect_info::IntoMakeServiceWithConnectInfo<Router, backlog::Backlog> {
    router.into_make_service_with_connect_info()
}

/// Serve an unencrypted WebSocket endpoint for the local HTTP client.
pub async fn serve_plain(
    bind: &str,
    world: SharedWorld,
    game: GameHandle,
    storage_url: String,
    debug_simulation: bool,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("WebSocket server on ws://{bind}/ws");
    let (stopping, stopping_game) = (world.clone(), game.clone());
    let router = app_with_desktop_drain(world, game, storage_url, debug_simulation, None)?;
    axum::serve(backlog::Connections(listener), with_backlog(router))
        .with_graceful_shutdown(async move {
            restart::stop_requested().await;
            let saved = stopping_game
                .run(async move { restart::save_everyone(&stopping).await })
                .await;
            if let Err(error) = saved {
                tracing::error!(%error, "saving every session before the restart failed");
            }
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
    game: GameHandle,
    storage_url: String,
    debug_simulation: bool,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("Desktop-local WebSocket server on ws://{bind}/ws");
    serve_listener_desktop(
        listener,
        world,
        game,
        storage_url,
        debug_simulation,
        shutdown,
        None,
    )
    .await
}

/// Refuse new connections and save every live session (the dedicated
/// server's graceful stop; the embedded server's shutdown). Runs on the
/// game thread.
pub(crate) async fn save_everyone(world: &SharedWorld) {
    restart::save_everyone(world).await;
}

/// [`serve_plain_desktop`] on a listener the caller bound; `ready` is told
/// once the listener accepts players.
pub(crate) async fn serve_listener_desktop(
    listener: tokio::net::TcpListener,
    world: SharedWorld,
    game: GameHandle,
    storage_url: String,
    debug_simulation: bool,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    ready: Option<tokio::sync::oneshot::Sender<()>>,
) -> Result<()> {
    let drain = Arc::new(DesktopDrain::default());
    let router = app_with_desktop_drain(
        world,
        game,
        storage_url,
        debug_simulation,
        Some(drain.clone()),
    )?;
    if let Some(ready) = ready {
        let _ = ready.send(());
    }
    let shutdown_drain = drain.clone();
    axum::serve(backlog::Connections(listener), with_backlog(router))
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
        "a Unix socket path must be an absolute file path"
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

/// Listen on a new Unix socket that only this user (and root) can reach.
/// Dropping the guard removes it.
#[cfg(unix)]
pub(crate) fn private_unix_listener(
    path: &std::path::Path,
) -> Result<(tokio::net::UnixListener, UnixSocketGuard)> {
    use std::os::unix::fs::PermissionsExt;

    validate_private_unix_socket_path(path)?;
    let listener = tokio::net::UnixListener::bind(path)?;
    let guard = UnixSocketGuard::new(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok((listener, guard))
}

/// Remove the socket of a server that did not stop in order. One that still
/// answers stays, and so does anything that is not a socket.
#[cfg(unix)]
pub(crate) fn remove_dead_unix_socket(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::FileTypeExt;

    let is_socket =
        std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_socket());
    let refused = is_socket
        && std::os::unix::net::UnixStream::connect(path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::ConnectionRefused);
    if refused {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) struct UnixSocketGuard {
    path: std::path::PathBuf,
    device: u64,
    inode: u64,
    /// The user this server runs as.
    pub(crate) owner: u32,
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
            owner: metadata.uid(),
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
    game: GameHandle,
    storage_url: String,
    debug_simulation: bool,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let (listener, _socket_guard) = private_unix_listener(path)?;
    tracing::info!(path = %path.display(), "Desktop-local Unix HTTP/WebSocket server");
    let drain = Arc::new(DesktopDrain::default());
    let router = app_with_desktop_drain(
        world,
        game,
        storage_url,
        debug_simulation,
        Some(drain.clone()),
    )?;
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

/// The engine's link limits, which were tuned on its
/// players' slow China-Tokyo links (32 KiB messages, a second of write time
/// per 32 KiB, a ping every 15 s and a 45 s silence limit).
///
/// The send queue holds as much as a mailbox lane: a burst on a crowded map is
/// a few thousand messages within one frame, and the library's 512 dropped
/// players who were reading normally. A peer that reads nothing is still
/// dropped by the write timeout.
const LINK_LIMITS: engine_net::liveness::Limits = engine_net::liveness::Limits {
    max_outbound_frames: crate::world::mailboxes::LANE_CAPACITY,
    ..engine_net::liveness::Limits::DEFAULT
};

/// XLQY's WebSocket endpoint on the engine's (`engine_net::endpoint`).
struct XlqyEndpoint(AppState);

/// One XLQY connection's state shared by its link and its session.
#[derive(Clone)]
struct XlqyConnection {
    /// Per-recipient i18n at the send boundary: every frame of this
    /// connection is localized for its session's language. Shared with the
    /// writer: `C2sSetLocale` changes the language of every later frame.
    locale: xlqy3_shared::i18n::SessionLocale,
    source_connection_id: String,
}

/// What an admitted upgrade carries into its session.
struct Admission {
    /// Keeps the desktop server from shutting down under the session.
    desktop: Option<Arc<DesktopConnectionGuard>>,
    origin: LoginOrigin,
    backlog: backlog::Backlog,
}

impl engine_net::endpoint::Endpoint for XlqyEndpoint {
    type Ticket = Admission;
    type Context = XlqyConnection;

    async fn admit(&self, headers: &HeaderMap) -> Result<Self::Ticket, Refusal> {
        let state = &self.0;
        if !state.web_origins.allows(headers) {
            return Err(Refusal::new(
                StatusCode::FORBIDDEN,
                "WebSocket origin is not allowed",
            ));
        }
        let world = state.world.clone();
        let restarting = state
            .game
            .run(async move { world.lease().await.restarting })
            .await;
        // No game thread means the process is ending.
        if restarting.unwrap_or(true) {
            return Err(Refusal::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "server is restarting",
            ));
        }
        // A pending upgrade keeps its guard (the engine holds the ticket
        // until the upgrade completes or fails), so shutdown cannot mistake
        // it for an idle server.
        let desktop = match &state.desktop_drain {
            Some(drain) => match drain.register() {
                Some(guard) => Some(guard),
                None => {
                    return Err(Refusal::new(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "desktop server is shutting down",
                    ))
                }
            },
            None => None,
        };
        Ok(Admission {
            desktop,
            origin: crate::login_guard::origin_from_headers(headers),
            backlog: backlog::of_request(),
        })
    }

    async fn open(&self) -> LinkSetup<XlqyConnection> {
        tracing::info!("[ws] new connection");
        let locale = xlqy3_shared::i18n::SessionLocale::default();
        let transform: engine_net::connection::FrameTransform = {
            let locale = locale.clone();
            Arc::new(move |frame| xlqy3_shared::i18n::outbound::localize_frame(locale.get(), frame))
        };
        let world = self.0.world.clone();
        let source_connection_id = self
            .0
            .game
            .run(async move { world.lease().await.register_source_connection() })
            .await
            .unwrap_or_default();
        // The engine's I/O pump owns the socket and transport liveness (see
        // `engine_net::liveness`): a peer that stops reading or answering
        // pings is dropped, which ends the session through its normal save
        // path.
        LinkSetup {
            limits: LINK_LIMITS,
            transform: Some(transform),
            context: XlqyConnection {
                locale,
                source_connection_id,
            },
        }
    }

    /// The whole session is one task on the game thread; the link's socket
    /// stays on the network runtime.
    async fn run(&self, admission: Self::Ticket, connection: XlqyConnection, link: Accepted) {
        let session = run_session(self.0.clone(), admission, connection, link);
        if let Err(error) = self.0.game.run(session).await {
            if error.is_panic() {
                // The engine logs it and closes the socket.
                std::panic::resume_unwind(error.into_panic());
            }
        }
    }

    async fn finish(&self, connection: XlqyConnection) -> bool {
        let world = self.0.world.clone();
        let restarting = self.0.game.run(async move {
            let mut world = world.lease().await;
            world.unregister_source_connection(&connection.source_connection_id);
            // A restart closes with 1012 so the client reconnects quietly.
            world.restarting
        });
        restarting.await.unwrap_or(true)
    }
}

/// One connection from login to its last save, on the game thread.
async fn run_session(
    state: AppState,
    admission: Admission,
    connection: XlqyConnection,
    link: Accepted,
) {
    let Accepted {
        send: mut ws_send,
        recv: mut ws_recv,
        task,
    } = link;
    let world = &state.world;
    let storage_url = &state.storage_url;
    let login = LoginCheck {
        guard: Arc::clone(&state.login_guard),
        origin: admission.origin,
    };
    match login_phase(&mut ws_send, &mut ws_recv, world, storage_url, login).await {
        Err(e) if engine_net::disconnect::is_expected_close(&e) => {
            tracing::info!("[ws] closed before login: {e:#}")
        }
        Err(e) => tracing::warn!("[ws] login: {e:#}"),
        Ok((
            account,
            player,
            revision,
            client_kind,
            locale,
            catalogue_hash,
            inventory_deltas,
            _active_lease,
        )) => {
            // Per-recipient i18n at the send boundary: every frame of
            // this session is localized for its own locale.
            connection.locale.set(locale);
            if let Err(e) = game_loop(
                ws_send,
                ws_recv,
                world.clone(),
                storage_url.clone(),
                account,
                player,
                revision,
                client_kind,
                catalogue_hash,
                inventory_deltas,
                &connection.locale,
                &connection.source_connection_id,
                admission.desktop.as_deref(),
                admission.backlog,
                &task,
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

/// What the phase gate does with `msg` in `phase` ([`crate::commands`]).
pub(super) fn command_handler(
    msg: &xlqy3_shared::models::C2sMsg,
    phase: Phase,
) -> engine_session::lobby::Gate<Handler> {
    engine_session::lobby::gate(&crate::commands::COMMANDS, msg.name(), phase)
}

/// Answer a ping before the session loop runs: the login phase writes
/// straight to the connection.
async fn answer_ping<S: tokio::io::AsyncWriteExt + Unpin>(
    send: &mut S,
    msg: &xlqy3_shared::models::C2sMsg,
    pings: &mut latency_probe::PingLimiter,
) -> anyhow::Result<bool> {
    let mut out = crate::session::Out::new();
    let consumed = latency_probe::consume(&mut out, msg, pings).await?;
    out.deliver(send).await?;
    Ok(consumed)
}

// ── Login phase ───────────────────────────────────────────────────────────────

/// What a successful login carries into character select and the world.
struct LoginAccount {
    account: String,
    client_kind: xlqy3_shared::models::ClientKind,
    locale: xlqy3_shared::i18n::Locale,
    /// The catalogue asset the client holds (appended login field; 0 for
    /// older clients, which then get the in-band catalogue).
    catalogue_hash: u64,
    inventory_deltas: bool,
    active_lease: ActiveSessionLease,
}

/// XLQY's login and character-select phases on the engine's lobby loop
/// (`engine_session::lobby`): the engine gates each command by phase, this
/// answers it. Replies go straight to the connection.
struct XlqyLobby<'a, S, R> {
    send: &'a mut S,
    recv: &'a mut R,
    world: &'a SharedWorld,
    storage_url: &'a str,
    check: LoginCheck,
    pings: latency_probe::PingLimiter,
}

/// The password and concurrent-IP limits of one connection.
#[derive(Clone)]
struct LoginCheck {
    guard: Arc<LoginGuard>,
    origin: LoginOrigin,
}

impl LoginCheck {
    /// [`crate::session::login_step`] behind the limits of
    /// [`crate::login_guard`]; only password logins are counted.
    async fn login_step(
        &self,
        msg: xlqy3_shared::models::C2sMsg,
        world: &SharedWorld,
        storage_url: &str,
    ) -> anyhow::Result<crate::session::LoginStep> {
        use crate::session::{login_step, LoginStep};
        let xlqy3_shared::models::C2sMsg::Login { account, .. } = &msg else {
            return login_step(msg, world, storage_url).await;
        };
        let account = db::normalize_account(account.trim());
        if !db::valid_account_name(&account) {
            return login_step(msg, world, storage_url).await;
        }
        let attempt = match self
            .guard
            .begin(self.origin, &account, std::time::Instant::now())
        {
            Ok(attempt) => attempt,
            Err(wait) => {
                tracing::info!(account = %account, wait = wait.as_secs(), "login refused: too many wrong passwords");
                return Ok(LoginStep::Refused(S2cMsg::LoginFail {
                    reason: crate::login_guard::wait_message(wait),
                }));
            }
        };
        let step = login_step(msg, world, storage_url).await;
        match &step {
            // The attempt already counts as a wrong password.
            Ok(LoginStep::WrongPassword(_)) => {}
            Ok(LoginStep::Authenticated { .. }) => self.guard.succeeded(attempt),
            _ => self.guard.not_checked(attempt),
        }
        step
    }
}

impl<S, R> engine_session::lobby::Lobby for XlqyLobby<'_, S, R>
where
    S: tokio::io::AsyncWriteExt + Unpin + Send,
    R: tokio::io::AsyncReadExt + Unpin + Send,
{
    type Command = xlqy3_shared::models::C2sMsg;
    type Handler = Handler;
    type Account = LoginAccount;
    type Selection = (PlayerState, i64);

    async fn next_frame(&mut self) -> anyhow::Result<Vec<u8>> {
        session_guard::read_frame_within(self.recv).await
    }

    fn decode(&mut self, frame: &[u8]) -> anyhow::Result<Self::Command> {
        decode_c2s(frame)
    }

    fn name(command: &Self::Command) -> &'static str {
        command.name()
    }

    async fn login(
        &mut self,
        handler: Handler,
        msg: Self::Command,
        frame: &[u8],
    ) -> anyhow::Result<LoginStep<LoginAccount, Self::Selection>> {
        match handler {
            Handler::Ping => {
                answer_ping(self.send, &msg, &mut self.pings).await?;
                return Ok(LoginStep::Continue);
            }
            Handler::RevokeResume => {
                revoke_remembered_login(&msg, self.storage_url).await;
                return Ok(LoginStep::Continue);
            }
            Handler::Login => {}
            _ => return Ok(LoginStep::Continue),
        }
        let catalogue_hash = xlqy3_shared::catalogue_asset::requested_hash(frame);
        let (world, storage_url) = (self.world, self.storage_url);
        // Login and Register share one source-order check for every transport.
        let (account, client_kind, locale, issue_resume_token) =
            match self.check.login_step(msg, world, storage_url).await? {
                crate::session::LoginStep::Authenticated {
                    account,
                    client_kind,
                    locale,
                    issue_resume_token,
                } => (account, client_kind, locale, issue_resume_token),
                crate::session::LoginStep::Refused(reply)
                | crate::session::LoginStep::WrongPassword(reply) => {
                    write_frame(self.send, &encode_s2c(&reply)).await?;
                    return Ok(LoginStep::Continue);
                }
                crate::session::LoginStep::Ignored => return Ok(LoginStep::Continue),
            };
        // Enforce per-IP concurrent account cap (max 3 distinct accounts per IP).
        let active_lease = match self
            .check
            .guard
            .acquire_active_session(self.check.origin, &account)
        {
            Ok(lease) => lease,
            Err(active) => {
                tracing::info!(
                    account = %account,
                    active_from_ip = active,
                    limit = crate::login_guard::MAX_CONCURRENT_ACCOUNTS_PER_IP,
                    "login refused: per-IP concurrent account limit reached"
                );
                write_frame(
                    self.send,
                    &encode_s2c(&S2cMsg::LoginFail {
                        reason: crate::login_guard::ip_limit_message(),
                    }),
                )
                .await?;
                return Ok(LoginStep::Continue);
            }
        };
        if let Some(ip) = self.check.origin.ip_string() {
            tracing::info!(
                account = %account,
                active_from_ip = active_lease.active_accounts(),
                "account login"
            );
            let storage_url = storage_url.to_owned();
            let account_copy = account.clone();
            let world_copy = world.clone();
            tokio::spawn(async move {
                let ip_for_db = ip.clone();
                let acct_for_db = account_copy.clone();
                let ips = tokio::task::spawn_blocking(move || {
                    if let Err(err) =
                        db::record_account_login_ip(&storage_url, &acct_for_db, &ip_for_db)
                    {
                        tracing::warn!(account = %acct_for_db, error = %err, "record account login IP failed");
                    }
                    let mut loaded = db::load_account_login_ips(&storage_url, &acct_for_db)
                        .unwrap_or_default();
                    if !loaded.iter().any(|existing| existing == &ip_for_db) {
                        loaded.push(ip_for_db);
                    }
                    loaded
                })
                .await
                .unwrap_or_else(|_| vec![ip]);
                world_copy
                    .lease()
                    .await
                    .record_account_login_ips(&account_copy, ips);
            });
        }
        // Off the async workers: SQLite may wait on another writer.
        let chars = {
            let (storage_url, account) = (storage_url.to_owned(), account.clone());
            tokio::task::spawn_blocking(move || db::list_chars(&storage_url, &account)).await??
        };
        write_frame(self.send, &encode_s2c(&S2cMsg::LoginOk { chars })).await?;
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
                    write_frame(self.send, &xlqy3_shared::resume::token_frame(&token)).await?
                }
                Err(error) => tracing::warn!(account = %account, "resume token: {error:#}"),
            }
        }
        Ok(LoginStep::Authenticated(LoginAccount {
            account,
            client_kind,
            locale,
            catalogue_hash,
            inventory_deltas: xlqy3_shared::inventory_sync::requested(frame),
            active_lease,
        }))
    }

    async fn select(
        &mut self,
        login: &LoginAccount,
        handler: Handler,
        msg: Self::Command,
    ) -> anyhow::Result<SelectStep<Self::Selection>> {
        match handler {
            Handler::Ping => {
                answer_ping(self.send, &msg, &mut self.pings).await?;
                return Ok(SelectStep::Continue);
            }
            Handler::RevokeResume => {
                revoke_remembered_login(&msg, self.storage_url).await;
                return Ok(SelectStep::Continue);
            }
            Handler::Lobby => {}
            _ => return Ok(SelectStep::Continue),
        }
        let result = crate::session::handle_authenticated_lobby(
            self.world,
            self.storage_url,
            &login.account,
            msg,
        )
        .await?;
        for reply in result.replies {
            write_frame(self.send, &encode_s2c(&reply)).await?;
        }
        Ok(match result.selected {
            Some(loaded) => SelectStep::Selected((loaded.player, loaded.revision)),
            None => SelectStep::Continue,
        })
    }
}

async fn login_phase<S, R>(
    send: &mut S,
    recv: &mut R,
    world: &SharedWorld,
    storage_url: &str,
    check: LoginCheck,
) -> anyhow::Result<(
    String,
    PlayerState,
    i64,
    xlqy3_shared::models::ClientKind,
    xlqy3_shared::i18n::Locale,
    u64,
    bool,
    ActiveSessionLease,
)>
where
    S: tokio::io::AsyncWriteExt + Unpin + Send,
    R: tokio::io::AsyncReadExt + Unpin + Send,
{
    let mut lobby = XlqyLobby {
        send,
        recv,
        world,
        storage_url,
        check,
        pings: latency_probe::PingLimiter::new(),
    };
    match engine_session::lobby::run(&mut lobby, &crate::commands::COMMANDS).await? {
        Admitted::Play(login, (player, revision)) => Ok((
            login.account,
            player,
            revision,
            login.client_kind,
            login.locale,
            login.catalogue_hash,
            login.inventory_deltas,
            login.active_lease,
        )),
        // XLQY's hooks never end the connection themselves.
        Admitted::Left => Err(anyhow!("the lobby ended the connection")),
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
    inventory_deltas: bool,
    session_locale: &xlqy3_shared::i18n::SessionLocale,
    source_connection_id: &str,
    desktop_guard: Option<&DesktopConnectionGuard>,
    backlog: backlog::Backlog,
    session_task: &std::sync::OnceLock<tokio::task::AbortHandle>,
) -> anyhow::Result<()>
where
    S: tokio::io::AsyncWriteExt + Unpin + Send + 'static,
    R: tokio::io::AsyncReadExt + Unpin + Send + 'static,
{
    let locale = session_locale.get();
    let (simulation_clock, debug_simulation) = {
        let world = world.lease().await;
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
        .lease()
        .await
        .owners
        .linked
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
    let later_rx = match crate::session::take_later_receiver(
        &world,
        &account,
        &player,
        &session_token,
    )
    .await
    {
        Ok(receiver) => receiver,
        Err(error) => {
            crate::session::unregister_online_player(&world, &account, &player, &session_token)
                .await;
            return Err(error);
        }
    };
    // Map events come from the world (stage 3c), on this lane.
    let Some(map_event_rx) = world
        .lease()
        .await
        .mailboxes
        .map_events
        .take_receiver(&player.name)
    else {
        crate::session::unregister_online_player(&world, &account, &player, &session_token).await;
        anyhow::bail!("map event receiver already taken");
    };
    let mut channels = crate::session::SessionChannels {
        npc_hit_rx: ownership.npc_hit_rx,
        combat_reward_rx: ownership.combat_reward_rx,
        gold_update_rx: ownership.gold_update_rx,
        remote_recall_rx: ownership.remote_recall_rx,
        friend_list_rx,
        session_message_rx: ownership.session_message_rx,
        later_rx,
        map_event_rx,
    };
    let source_connection_associated = world
        .lease()
        .await
        .associate_source_connection(source_connection_id, &player.name);
    debug_assert!(
        source_connection_associated,
        "authenticated source connection must remain registered",
    );
    let (mut inbound_frames, inbound_reader_task) = xlqy3_shared::codec::spawn_frame_reader(recv);
    let hooks = {
        let data = world.data().await;
        crate::session::loop_hooks::SessionLoopHooks::new(&mut player, &data, &storage_url).await
    };
    let mut loop_hooks = match hooks {
        Ok(hooks) => hooks,
        Err(error) => {
            inbound_reader_task.abort();
            crate::session::unregister_online_player(&world, &account, &player, &session_token)
                .await;
            return Err(error);
        }
    };
    // A takeover that the loop does not answer (a handler stuck in an await)
    // is forced: the body below is dropped wherever it waits, and the normal
    // save/leave path after it runs with this session's own state.
    let mut taken_over = false;
    let session_body = Box::pin(async {
        let initial_view;
        {
            let now_ms = world.simulation_clock().unix_time_ms();
            world
                .lease()
                .await
                .v3
                .sync_player_titles(&mut player, now_ms);
        }
        let (initial_npcs, initial_items, initial_pk_mode, mut map_rx, initial_poses) = {
            let mut w = world.lease().await;
            if let Some(online) = w.online.get_mut(&player.name) {
                online.active_title.clone_from(&player.active_title);
                online.active_title_tier = player.active_title_tier;
                online.title_bonuses = player.title_bonuses;
            }
            w.ensure_map_populated(&player.map);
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
        let portals = world
            .lease()
            .await
            .data
            .source_portals
            .portal_markers(&player.map);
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
            let world = world.lease().await;
            let convo_msg = world
                .task_dialogues
                .get(&player.name)
                .and_then(|s| s.pending_message());
            let convo = convo_msg.as_ref().and_then(crate::snapshot::dialogue_convo);
            (
                crate::login_catalogue::frame_for_session(&world, locale, catalogue_hash),
                crate::snapshot::encode_world_snapshot(
                    &player,
                    &initial_npcs,
                    convo.as_ref(),
                    &world.data,
                    &world.data.source_portals.portal_markers(&player.map),
                ),
            )
        };
        if let Some(catalogue) = catalogue {
            write_frame(&mut send, &catalogue).await?;
        }
        write_frame(&mut send, &login_snapshot).await?;
        if let Some(nearby) = login_nearby::after_snapshot(&player, &initial_npcs, &initial_items) {
            write_frame(&mut send, &encode_s2c(&nearby)).await?;
        }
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
        let mut motion_plans = crate::session::Out::new();
        crate::session::loop_hooks::write_entry_motion_plans(
            &world,
            &player,
            &mut motion_plans,
            &enter_map,
        )
        .await?;
        motion_plans.deliver(&mut send).await?;
        write_frame(
            &mut send,
            &encode_s2c(
                &crate::session::spawn_effect::publish_login_spawn_effect(&player, &world).await,
            ),
        )
        .await?;
        // Sync PK mode, honor_v2, and any active 24h feud lock right on login.
        if player.pk != crate::social::PK_MODE_PEACE
            || player.honor_v2 > 0
            || crate::social::is_feud_locked(&player)
        {
            let pk_rules = world.open().data.pk_rules;
            write_frame(&mut send, &encode_s2c(&pk_rules.pk_update_msg(&player))).await?;
        }
        // Every typed domain projection must follow the initial baseline. The
        // WASM client deliberately fails closed when an incremental event
        // arrives before its WorldSnapshot; sending these first used to make
        // the later baseline erase warehouse/currency state during login.
        write_frame(&mut send, &encode_s2c(&state_update(&player, &world).await)).await?;
        write_frame(
            &mut send,
            &encode_s2c(&crate::session::attr_update(&player, &world).await),
        )
        .await?;
        let mut state_link = StateLink::to(backlog);
        state_link.bag = xlqy3_shared::inventory_sync::InventoryLink::new(inventory_deltas);
        let baseline = state_link
            .bag
            .send(
                S2cMsg::Inventory {
                    inv: player.inventory.clone(),
                    gold: player.gold,
                    store_gold: player.store_gold,
                    item_gold: player.item_gold,
                    cloth_appearance: player.cloth_appearance,
                    weapon_appearance: player.weapon_appearance,
                },
                false,
            )
            .expect("first inventory frame");
        write_frame(&mut send, &baseline).await?;
        write_frame(
            &mut send,
            &encode_s2c(&S2cMsg::SkillList {
                skills: player.skills.clone().into_inner(),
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
        // The data reference ends with the snapshot: one held for the whole
        // connection keeps `World::try_data_mut` (debug tools) failing.
        let task_snapshot = {
            let data = world.data().await;
            crate::session::loop_hooks::task_snapshot(&player, &data, simulation_clock.as_ref())
        };
        write_frame(&mut send, &encode_s2c(&task_snapshot)).await?;
        let assistant_snapshot = {
            let mut world = world.lease().await;
            let runtime = world
                .assistant_runtimes
                .entry(player.name.clone())
                .or_default();
            crate::assistant::snapshot(runtime, &player.assistant_profile)
        };
        write_frame(&mut send, &encode_s2c(&assistant_snapshot)).await?;
        // 邮箱: the full status, so the HUD button blinks for waiting rewards.
        player
            .mailbox
            .prune(world.simulation_clock().unix_time_ms() as i64);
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
        let effect_tick_deadline =
            crate::session::next_effect_tick_deadline(&world, simulation_clock.as_ref()).await;
        let assistant_tick_deadline =
            simulation_clock.now() + std::time::Duration::from_millis(100);
        if debug_simulation {
            let mut world = world.lease().await;
            world.debug_assistant_poll_phase.insert(
                player.name.clone(),
                crate::world::DebugAssistantPollPhase {
                    session_token: session_token.clone(),
                    last_poll_ms: None,
                    next_deadline: assistant_tick_deadline,
                },
            );
        }
        // The view rests in the world between handlers (stage 3c): each handler
        // takes it and puts it back (`turn::begin`).
        crate::world::start_view(&world, &player, &mut visibility, &mut map_rx).await;
        let inbound_idle = session_guard::inbound_idle_timeout(&player.name);
        let mut handler = session_handler::XlqySession {
            world: &world,
            storage_url: &storage_url,
            account: &account,
            session_token: &session_token,
            session_locale,
            takeover: &takeover,
            player: &mut player,
            seen: Default::default(),
            revision: &mut revision,
            visibility: &mut visibility,
            loop_hooks: &mut loop_hooks,
            taken_over: &mut taken_over,
            resource_limiter: resource_requests::ResourceRequestLimiter::new(),
            ping_limiter: latency_probe::PingLimiter::new(),
            simulation_clock: simulation_clock.clone(),
            debug_simulation,
            assistant_tick_deadline,
            effect_tick_deadline,
            dialogue_timer_epoch: 0,
            source_sleep_deadline: None,
            screen_fade_deadline: None,
            fires_at: [None; 4],
            idle_timers: Default::default(),
            v3_state: state_link,
            activity: crate::activity_log::Presence::new(),
        };
        let driven = Box::pin(engine_session::drive(
            &mut handler,
            &mut send,
            &mut map_rx,
            engine_session::Sources {
                frames: &mut inbound_frames,
                events: &mut channels,
                takeover: &takeover,
                clock: simulation_clock.as_ref(),
                idle: inbound_idle,
            },
        ))
        .await;
        // The operator log's last line of this session, however it ended.
        let last_presence = handler
            .activity
            .finish(handler.player, std::time::Instant::now());
        crate::activity_log::log(&last_presence);
        driven?;
        Ok::<(), anyhow::Error>(())
    });
    let session_result = tokio::select! {
        biased;
        result = session_body => result,
        _ = takeover.forced() => Err(anyhow::Error::new(engine_net::disconnect::ForcedRelease)),
    };
    let forced_release = session_result
        .as_ref()
        .is_err_and(|error| error.is::<engine_net::disconnect::ForcedRelease>());
    if forced_release {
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
    // Every exit path, including a write error, retires the delayed item use.
    loop_hooks.retire_on_disconnect(&world, &mut player).await;
    // Another player may have changed the character since its last turn.
    crate::session::world_job::turn::refresh(
        &world,
        &mut player,
        &mut Default::default(),
        &mut revision,
    );
    if debug_simulation {
        let mut world = world.lease().await;
        if world
            .debug_assistant_poll_phase
            .get(&player.name)
            .is_some_and(|poll| poll.session_token == session_token)
        {
            world.debug_assistant_poll_phase.remove(&player.name);
        }
    }
    // A newer login took the account over (stage 3a): park the character
    // for it instead of saving it here and loading it there; selecting the
    // character again rebinds it, anything else saves and releases it.
    // A session that had to be forced is saved instead.
    if taken_over && !forced_release {
        match crate::session::transition_connected_to_managed(
            &world,
            &storage_url,
            &account,
            player.clone(),
            revision,
            &session_token,
            channels.combat_reward_rx,
            channels.remote_recall_rx,
            std::time::Instant::now() + crate::session::TAKEOVER_DETACH_GRACE,
        )
        .await
        {
            Ok(()) => {
                session_result?;
                tracing::info!("[ws] '{}' waits for the newer login", player.name);
                return Ok(());
            }
            Err(error) => {
                tracing::warn!(
                    "[ws] '{}' could not wait for the newer login: {error}",
                    player.name
                );
            }
        }
    }
    let save_result = crate::session::save_and_unregister_online_player(
        &world,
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
mod delay_tests {
    use axum::serve::Listener;

    #[tokio::test]
    async fn a_connection_sends_small_frames_at_once() {
        // Arrange
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut listener = super::backlog::Connections(listener);

        // Act
        let _client = tokio::net::TcpStream::connect(address).await.unwrap();
        let (stream, _) = listener.accept().await;

        // Assert
        assert!(stream.nodelay().unwrap());
    }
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

    #[tokio::test]
    async fn recovers_from_a_poisoned_state_mutex_without_panicking() {
        // Arrange: intentionally poison the internal mutex from another thread.
        let drain = Arc::new(DesktopDrain::default());
        let poisoned = Arc::clone(&drain);
        let _ = std::thread::spawn(move || {
            let _guard = poisoned.state.lock().unwrap();
            panic!("intentional poison");
        })
        .join();
        assert!(drain.state.is_poisoned());

        // Act
        let guard = drain.register().expect("register survives poison");
        guard.admitted();
        guard.saved();
        drain.begin_shutdown();
        drop(guard);
        let result = drain.wait_for_saved_sessions().await;

        // Assert
        assert!(result.is_ok());
    }
}

const DIAG_LOG_RETENTION_SECS: u64 = 14 * 24 * 3600;
const DIAG_LOG_MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn attach_diag_cors(
    state: &AppState,
    req_headers: &HeaderMap,
    resp_headers: &mut HeaderMap,
) {
    if state.web_origins.allows(req_headers) {
        if let Some(origin) = req_headers.get(header::ORIGIN).cloned() {
            resp_headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            resp_headers.insert(
                header::VARY,
                axum::http::HeaderValue::from_static("Origin"),
            );
        }
    }
    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        axum::http::HeaderValue::from_static("POST, OPTIONS"),
    );
    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        axum::http::HeaderValue::from_static(
            "Content-Type, Content-Encoding, X-Diag-Request-Id, X-Diag-Token, X-Diag-Client",
        ),
    );
}

async fn diag_log_cors_preflight(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let mut resp = StatusCode::NO_CONTENT.into_response();
    attach_diag_cors(&state, &headers, resp.headers_mut());
    resp
}

fn sanitize_diag_segment(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.len() > 96 {
        return None;
    }
    if raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(raw.to_owned())
    } else {
        None
    }
}

fn ensure_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}

fn persist_diag_log_bundle(
    root: &std::path::Path,
    request_id: &str,
    character: &str,
    client_kind: &str,
    is_gzip: bool,
    payload: &[u8],
    now: std::time::SystemTime,
) -> Result<std::path::PathBuf> {
    let safe_id = sanitize_diag_segment(request_id).ok_or_else(|| anyhow!("invalid request_id"))?;
    let date_dir = chrono::DateTime::<chrono::Utc>::from(now)
        .format("%Y-%m-%d")
        .to_string();
    ensure_private_dir(root)?;
    let target_dir = root.join(date_dir);
    ensure_private_dir(&target_dir)?;
    let ext = if is_gzip { "log.gz" } else { "log" };
    let final_path = target_dir.join(format!("{safe_id}.{ext}"));
    let tmp_path = target_dir.join(format!(".{safe_id}.{ext}.tmp"));
    write_private_file(&tmp_path, payload)?;
    std::fs::rename(&tmp_path, &final_path)?;

    let meta_path = target_dir.join(format!("{safe_id}.meta.txt"));
    let meta = format!(
        "request_id={safe_id}\ncharacter={character}\nclient={client_kind}\nbytes={}\ngzip={is_gzip}\n",
        payload.len()
    );
    let _ = write_private_file(&meta_path, meta.as_bytes());

    let _ = prune_diag_log_dir(root, now, DIAG_LOG_RETENTION_SECS, DIAG_LOG_MAX_TOTAL_BYTES);
    Ok(final_path)
}

fn prune_diag_log_dir(
    root: &std::path::Path,
    now: std::time::SystemTime,
    retention_secs: u64,
    max_total_bytes: u64,
) -> Result<()> {
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = Vec::new();
    let mut day_dirs: Vec<std::path::PathBuf> = Vec::new();
    let cutoff = now
        .checked_sub(std::time::Duration::from_secs(retention_secs))
        .unwrap_or(std::time::UNIX_EPOCH);
    let Ok(day_entries) = std::fs::read_dir(root) else {
        return Ok(());
    };
    for day in day_entries.flatten() {
        let day_path = day.path();
        if !day_path.is_dir() {
            continue;
        }
        day_dirs.push(day_path.clone());
        let Ok(items) = std::fs::read_dir(&day_path) else {
            continue;
        };
        for item in items.flatten() {
            let p = item.path();
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if modified < cutoff {
                let _ = std::fs::remove_file(&p);
            } else {
                files.push((modified, meta.len(), p));
            }
        }
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    for (_, len, path) in files {
        if total <= max_total_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
    for day_path in day_dirs {
        let _ = std::fs::remove_dir(&day_path);
    }
    Ok(())
}

async fn diag_log_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    let mut resp = diag_log_upload_inner(&state, &headers, body).await;
    attach_diag_cors(&state, &headers, resp.headers_mut());
    resp
}

async fn diag_log_upload_inner(
    state: &AppState,
    headers: &HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    let Some(root) = std::env::var_os("XLQY_DIAG_LOG_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let req_id = headers
        .get("x-diag-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let token = headers
        .get("x-diag-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    if sanitize_diag_segment(&req_id).is_none() || token.is_empty() {
        return (StatusCode::BAD_REQUEST, "missing diag headers").into_response();
    }
    if body.is_empty() || body.len() > crate::diag_log::HARD_MAX_BYTES as usize {
        return (StatusCode::PAYLOAD_TOO_LARGE, "payload out of bounds").into_response();
    }
    let is_gzip = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("gzip"));
    if is_gzip && (body.len() < 2 || body[0] != 0x1f || body[1] != 0x8b) {
        return (StatusCode::BAD_REQUEST, "invalid gzip payload").into_response();
    }
    let client_kind = headers
        .get("x-diag-client")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| sanitize_diag_segment(v.trim()))
        .unwrap_or_else(|| "unknown".to_owned());

    let now_ms = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0);
    let body_len = body.len();
    let req_id_check = req_id.clone();
    let world = state.world.clone();
    let entry = match state
        .game
        .run(async move {
            world
                .open()
                .diag_logs
                .consume_upload(&req_id_check, &token, body_len, now_ms)
        })
        .await
    {
        Ok(Ok(entry)) => entry,
        Ok(Err(_)) => return (StatusCode::UNAUTHORIZED, "rejected").into_response(),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };

    let character = entry.character.clone();
    let saved = tokio::task::spawn_blocking(move || {
        persist_diag_log_bundle(
            &root,
            &req_id,
            &character,
            &client_kind,
            is_gzip,
            &body,
            std::time::SystemTime::now(),
        )
    })
    .await;

    match saved {
        Ok(Ok(_path)) => {
            tracing::info!(
                target: "xlqy_audit",
                event = "diag_log_uploaded",
                request_id = %entry.request_id,
                character = %entry.character,
                bytes = body_len,
                gzip = is_gzip,
                "stored client diagnostic log bundle"
            );
            (StatusCode::OK, "ok").into_response()
        }
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "storage error").into_response(),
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
mod diag_log_storage_tests {
    use super::{persist_diag_log_bundle, prune_diag_log_dir};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("xq-diag-log-{label}-{}-{unique}", std::process::id()))
    }

    #[cfg(unix)]
    #[test]
    fn diag_log_bundle_sets_0700_dirs_and_0600_files() {
        use std::os::unix::fs::PermissionsExt;

        let root = unique_temp_dir("perms");
        let now = SystemTime::now();
        let saved = persist_diag_log_bundle(
            &root,
            "diag-1000-abcdef",
            "TestHero",
            "desktop",
            false,
            b"diagnostic payload",
            now,
        )
        .expect("persist bundle");
        let day_dir = saved.parent().expect("date parent dir");
        let meta_path = day_dir.join("diag-1000-abcdef.meta.txt");

        assert_eq!(std::fs::metadata(&root).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(day_dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&meta_path).unwrap().permissions().mode() & 0o777, 0o600);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn diag_log_prune_removes_empty_parent_directories_after_expiry_and_eviction() {
        let root = unique_temp_dir("prune");
        let now = SystemTime::now();
        let old_dir = root.join("2026-01-01");
        let keep_dir = root.join("2026-12-31");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&keep_dir).unwrap();
        std::fs::write(old_dir.join("diag-old.log"), b"expired").unwrap();
        std::fs::write(keep_dir.join("diag-keep.log"), b"fresh").unwrap();

        // When retention is 0 and `future` is ahead of file mtimes, everything expires
        // and both empty parent date directories are removed.
        let future = now + Duration::from_secs(60);
        prune_diag_log_dir(&root, future, 10, 1024).expect("prune expired");
        assert!(!old_dir.exists(), "expired date directory should be removed");
        assert!(!keep_dir.exists(), "expired date directory should be removed");

        // Size-cap eviction removing all files in a day dir also prunes that empty dir.
        let cap_dir = root.join("2026-12-30");
        std::fs::create_dir_all(&cap_dir).unwrap();
        std::fs::write(cap_dir.join("diag-big.log"), vec![b'x'; 256]).unwrap();
        prune_diag_log_dir(&root, now, 3600, 10).expect("prune over cap");
        assert!(!cap_dir.exists(), "size-evicted empty date directory should be removed");

        let _ = std::fs::remove_dir_all(&root);
    }
}
