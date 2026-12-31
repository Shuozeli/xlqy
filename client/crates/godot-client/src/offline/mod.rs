//! 单机版 (single-player) on Android (docs/mobile-redesign.md §15): the game
//! server runs inside this library (`xlqy3_server::embedded`, feature
//! `offline_server`) on 127.0.0.1, and the client logs in to it exactly as
//! the desktop shell's offline mode does.
//!
//! The server's `data/` ships in the APK as one gzip tar
//! (`assets/xlqy-offline-data.tgz`, stored) with its content hash next to it
//! (`xlqy-offline-data.hash`). The first offline start unpacks it into
//! `files/offline/data-<hash>/`; older data folders are removed. A logic
//! update carries its own archive (`offline-data.tgz` in the version folder)
//! when its server needs other data. The library knows the hash it was built
//! against (`XLQY_OFFLINE_DATA_HASH`) and refuses to run on any other data.

mod archive;
mod play_mode;

pub use archive::{choose_archive, ArchiveSource, Candidate};
pub use play_mode::{load_play_mode, save_play_mode};

use std::{
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use archive::{candidates, extract, remove_other_data};

use crate::apk_pack::NativeAssetStore;

/// Content hash of the `data/` this library was built against; unset in
/// development builds (any archive is accepted).
pub const EXPECTED_DATA_HASH: Option<&str> = option_env!("XLQY_OFFLINE_DATA_HASH");
const COMPLETE_MARKER: &str = ".complete";

/// Where the offline mode is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    /// Unpacking the server data (first start after an install/update).
    Extracting,
    /// The server loads its data and world.
    Starting,
    Ready,
    Failed,
    /// Saving and stopping.
    Stopping,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Extracting => "extracting",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Stopping => "stopping",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub phase: Phase,
    pub percent: u8,
    pub error: String,
    pub port: u16,
}

struct State {
    phase: Phase,
    percent: u8,
    error: String,
    port: u16,
    /// Bumped by every start and stop: a start thread whose generation is
    /// gone gives up.
    generation: u64,
    #[cfg(feature = "offline_server")]
    server: Option<xlqy3_server::embedded::EmbeddedServer>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        phase: Phase::Off,
        percent: 0,
        error: String::new(),
        port: 0,
        generation: 0,
        #[cfg(feature = "offline_server")]
        server: None,
    })
});

pub fn view() -> View {
    let state = STATE.lock().unwrap();
    View {
        phase: state.phase,
        percent: state.percent,
        error: state.error.clone(),
        port: state.port,
    }
}

static RETRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The app is quitting: no new start (the client still ticks a few frames
/// after its quit request and would start the server again).
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stop for good: save, stop and never start again in this process.
pub fn stop_for_quit(limit: std::time::Duration) {
    QUITTING.store(true, std::sync::atomic::Ordering::Release);
    stop(limit);
}

/// The 重试 button after a failed start (`session_offline_retry`).
pub fn request_retry() {
    RETRY.store(true, std::sync::atomic::Ordering::Release);
}

pub fn take_retry_request() -> bool {
    RETRY.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// Whether this build contains the server.
pub fn available() -> bool {
    cfg!(feature = "offline_server")
}

/// The local game socket once the server is ready.
pub fn ready_port() -> Option<u16> {
    let state = STATE.lock().unwrap();
    (state.phase == Phase::Ready).then_some(state.port)
}

fn set(generation: u64, change: impl FnOnce(&mut State)) -> bool {
    let mut state = STATE.lock().unwrap();
    if state.generation != generation {
        return false;
    }
    change(&mut state);
    true
}

fn fail(generation: u64, error: String) {
    godot::global::godot_warn!("[offline] {error}");
    set(generation, |state| {
        state.phase = Phase::Failed;
        state.error = error;
    });
}

/// Start the offline server in the background (no-op while one starts or
/// runs). `running_seq` is the logic version that booted (0 = the APK's).
pub fn start(files_dir: PathBuf, store: Arc<NativeAssetStore>, running_seq: u64) {
    if QUITTING.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let generation = {
        let mut state = STATE.lock().unwrap();
        if matches!(
            state.phase,
            Phase::Extracting | Phase::Starting | Phase::Ready | Phase::Stopping
        ) {
            return;
        }
        state.generation += 1;
        state.phase = Phase::Extracting;
        state.percent = 0;
        state.error.clear();
        state.port = 0;
        state.generation
    };
    if !available() {
        fail(generation, "此版本不包含单机版".to_owned());
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("xlqy-solo-start".into())
        .spawn(move || {
            if let Err(error) = run_start(generation, &files_dir, &store, running_seq) {
                fail(generation, error);
            }
        });
    if let Err(error) = spawned {
        fail(generation, format!("无法启动单机服务器：{error}"));
    }
}

fn run_start(
    generation: u64,
    files_dir: &Path,
    store: &NativeAssetStore,
    running_seq: u64,
) -> Result<(), String> {
    let root = files_dir.join("offline");
    std::fs::create_dir_all(&root).map_err(|e| format!("无法创建单机目录：{e}"))?;
    let chosen = choose_archive(
        &candidates(files_dir, store, running_seq),
        EXPECTED_DATA_HASH,
    )?;
    let data = root.join(format!("data-{}", chosen.hash));
    if !data.join(COMPLETE_MARKER).is_file() {
        let started = std::time::Instant::now();
        extract(generation, &chosen.source, store, &data)?;
        godot::global::godot_print!(
            "[offline] data {} unpacked in {} ms",
            chosen.hash,
            started.elapsed().as_millis()
        );
    }
    remove_other_data(&root, &data);
    start_server(generation, &root, &data)
}

#[cfg(feature = "offline_server")]
fn start_server(generation: u64, root: &Path, data: &Path) -> Result<(), String> {
    use xlqy3_server::embedded::{EmbeddedOptions, EmbeddedServer, EmbeddedStatus};

    if !set(generation, |state| {
        state.phase = Phase::Starting;
        state.percent = 100;
    }) {
        return Ok(());
    }
    let started = std::time::Instant::now();
    let server = EmbeddedServer::start(EmbeddedOptions {
        data: data.to_path_buf(),
        // 3.0 starts anew; the save of the version before stays as it was.
        save: root.join("save-3.0.sqlite3"),
        log_file: Some(root.join("server.log")),
        worker_threads: 3,
    })
    .map_err(|e| format!("单机服务器启动失败：{e:#}"))?;
    let port = server.port();
    // Keep the handle in the state at once, so a stop during loading
    // shuts this server down.
    {
        let mut state = STATE.lock().unwrap();
        if state.generation != generation {
            drop(state);
            let _ = server.shutdown(std::time::Duration::from_secs(20));
            return Ok(());
        }
        state.server = Some(server);
        state.port = port;
    }
    loop {
        let status = {
            let state = STATE.lock().unwrap();
            if state.generation != generation {
                return Ok(());
            }
            match &state.server {
                Some(server) => server.status(),
                None => return Ok(()),
            }
        };
        match status {
            EmbeddedStatus::Loading => std::thread::sleep(std::time::Duration::from_millis(100)),
            EmbeddedStatus::Ready => {
                godot::global::godot_print!(
                    "[offline] server ready on 127.0.0.1:{port} in {} ms",
                    started.elapsed().as_millis()
                );
                set(generation, |state| state.phase = Phase::Ready);
                return Ok(());
            }
            EmbeddedStatus::Failed(error) => {
                set(generation, |state| state.server = None);
                return Err(format!("单机服务器启动失败：{error}"));
            }
            EmbeddedStatus::Stopped => {
                set(generation, |state| state.server = None);
                return Err("单机服务器意外停止".to_owned());
            }
        }
    }
}

#[cfg(not(feature = "offline_server"))]
fn start_server(_: u64, _: &Path, _: &Path) -> Result<(), String> {
    Err("此版本不包含单机版".to_owned())
}

/// Save every character now (the app goes to the background; the OS may
/// end the process at any time after this). Blocks at most `limit`.
pub fn flush(limit: std::time::Duration) {
    #[cfg(feature = "offline_server")]
    {
        let state = STATE.lock().unwrap();
        if let Some(server) = state
            .server
            .as_ref()
            .filter(|_| state.phase == Phase::Ready)
        {
            let started = std::time::Instant::now();
            match server.flush(limit) {
                Ok(()) => godot::global::godot_print!(
                    "[offline] saved in {} ms",
                    started.elapsed().as_millis()
                ),
                Err(error) => godot::global::godot_warn!("[offline] save failed: {error:#}"),
            }
        }
    }
    #[cfg(not(feature = "offline_server"))]
    let _ = limit;
}

/// Save every character and stop the server. Blocks at most `limit`; the
/// client's socket must already be closed (its disconnect save is part of
/// the stop).
pub fn stop(limit: std::time::Duration) {
    #[cfg(feature = "offline_server")]
    let server = {
        let mut state = STATE.lock().unwrap();
        state.generation += 1;
        state.phase = Phase::Stopping;
        state.server.take()
    };
    #[cfg(feature = "offline_server")]
    if let Some(server) = server {
        let started = std::time::Instant::now();
        match server.shutdown(limit) {
            Ok(()) => godot::global::godot_print!(
                "[offline] stopped and saved in {} ms",
                started.elapsed().as_millis()
            ),
            Err(error) => godot::global::godot_warn!("[offline] stop: {error:#}"),
        }
    }
    #[cfg(not(feature = "offline_server"))]
    let _ = limit;
    let mut state = STATE.lock().unwrap();
    state.generation += 1;
    state.phase = Phase::Off;
    state.percent = 0;
    state.port = 0;
    state.error.clear();
}

#[cfg(test)]
mod tests;
