//! Browser-free desktop adapter for the existing Bevy client.

pub(crate) mod audio;
mod connection;
pub(crate) mod desktop_shell;
mod endpoints;
pub(crate) mod file_dialogs;
pub mod form_post;
mod framing;
pub mod guide_page;
mod inbound;
pub(crate) mod local_assets;
mod perf_probe;
mod resources;
mod screenshot_probe;
#[cfg(feature = "stage")]
pub(crate) mod stage;
pub(crate) mod window_state;

use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use connection::{ConnectionStatus, NativeConnection};
use xlqy_desktop_shell::StoredValue;

use super::{ConnStatus, Vec2};

enum ActiveConnection {
    WebSocket(NativeConnection),
}

impl ActiveConnection {
    fn status(&self) -> ConnectionStatus {
        match self {
            Self::WebSocket(connection) => connection.status(),
        }
    }

    fn last_frame_age(&self) -> Option<std::time::Duration> {
        match self {
            Self::WebSocket(connection) => connection.last_frame_age(),
        }
    }

    fn send(&self, payload: &[u8]) -> Result<(), &'static str> {
        match self {
            Self::WebSocket(connection) => connection.send(payload),
        }
    }

    fn close(&self) {
        match self {
            Self::WebSocket(connection) => connection.close(),
        }
    }
}

static CONNECTION: LazyLock<Mutex<Option<ActiveConnection>>> = LazyLock::new(|| Mutex::new(None));

static PACKAGE_ASSETS: LazyLock<Result<Option<Arc<local_assets::PackageAssets>>, String>> =
    LazyLock::new(|| {
        let Some(root) = desktop_shell::assets_directory()
            .map(Into::into)
            .or_else(|| std::env::var_os("XLQY_NATIVE_ASSETS_ROOT"))
        else {
            return Ok(None);
        };
        if root.is_empty() {
            return Err("XLQY_NATIVE_ASSETS_ROOT must name the assets directory".into());
        }
        let package = local_assets::PackageAssets::from_entries(
            Path::new(&root),
            crate::package_assets::PACKAGE_ASSET_ENTRIES,
        )
        .map_err(|error| format!("XLQY_NATIVE_ASSETS_ROOT: {error}"))?;
        Ok(Some(Arc::new(package)))
    });

/// Start the desktop shell (or check the scripted test mode's variables).
pub fn validate_startup() -> Result<(), String> {
    desktop_shell::start();
    // This is the thread that plays the game (docs/design/native-desktop.md).
    xlqy_desktop_shell::raise_this_thread();
    let endpoints = endpoints::configured().map_err(str::to_owned)?;
    let package = PACKAGE_ASSETS.as_ref().map_err(Clone::clone)?;
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut local_transport = false;
    #[cfg(unix)]
    {
        local_transport |= endpoints.unix_socket.is_some();
    }
    require_asset_source(local_transport, package.is_some(), &endpoints.asset_base)
}

