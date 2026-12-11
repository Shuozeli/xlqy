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

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use crate::apk_pack::NativeAssetStore;

/// Content hash of the `data/` this library was built against; unset in
/// development builds (any archive is accepted).
pub const EXPECTED_DATA_HASH: Option<&str> = option_env!("XLQY_OFFLINE_DATA_HASH");

const APK_ARCHIVE: &str = "xlqy-offline-data.tgz";
const APK_HASH: &str = "xlqy-offline-data.hash";
const UPDATE_ARCHIVE: &str = "offline-data.tgz";
const UPDATE_HASH: &str = "offline-data.hash";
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

/// One archive the server data can come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveSource {
    /// A stored asset inside the APK.
    Apk(String),
    /// A file of an installed logic update.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub source: ArchiveSource,
    pub hash: String,
}

/// Pick the archive matching `expected` (the running logic version's own
/// archive first, then the APK's). Without an expected hash (development
/// builds) the first archive found is used.
pub fn choose_archive(
    candidates: &[Candidate],
    expected: Option<&str>,
) -> Result<Candidate, String> {
    let Some(expected) = expected else {
        return candidates
            .first()
            .cloned()
            .ok_or_else(|| "安装包里没有单机版数据".to_owned());
    };
    if let Some(found) = candidates.iter().find(|c| c.hash == expected) {
        return Ok(found.clone());
    }
    let have = candidates
        .iter()
        .map(|c| c.hash.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "单机版数据与当前游戏程序的版本不一致（需要 {expected}，现有 {}），请安装最新的完整版安装包。",
        if have.is_empty() { "无" } else { have.as_str() }
    ))
}

fn read_hash(text: Option<String>) -> Option<String> {
    let hash = text?.trim().to_owned();
    (!hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
}

fn candidates(files_dir: &Path, store: &NativeAssetStore, running_seq: u64) -> Vec<Candidate> {
    let mut out = Vec::new();
    if running_seq > 0 {
        let dir = files_dir
            .join("logic")
            .join("versions")
            .join(running_seq.to_string());
        if let Some(hash) = read_hash(std::fs::read_to_string(dir.join(UPDATE_HASH)).ok()) {
            if dir.join(UPDATE_ARCHIVE).is_file() {
                out.push(Candidate {
                    source: ArchiveSource::File(dir.join(UPDATE_ARCHIVE)),
                    hash,
                });
            }
        }
    }
    if let Some(hash) = read_hash(store.read_apk_meta_file(APK_HASH)) {
        out.push(Candidate {
            source: ArchiveSource::Apk(APK_ARCHIVE.to_owned()),
            hash,
        });
    }
    out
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

/// Counts the compressed bytes read, for the progress bar.
#[cfg_attr(not(feature = "offline_server"), allow(dead_code))]
struct Progress<R> {
    inner: R,
    read: u64,
    total: u64,
    generation: u64,
    last_percent: u8,
}

impl<R: std::io::Read> std::io::Read for Progress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        let percent = ((self.read * 100) / self.total.max(1)).min(99) as u8;
        if percent != self.last_percent {
            self.last_percent = percent;
            if !set(self.generation, |state| state.percent = percent) {
                return Err(std::io::Error::other("cancelled"));
            }
        }
        Ok(n)
    }
}

fn open_archive(
    source: &ArchiveSource,
    store: &NativeAssetStore,
) -> Result<(Box<dyn std::io::Read>, u64), String> {
    match source {
        ArchiveSource::Apk(name) => store
            .apk_asset_reader(name)
            .map(|(reader, size)| (Box::new(reader) as Box<dyn std::io::Read>, size))
            .ok_or_else(|| format!("安装包里缺少 {name}（需以不压缩方式打包）")),
        ArchiveSource::File(path) => {
            let file = std::fs::File::open(path).map_err(|e| format!("无法读取单机数据：{e}"))?;
            let size = file.metadata().map(|m| m.len()).unwrap_or(0);
            Ok((Box::new(std::io::BufReader::new(file)), size))
        }
    }
}