/// Every mode needs somewhere to render sprites from: the local package, or
/// (plain HTTP mode only) an explicit static asset origin. The game server
/// serves no assets, so there is no fallback to it.
fn require_asset_source(
    local_transport: bool,
    has_package: bool,
    asset_base: &str,
) -> Result<(), String> {
    if has_package {
        return Ok(());
    }
    if local_transport {
        return Err("Steam or private-socket mode requires XLQY_NATIVE_ASSETS_ROOT".into());
    }
    if asset_base.is_empty() {
        return Err(
            "set XLQY_NATIVE_ASSETS_ROOT (local package) or XLQY_NATIVE_ASSET_BASE; \
             the game server serves no assets"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod asset_source_tests {
    use super::require_asset_source;

    #[test]
    fn http_mode_without_package_or_asset_origin_fails_closed() {
        // Arrange
        let (local_transport, has_package, asset_base) = (false, false, "");

        // Act
        let result = require_asset_source(local_transport, has_package, asset_base);

        // Assert
        assert!(result.unwrap_err().contains("serves no assets"));
    }

    #[test]
    fn explicit_asset_origin_or_package_is_accepted() {
        // Arrange
        let origin = "https://cdn.example/game";

        // Act
        let with_origin = require_asset_source(false, false, origin);
        let with_package = require_asset_source(true, true, "");

        // Assert
        assert!(with_origin.is_ok());
        assert!(with_package.is_ok());
    }
}

/// Register the `xlqy` Bevy source: the local package when one is
/// configured, otherwise the same relative files on the static asset origin.
/// Generated actor frames are rendered in-process either way.
pub fn register_package_asset_source(app: &mut bevy::prelude::App) {
    if let Ok(Some(package)) = PACKAGE_ASSETS.as_ref() {
        local_assets::register_bevy_source(app, Arc::clone(package) as _);
        return;
    }
    let Ok(endpoints) = endpoints::configured() else {
        return;
    };
    match local_assets::HttpPackage::new(&endpoints.asset_base) {
        Ok(package) => local_assets::register_bevy_source(app, Arc::new(package)),
        Err(error) => eprintln!("xlqy package source unavailable: {error}"),
    }
}

pub fn install_screenshot_probe(app: &mut bevy::prelude::App) -> Result<bool, String> {
    perf_probe::install(app);
    #[cfg(feature = "stage")]
    stage::install(app)?;
    screenshot_probe::install(app)
}

pub fn install_package_egui_loader(context: &bevy_egui::egui::Context) -> std::io::Result<()> {
    if let Ok(Some(package)) = PACKAGE_ASSETS.as_ref() {
        local_assets::register_egui_bytes_loader(context, Arc::clone(package))?;
    }
    Ok(())
}

/// The browser asset stream's counters; native reads the package directly,
/// so the render report's `asset_stream` is null.
pub fn asset_stream_report() -> Option<()> {
    None
}

/// Read a likely-next map ahead (a portal destination, a teleport item).
pub fn prefetch_map(name: &str) {
    resources::prefetch_map(name);
}

pub fn server_http_base() -> &'static str {
    endpoints::configured()
        .map(|endpoints| endpoints.http_base.as_str())
        .unwrap_or("")
}

pub fn static_asset_base() -> &'static str {
    if package_assets_enabled() {
        return "xlqy://static";
    }
    endpoints::configured()
        .map(|endpoints| endpoints.asset_base.as_str())
        .unwrap_or("")
}

pub fn package_assets_enabled() -> bool {
    matches!(PACKAGE_ASSETS.as_ref(), Ok(Some(_)))
}

pub fn initialize_browser() {}

/// Automated runs log straight in (the Electron shell's variables).
pub fn startup_credentials() -> Option<(String, String, String)> {
    Some((
        std::env::var("XLQY_TEST_ACCOUNT").ok()?,
        std::env::var("XLQY_TEST_PASSWORD").unwrap_or_else(|_| "test-pass".into()),
        std::env::var("XLQY_TEST_CHAR").ok()?,
    ))
}

pub fn remembered_account() -> Option<String> {
    desktop_shell::load(StoredValue::Account)
}

pub fn set_remembered_account(account: Option<&str>) {
    desktop_shell::store(StoredValue::Account, account);
}

/// A file of the local package by its `xlqy://` reference.
fn read_package_uri(uri: &str) -> Option<Vec<u8>> {
    PACKAGE_ASSETS.as_ref().ok()?.as_ref()?.read_uri(uri).ok()
}

pub fn connect(account: String, password: String, character: Option<String>) {
    disconnect();
    inbound::begin_connection(character);
    let Ok(endpoints) = endpoints::configured() else {
        super::SESSION_INBOX
            .lock()
            .unwrap()
            .push(xlqy_app::SessionEvent::ConnectionLost);
        return;
    };
    // A reconnect keeps the last world on screen (`runtime::reconnect`).
    if let Some(world) = super::FBS_WORLD.lock().unwrap().as_mut() {
        world.motion_versions.clear();
    }
    super::MOVEMENT_TRANSPORT_INBOX
        .lock()
        .unwrap()
        .push(super::MovementTransportEvent::Typed(
            xlqy_core::ActorMotionEvent::Reset,
        ));
    #[cfg(unix)]
    if let Some(socket) = &endpoints.unix_socket {
        *CONNECTION.lock().unwrap() = Some(ActiveConnection::WebSocket(
            NativeConnection::connect_unix(socket.clone(), account, password),
        ));
        return;
    }
    *CONNECTION.lock().unwrap() = Some(ActiveConnection::WebSocket(NativeConnection::connect(
        endpoints.ws_url.clone(),
        account,
        password,
    )));
}

/// Native builds own their window: returning false asks the caller to exit
/// the app after a 退出游戏 logout.
pub fn close_app_window() -> bool {
    false
}

pub fn disconnect() {
    if let Some(connection) = CONNECTION.lock().unwrap().take() {
        connection.close();
    }
    crate::runtime::latency::reset();
    resources::socket_paths::clear();
}

pub fn conn_display() -> ConnStatus {
    resources::socket_paths::expire();
    let current = CONNECTION.lock().unwrap();
    let Some(connection) = current.as_ref() else {
        return ConnStatus::Lost;
    };
    match connection.status() {
        ConnectionStatus::Lost => ConnStatus::Lost,
        ConnectionStatus::Connecting => ConnStatus::Connecting,
        ConnectionStatus::Open if inbound::entered_world() => {
            crate::runtime::reconnect::displayed(ConnStatus::Live, silent_ms(connection))
        }
        ConnectionStatus::Open => ConnStatus::Connecting,
    }
}

fn silent_ms(connection: &ActiveConnection) -> f64 {
    connection
        .last_frame_age()
        .map_or(0.0, |age| age.as_secs_f64() * 1_000.0)
}

/// Close a live link that stopped delivering frames and report the
/// unexpected disconnect once (the session then reconnects).
pub fn close_if_stalled(reconnecting: bool) {
    let stalled = CONNECTION
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|connection| {
            connection.status() == ConnectionStatus::Open
                && inbound::entered_world()
                && crate::runtime::reconnect::stalled(
                    ConnStatus::Live,
                    silent_ms(connection),
                    reconnecting,
                )
        });
    if stalled {
        eprintln!("[session] no server frames; closing the connection");
        disconnect();
        crate::runtime::inbox::SESSION_INBOX
            .lock()
            .unwrap()
            .push(xlqy_app::SessionEvent::ConnectionInterrupted);
    }
}