#[cfg(feature = "offline_server")]
fn extract(
    generation: u64,
    source: &ArchiveSource,
    store: &NativeAssetStore,
    data: &Path,
) -> Result<(), String> {
    let (reader, size) = open_archive(source, store)?;
    let partial = data.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    let _ = std::fs::remove_dir_all(data);
    std::fs::create_dir_all(&partial).map_err(|e| format!("无法创建单机数据目录：{e}"))?;
    let progress = Progress {
        inner: reader,
        read: 0,
        total: size,
        generation,
        last_percent: 0,
    };
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(
        progress,
    )));
    archive.set_preserve_permissions(false);
    archive.set_preserve_mtime(false);
    archive
        .unpack(&partial)
        .map_err(|e| format!("解压单机数据失败：{e}"))?;
    std::fs::write(partial.join(COMPLETE_MARKER), b"ok")
        .map_err(|e| format!("无法写入单机数据：{e}"))?;
    std::fs::rename(&partial, data).map_err(|e| format!("无法保存单机数据：{e}"))?;
    Ok(())
}

#[cfg(not(feature = "offline_server"))]
fn extract(
    _: u64,
    source: &ArchiveSource,
    store: &NativeAssetStore,
    _: &Path,
) -> Result<(), String> {
    open_archive(source, store).map(|_| ())
}

/// Remove data folders of other versions (and unfinished unpacks).
fn remove_other_data(root: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path != keep && name.to_string_lossy().starts_with("data-") {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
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
        save: root.join("save.sqlite3"),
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

/// The last play mode chosen on the login screen (`files/play-mode.txt`).
pub fn load_play_mode(files_dir: Option<&Path>) -> xlqy_app::PlayMode {
    let text = files_dir
        .and_then(|dir| std::fs::read_to_string(dir.join("play-mode.txt")).ok())
        .unwrap_or_default();
    if text.trim() == xlqy_app::PlayMode::Offline.key() && available() {
        xlqy_app::PlayMode::Offline
    } else {
        xlqy_app::PlayMode::Online
    }
}

pub fn save_play_mode(files_dir: Option<&Path>, mode: xlqy_app::PlayMode) {
    if let Some(dir) = files_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join("play-mode.txt"), mode.key());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apk(hash: &str) -> Candidate {
        Candidate {
            source: ArchiveSource::Apk(APK_ARCHIVE.into()),
            hash: hash.into(),
        }
    }

    fn update(hash: &str) -> Candidate {
        Candidate {
            source: ArchiveSource::File(PathBuf::from("/files/logic/versions/7/offline-data.tgz")),
            hash: hash.into(),
        }
    }

    #[test]
    fn the_archive_matching_the_library_is_chosen() {
        // Arrange
        let found = [update("bbbb"), apk("aaaa")];

        // Act
        let chosen = choose_archive(&found, Some("aaaa"));

        // Assert
        assert_eq!(chosen, Ok(apk("aaaa")));
    }

    #[test]
    fn an_update_archive_wins_when_it_matches() {
        // Arrange
        let found = [update("bbbb"), apk("aaaa")];

        // Act
        let chosen = choose_archive(&found, Some("bbbb"));

        // Assert
        assert_eq!(chosen, Ok(update("bbbb")));
    }

    #[test]
    fn mismatched_data_is_refused_with_a_clear_message() {
        // Arrange
        let found = [apk("aaaa")];

        // Act
        let chosen = choose_archive(&found, Some("cccc"));

        // Assert
        let error = chosen.unwrap_err();
        assert!(error.contains("版本不一致"), "{error}");
        assert!(error.contains("cccc") && error.contains("aaaa"), "{error}");
    }

    #[test]
    fn development_builds_take_the_first_archive() {
        // Arrange
        let found = [apk("aaaa")];

        // Act
        let chosen = choose_archive(&found, None);

        // Assert
        assert_eq!(chosen, Ok(apk("aaaa")));
    }

    #[test]
    fn a_hash_file_must_hold_only_hex_digits() {
        // Arrange
        let texts = [Some("0123abcd\n".to_owned()), Some("../x".to_owned()), None];

        // Act
        let hashes = texts.map(read_hash);

        // Assert
        assert_eq!(hashes, [Some("0123abcd".to_owned()), None, None]);
    }

    #[test]
    fn the_play_mode_round_trips_and_defaults_to_online() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("xlqy-play-mode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        // Act
        let fresh = load_play_mode(Some(&dir));
        save_play_mode(Some(&dir), xlqy_app::PlayMode::Offline);
        let saved = load_play_mode(Some(&dir));

        // Assert
        assert_eq!(fresh, xlqy_app::PlayMode::Online);
        let expected = if available() {
            xlqy_app::PlayMode::Offline
        } else {
            xlqy_app::PlayMode::Online
        };
        assert_eq!(saved, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