pub fn send_bytes(payload: &[u8]) {
    let _ = try_send_bytes(payload);
}

pub fn try_send_bytes(payload: &[u8]) -> Result<(), &'static str> {
    if !crate::runtime::send_gate::admits(payload) {
        return Err("command-outside-its-phase");
    }
    CONNECTION
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("native-socket-not-connected")?
        .send(payload)
}

/// In-game language switch (`C2sSetLocale`); the native build has no
/// catalogue asset stream, so the server re-sends the in-band catalogue.
pub fn send_set_locale(locale: xlqy_core::i18n::Locale) {
    send_bytes(&xlqy_wire::i18n_link::encode_set_locale(locale));
}

pub fn send_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) {
    send_bytes(&xlqy_wire::encode_run(x, y, dest_x, dest_y, speed));
}

pub fn send_move(x: u16, y: u16) {
    send_bytes(&xlqy_wire::encode_move(x, y));
}

pub fn send_use_portal(portal_id: &str) {
    send_bytes(&xlqy_wire::encode_use_portal(portal_id));
}

pub fn send_stand(x: u16, y: u16, direction: u8) {
    send_bytes(&xlqy_wire::encode_stand(x, y, direction, 0, ""));
}

pub fn fetch_map(name: &str) {
    resources::fetch_map(name);
}

pub fn fetch_path(map: &str, start: Vec2, end: Vec2, mounted: bool) {
    resources::fetch_path(map, start, end, mounted);
}

pub fn fetch_remote_path(request: xlqy_core::remote_presentation::ManualPathRequest) {
    resources::fetch_remote_path(request);
}

/// Send one frame that is never answered on a short connection of its own
/// (退出登录 on the login screen, where no game connection is open).
pub(crate) fn send_on_own_connection(frame: Vec<u8>) {
    let Ok(endpoints) = endpoints::configured() else {
        return;
    };
    connection::send_once(endpoints.ws_url.clone(), frame);
}
