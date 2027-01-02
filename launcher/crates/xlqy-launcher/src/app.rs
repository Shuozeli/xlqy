//! Tauri commands behind the Chinese UI. Long operations run on a worker
//! thread; the page polls `get_state` (phase, bytes, speed, ETA, message).
//! All logic lives in `xlqy-launcher-core` (same code paths as the CLI).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::page_watch::PageAlive;
use serde::Serialize;
use tauri::State;
use tauri_plugin_clipboard_manager::ClipboardExt;
use xlqy_launcher_core::diagnostics::{self, Redactor};
use xlqy_launcher_core::error::{kind_of, zh_message, Kind};
use xlqy_launcher_core::launch::{launch_with, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::progress::{Phase, Progress};
use xlqy_launcher_core::settings::{self, Settings};
use xlqy_launcher_core::transport::DefaultTransport;
use xlqy_launcher_core::paths::InstallPaths;
use xlqy_launcher_core::selfupdate::{self, Applied};
use xlqy_launcher_core::{location, relocate, roots, setup};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Installed launcher.
    Normal,
    /// A downloaded Setup: install the launcher, then hand off.
    Setup,
    /// Started by Setup: install the game right away.
    ContinueInstall,
}

#[derive(Default)]
pub(crate) struct Inner {
    pub(crate) busy: bool,
    message: String,
    error: bool,
    /// The last update check could not reach the server (slow network or
    /// offline): the installed game can still start; 检查更新 becomes 重试.
    offline: bool,
    /// The running job is the update check: 开始游戏 stays usable.
    checking: bool,
    /// 开始游戏 is at work: a quick look at the files, sometimes longer work
    /// on the picture packs. May run beside the update check.
    pub(crate) launching: bool,
    pub(crate) available: Option<(String, u64)>,
    /// A newer launcher was put in place; it runs after a restart.
    launcher_updated: Option<String>,
    /// The server's key set is not signed by this build's roots: nothing can
    /// be installed until the player gets a matching launcher.
    root_mismatch: bool,
    /// Setup mode: the player clicked 安装 (the window waits for that, so
    /// the install location can be chosen first).
    setup_started: bool,
    /// 卸载 finished: the window closes.
    uninstalled: bool,
    /// 从文件安装 ([`crate::files`]).
    pub(crate) files: crate::files::Chosen,
}

pub struct AppState {
    pub settings_path: PathBuf,
    pub mode: Mode,
    pub paths: InstallPaths,
    settings: Mutex<Settings>,
    pub(crate) inner: Mutex<Inner>,
    pub(crate) progress: Arc<Progress>,
    /// The launcher's own update, beside the check of the game.
    pub(crate) update_progress: Arc<Progress>,
    /// Guards the background launcher self-update thread from overlapping runs.
    launcher_updating: AtomicBool,
    launch_progress: Arc<Progress>,
    /// Whether the window's page is there ([`crate::page_watch`]).
    pub page: PageAlive,
}

impl AppState {
    pub fn new(settings_path: PathBuf, mode: Mode, paths: InstallPaths) -> Arc<Self> {
        // A move of the game folder that was cut off (crash, power loss) is
        // finished or undone before the settings are read.
        if let Err(e) = relocate::recover(&settings_path) {
            xlqy_launcher_core::logfile::write(&format!("ui: interrupted move not settled: {e:#}"));
        }
        let settings = settings::load(&settings_path).unwrap_or_default();
        Arc::new(Self {
            settings_path,
            mode,
            paths,
            settings: Mutex::new(settings),
            inner: Mutex::new(Inner {
                message: "就绪。".into(),
                ..Default::default()
            }),
            progress: Arc::new(Progress::default()),
            update_progress: Arc::new(Progress::default()),
            launcher_updating: AtomicBool::new(false),
            launch_progress: Arc::new(Progress::default()),
            page: PageAlive::default(),
        })
    }

    /// The launcher language: the saved choice, else the system language.
    pub fn locale(&self) -> String {
        xlqy_launcher_core::i18n::effective_locale(&self.settings.lock().unwrap()).to_owned()
    }

    /// Everything from the saved settings, the chosen game root included.
    pub(crate) fn config(&self) -> anyhow::Result<Config> {
        let s = self.settings.lock().unwrap().clone();
        Ok(Config::from_settings(&s, roots::embedded_roots()?, roots::LAUNCHER_BUILD_SEQ))
    }

    pub(crate) fn set_message(&self, message: impl Into<String>, error: bool) {
        let mut inner = self.inner.lock().unwrap();
        inner.message = message.into();
        inner.error = error;
    }

    /// Run `job` on a worker thread unless another job is running.
    pub(crate) fn spawn(self: &Arc<Self>, job: impl FnOnce(&Arc<AppState>) -> anyhow::Result<String> + Send + 'static) -> Result<(), String> {
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.busy || inner.launching {
                return Err("正在执行其他操作，请稍候。".into());
            }
            inner.busy = true;
            inner.error = false;
        }
        self.progress.begin();
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let result = job(&me);
            let mut inner = me.inner.lock().unwrap();
            inner.busy = false;
            inner.checking = false;
            match result {
                Ok(msg) => {
                    inner.message = msg;
                    inner.error = false;
                }
                Err(e) => {
                    me.progress.set_phase(Phase::Failed);
                    xlqy_launcher_core::logfile::write(&format!("ui: operation failed: {e:#}"));
                    inner.offline = kind_of(&e) == Kind::Network;
                    inner.root_mismatch |= kind_of(&e) == Kind::RootMismatch;
                    inner.message = zh_message(&e);
                    inner.error = true;
                }
            }
        });
        Ok(())
    }

    /// Run the launcher's own best-effort self-update on a dedicated background
    /// thread so it never holds `inner.busy` / `inner.checking` open after the
    /// game pointer check finishes.
    fn spawn_launcher_update(self: &Arc<Self>, cfg: Config) {
        if self.mode == Mode::Setup || !self.paths.installed_launcher().exists() {
            return;
        }
        if !self.try_claim_launcher_update() {
            return;
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            struct Release<'a>(&'a AtomicBool);
            impl Drop for Release<'_> {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release);
                }
            }
            let _release = Release(&me.launcher_updating);
            launcher_update(&me, &cfg);
        });
    }

    fn try_claim_launcher_update(&self) -> bool {
        self.launcher_updating
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    fn try_begin_launch(&self) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.launching || (inner.busy && !inner.checking) {
            return Err("正在执行其他操作，请稍候。".into());
        }
        inner.launching = true;
        inner.error = false;
        Ok(())
    }

    /// Start-up: finish an interrupted install, then a short update check.
    /// Setup mode waits for the player to pick the install location.
    pub fn startup(self: &Arc<Self>) {
        if self.mode == Mode::Setup {
            return self.look_beside();
        }
        if let Ok(cfg) = self.config() {
            let _ = xlqy_launcher_core::recovery::recover(&cfg.layout());
        }
        let files = crate::files::from_arguments();
        if self.mode == Mode::ContinueInstall && !files.is_empty() {
            let _ = self.install_from(files);
        } else if self.mode == Mode::ContinueInstall {
            let _ = self.spawn(install_job);
        } else {
            let _ = self.spawn(check_job);
        }
    }
}

/// Setup mode: install the launcher for this user, start it, exit.
///
/// A full bundle (完整版) carries an offline payload: the launcher and the
/// game are then installed from it by this window (no download), and the
/// installed launcher starts normally afterwards (its usual update check
/// fetches only what changed since the bundle). If the game install from
/// the payload fails, the installed launcher takes over as without one.
fn setup_job(me: &Arc<AppState>) -> anyhow::Result<String> {
    me.set_message("正在安装启动器……", false);
    let chosen = me.settings.lock().unwrap().install_dir.clone();
    let mut cfg = me.config()?;
    let payload = setup::setup_payload(&me.paths, None, false).unwrap_or(None);
    if let Some(p) = &payload {
        setup::use_payload(&mut cfg, p, false);
    }
    let files = me.file_arguments();
    // With files to install from, the player may be without a network.
    let own = std::env::current_exe().ok().filter(|_| !files.is_empty()).and_then(|exe| selfupdate::own_program(&exe));
    let r = setup::run_setup_from(&me.paths, &cfg, Some(&chosen), own.as_deref(), &DefaultTransport::new(), &me.progress)?;
    let mut next = vec!["--continue-install".to_string()];
    next.extend(files);
    if payload.is_some() {
        me.set_message("正在从完整版安装包安装游戏（无需下载）……", false);
        match setup::install_game_from_payload(&me.paths, &cfg, &DefaultTransport::new(), &me.progress) {
            Ok(_) => next.clear(),
            Err(e) => xlqy_launcher_core::logfile::write(&format!(
                "ui: game install from the offline payload failed, handing off: {e:#}"
            )),
        }
    }
    selfupdate::relaunch(&me.paths, &next)?;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        std::process::exit(0);
    });
    Ok(format!("启动器 {} 已安装，正在打开……", r.launcher.version))
}

/// Stage and swap in a newer launcher (best effort; never blocks the game).
fn launcher_update(me: &Arc<AppState>, cfg: &Config) {
    if me.mode == Mode::Setup || !me.paths.installed_launcher().exists() {
        return;
    }
    let lcfg = selfupdate::launcher_config(&me.paths, cfg);
    // Own progress: the window keeps showing the game check's state.
    me.update_progress.begin();
    let result = selfupdate::stage(&lcfg, &DefaultTransport::new(), &me.update_progress)
        .and_then(|st| selfupdate::apply(&me.paths, &st, roots::LAUNCHER_BUILD_SEQ).map(|a| (st, a)));
    let log = Layout::new(me.paths.launcher_root());
    match result {
        Ok((st, Applied::Swapped { .. })) => {
            me.inner.lock().unwrap().launcher_updated = Some(st.version);
        }
        Ok(_) => {}
        Err(e) => log.log(&format!("launcher update skipped: {e:#}")),
    }
}

/// Update check (start-up and 检查更新 / 重试). Only `keys.xsg` and the
/// channel pointer are fetched (two small files, retried with backoff on a
/// slow link); the manifest is downloaded by the update itself. While it
/// runs, 开始游戏 still starts the installed version.
fn check_job(me: &Arc<AppState>) -> anyhow::Result<String> {
    me.inner.lock().unwrap().checking = true;
    let cfg = me.config()?;
    let result = ops::check_pointer(&cfg, &DefaultTransport::new(), &me.progress);
    let installed = ops::status(&cfg.layout())?.current;
    match result {
        Ok(c) => {
            let entry = &c.pointer.entry;
            let expired = if c.pointer.expired { "（无法确认是否为最新版本）" } else { "" };
            let msg = match (installed, c.update_available) {
                (None, _) => format!("可以安装 {}。{expired}", entry.version),
                (Some(_), true) => format!("发现新版本 {}，点击“开始游戏”前可先更新。{expired}", entry.version),
                (Some(i), false) => format!("已是最新版本 {}。{expired}", i.version),
            };
            {
                let mut inner = me.inner.lock().unwrap();
                inner.offline = false;
                inner.available = Some((entry.version.clone(), entry.build_seq));
                inner.message = msg.clone();
            }
            // Game check is done: run the launcher's own best-effort update on
            // its own thread so `inner.busy` / `inner.checking` clear at once.
            me.spawn_launcher_update(cfg);
            Ok(msg)
        }
        Err(e) if kind_of(&e) == Kind::Network && installed.is_some() => {
            xlqy_launcher_core::logfile::write(&format!("ui: update check failed: {e:#}"));
            me.inner.lock().unwrap().offline = true;
            Ok("网络较慢或无法连接下载服务器，这次没能检查更新。可以直接开始游戏，或点击“重试”。".into())
        }
        Err(e) => {
            if kind_of(&e) == Kind::Network {
                me.inner.lock().unwrap().offline = true;
            }
            Err(e)
        }
    }
}

#[derive(Serialize)]
pub struct UiState {
    mode: Mode,
    launcher_updated: Option<String>,
    root_mismatch: bool,
    install_dir: String,
    /// The install location already holds the game (Setup over an install:
    /// the location stays; moving is done in the launcher).
    install_dir_installed: bool,
    /// The default install location (shown by Setup until one is chosen).
    default_install_dir: String,
    setup_started: bool,
    uninstalled: bool,
    channel: String,
    /// The player's choice; `None` follows the system language.
    locale: Option<String>,
    installed_version: Option<String>,
    installed_seq: Option<u64>,
    available_version: Option<String>,
    /// 从文件安装: MB that no file has, while the player is asked about them.
    files_missing: Option<String>,
    update_available: bool,
    running: bool,
    busy: bool,
    /// The running job is the update check (开始游戏 stays enabled).
    checking: bool,
    offline: bool,
    error: bool,
    message: String,
    phase: String,
    phase_zh: String,
    done_bytes: u64,
    total_bytes: u64,
    speed_bps: f64,
    eta_secs: Option<u64>,
    /// Network attempts retried in the running job (网络较慢，正在重试).
    retries: u64,
    /// The launcher log (home directory shown as `~` / `%USERPROFILE%`),
    /// shown with errors so a player can find it (查看日志).
    log_file: String,
}

#[tauri::command]
pub fn get_state(st: State<'_, Arc<AppState>>) -> UiState {
    if st.page.seen() {
        xlqy_launcher_core::logfile::write("ui: the page is there");
    }
    let settings = st.settings.lock().unwrap().clone();
    let local = ops::status(&Layout::new(&settings.install_dir)).unwrap_or_default();
    let inner = st.inner.lock().unwrap();
    let snap = if inner.launching { &st.launch_progress } else { &st.progress }.snapshot();
    // Bytes are counted only when a start needs more than the quick look.
    let preparing = inner.launching && snap.total_bytes > 0;
    let available_seq = inner.available.as_ref().map(|a| a.1);
    let update_available = available_seq.is_some() && available_seq != local.current.as_ref().map(|c| c.build_seq);
    let running = !local.running.is_empty();
    let quiet = !(inner.busy || inner.launching || inner.error || inner.offline);
    let waiting = (update_available && running && quiet).then(|| inner.available.as_ref().map(|a| update_waits(&a.0))).flatten();
    UiState {
        mode: st.mode,
        launcher_updated: inner.launcher_updated.clone(),
        root_mismatch: inner.root_mismatch,
        install_dir: settings.install_dir.display().to_string(),
        install_dir_installed: location::is_game_root(&settings.install_dir),
        default_install_dir: settings::default_install_dir().display().to_string(),
        setup_started: inner.setup_started,
        uninstalled: inner.uninstalled,
        channel: settings.channel,
        locale: settings.locale,
        installed_version: local.current.as_ref().map(|c| c.version.clone()),
        installed_seq: local.current.as_ref().map(|c| c.build_seq),
        files_missing: inner.files.question(),
        available_version: inner.available.as_ref().map(|a| a.0.clone()),
        update_available,
        running,
        busy: inner.busy || inner.launching,
        checking: inner.busy && inner.checking && !inner.launching,
        offline: inner.offline,
        error: inner.error,
        message: if preparing { PREPARING.into() } else { waiting.unwrap_or_else(|| inner.message.clone()) },
        phase: snap.phase.as_str().into(),
        phase_zh: snap.phase.zh().into(),
        done_bytes: snap.done_bytes,
        total_bytes: snap.total_bytes,
        speed_bps: snap.speed_bps,
        eta_secs: snap.eta_secs,
        retries: snap.retries,
        log_file: Redactor::for_user().redact(&xlqy_launcher_core::logfile::log_file().display().to_string()),
    }
}

/// Instead of the last message while an update waits for the game windows.
fn update_waits(version: &str) -> String {
    format!(
        "有新版本 {version}，但是游戏还开着，所以还没有更新。\n关掉所有游戏窗口，再点“更新并开始”。找不到开着的窗口，就重启电脑。\n现在点“开始游戏”，打开的还是旧版本。"
    )
}

// ---- 查看日志 / 复制日志 ----

#[derive(Serialize)]
pub struct DiagLine {
    level: &'static str,
    text: String,
}

#[derive(Serialize)]
pub struct DiagSection {
    title: String,
    lines: Vec<DiagLine>,
}

/// The 查看日志 panel: redacted header and log tails, plus the exact text
/// 复制日志 copies (the page falls back to it if the native clipboard fails).
#[derive(Serialize)]
pub struct DiagView {
    header: String,
    sections: Vec<DiagSection>,
    text: String,
}

impl AppState {
    /// Diagnostic report for the current settings (works offline, before
    /// any install, and while a job runs).
    fn diagnostics(&self, launcher_version: String) -> diagnostics::Report {
        let s = self.settings.lock().unwrap().clone();
        let last_error = {
            let inner = self.inner.lock().unwrap();
            inner.error.then(|| inner.message.clone())
        };
        let info = diagnostics::collect(&s, launcher_version, last_error);
        diagnostics::build(&info, &Redactor::for_user())
    }
}

#[tauri::command]
pub fn get_diagnostics(app: tauri::AppHandle, st: State<'_, Arc<AppState>>) -> DiagView {
    let report = st.diagnostics(app.package_info().version.to_string());
    DiagView {
        text: report.text(),
        header: report.header,
        sections: report
            .sections
            .into_iter()
            .map(|(title, lines)| DiagSection {
                title,
                lines: lines.into_iter().map(|l| DiagLine { level: l.level.as_str(), text: l.text }).collect(),
            })
            .collect(),
    }
}

/// 复制日志: header + log tails to the clipboard as plain text.
#[tauri::command]
pub fn copy_logs(app: tauri::AppHandle, st: State<'_, Arc<AppState>>) -> Result<String, String> {
    let text = st.diagnostics(app.package_info().version.to_string()).text();
    match app.clipboard().write_text(text.clone()) {
        Ok(()) => {
            xlqy_launcher_core::logfile::write(&format!("ui: logs copied ({} bytes)", text.len()));
            Ok("日志已复制到剪贴板，可以直接粘贴到 QQ 群或发给客服。".into())
        }
        Err(e) => {
            xlqy_launcher_core::logfile::write(&format!("ui: clipboard write failed: {e}"));
            Err(e.to_string())
        }
    }
}

/// 打开日志文件夹 (Explorer / Finder).
#[tauri::command]
pub fn open_log_folder() -> Result<(), String> {
    diagnostics::open_folder(&xlqy_launcher_core::logfile::log_dir())
        .map_err(|e| format!("无法打开日志文件夹：{e:#}"))
}

// ---- 安装位置 / 移动游戏目录 / 卸载 ----

/// 更改…: the native folder picker. Returns the game root for the picked
/// folder (its `XLQY` subfolder when it holds other files), or `None` when
/// the player closed the picker.
#[tauri::command]
pub async fn pick_folder(
    app: tauri::AppHandle,
    st: State<'_, Arc<AppState>>,
    start: Option<String>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let title = xlqy_launcher_core::i18n::t(&st.locale(), "选择游戏安装位置").to_owned();
    let mut dialog = app.dialog().file().set_title(title);
    // Start in the nearest existing folder of the current choice.
    if let Some(mut dir) = start.map(PathBuf::from) {
        while !dir.is_dir() {
            match dir.parent() {
                Some(p) => dir = p.to_path_buf(),
                None => break,
            }
        }
        if dir.is_dir() {
            dialog = dialog.set_directory(dir);
        }
    }
    let Some(picked) = dialog.blocking_pick_folder() else {
        return Ok(None);
    };
    let picked = picked.into_path().map_err(|e| format!("无法读取所选文件夹：{e}"))?;
    Ok(Some(location::resolve_choice(&picked).display().to_string()))
}

/// Would `path` work as the game root of a first install? `Ok` carries a
/// short note (free space), `Err` the Chinese reason.
#[tauri::command]
pub fn check_install_dir(st: State<'_, Arc<AppState>>, path: String) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    location::check_first_install(&dir, st.paths.launcher_owned(), &location::RealDisk).map_err(|p| p.to_string())?;
    Ok(match xlqy_launcher_core::fsutil::free_space(&dir) {
        Some(free) => {
            let gb = format!("{:.1}", free as f64 / 1073741824.0);
            format!("可以安装到这里（剩余 {} GB）。", gb)
        }
        None => "可以安装到这里。".into(),
    })
}

/// Setup mode 安装: save the chosen location (checked again by setup),
/// then install the launcher and hand off.
#[tauri::command]
pub fn start_setup(st: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    if st.mode != Mode::Setup {
        return Err("只有安装程序可以选择首次安装位置。".into());
    }
    let dir = PathBuf::from(path.trim());
    location::check_first_install(&dir, st.paths.launcher_owned(), &location::RealDisk).map_err(|p| p.to_string())?;
    setup::setup_install_dir(&st.paths, Some(&dir)).map_err(|e| setup_error(&e))?;
    st.settings.lock().unwrap().install_dir = dir;
    st.inner.lock().unwrap().setup_started = true;
    st.spawn(setup_job)
}

/// A location problem is shown as is; anything else with its kind.
fn setup_error(e: &anyhow::Error) -> String {
    match e.downcast_ref::<xlqy_launcher_core::error::Failure>() {
        Some(f) if f.kind == Kind::Config || f.kind == Kind::DiskFull || f.kind == Kind::Permission => f.detail.clone(),
        _ => zh_message(e),
    }
}

/// 移动游戏目录: move the installed game to `path` (from [`pick_folder`]).
/// Refused while the game runs or another job runs; 取消 undoes it.
#[tauri::command]
pub fn move_game_dir(st: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    let to = PathBuf::from(path.trim());
    if !to.is_absolute() {
        return Err(location::Problem::NotAbsolute.to_string());
    }
    st.spawn(move |me| {
        me.set_message("正在移动游戏目录……", false);
        let req = relocate::Request {
            settings_file: &me.settings_path,
            to: to.clone(),
            launcher_owned: me.paths.launcher_owned(),
            threads: ops::default_threads(),
        };
        let result = relocate::move_game(&req, &location::RealDisk, &relocate::RealVolumes, &me.progress, &relocate::NoHooks);
        // The settings on disk are the truth (moved, undone or unchanged).
        if let Ok(s) = settings::load(&me.settings_path) {
            me.settings.lock().unwrap().install_dir = s.install_dir;
        }
        match result {
            Ok(moved) => Ok(format!("游戏目录已移动到 {}。", moved.to.display())),
            Err(e) if kind_of(&e) == Kind::Cancelled => Ok("已取消移动，游戏仍在原来的位置。".into()),
            Err(e) => Err(e),
        }
    })
}

/// 卸载 from the launcher: everything but the saves, unless `delete_saves`.
/// The window closes afterwards.
#[tauri::command]
pub fn uninstall_game(app: tauri::AppHandle, st: State<'_, Arc<AppState>>, delete_saves: bool) -> Result<String, String> {
    if st.inner.lock().unwrap().busy {
        return Err("正在执行其他操作，请稍候。".into());
    }
    let opts = setup::UninstallOptions { delete_saves };
    match setup::uninstall(&st.paths, &opts) {
        Ok(r) => {
            xlqy_launcher_core::logfile::write(&format!("ui: uninstalled ({} removed, saves deleted: {delete_saves})", r.removed.len()));
            st.inner.lock().unwrap().uninstalled = true;
            let msg = if delete_saves { "仙侣奇缘2 已卸载，存档也已删除。" } else { "仙侣奇缘2 已卸载。存档仍保留在本机。" };
            st.set_message(msg, false);
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(4));
                app.exit(0);
            });
            Ok(msg.into())
        }
        Err(e) => {
            xlqy_launcher_core::logfile::write(&format!("ui: uninstall failed: {e:#}"));
            Err(format!("卸载失败：{}", zh_message(&e)))
        }
    }
}

/// 界面语言 / Language: saved and passed to the game as `--locale=<code>`
/// (until then the game follows its own choice or the system language).
#[tauri::command]
pub fn set_locale(
    window: tauri::WebviewWindow,
    st: State<'_, Arc<AppState>>,
    locale: String,
) -> Result<(), String> {
    settings::validate_locale(&locale).map_err(|_| "不支持的界面语言。".to_string())?;
    {
        let mut s = st.settings.lock().unwrap();
        s.locale = Some(locale.clone());
        settings::save(&st.settings_path, &s).map_err(|e| format!("无法保存设置：{e:#}"))?;
    }
    // A title that cannot be set is cosmetic, not a failed setting.
    let _ = window.set_title(window_title(st.mode, &locale));
    Ok(())
}

/// The native window title in `locale` (the page's `document.title` does
/// not reach the window).
pub fn window_title(mode: Mode, locale: &str) -> &'static str {
    let source = if mode == Mode::Setup { "仙侣奇缘2 安装程序" } else { "仙侣奇缘2 启动器" };
    xlqy_launcher_core::i18n::t(locale, source)
}

#[tauri::command]
pub fn check_update(st: State<'_, Arc<AppState>>) -> Result<(), String> {
    st.spawn(check_job)
}

fn install_job(me: &Arc<AppState>) -> anyhow::Result<String> {
    let cfg = me.config()?;
    let (release, r) = ops::update(&cfg, &DefaultTransport::new(), &me.progress)?;
    {
        let mut inner = me.inner.lock().unwrap();
        inner.available = Some((release.manifest.version.clone(), r.to));
        inner.offline = false;
    }
    Ok(if r.up_to_date {
        format!("已是最新版本 {}。", release.manifest.version)
    } else {
        format!("安装完成：{}（下载 {:.1} MB）。", release.manifest.version, r.bytes_fetched as f64 / 1048576.0)
    })
}

#[tauri::command]
pub fn install_or_update(st: State<'_, Arc<AppState>>) -> Result<(), String> {
    st.spawn(install_job)
}

/// 立即重启: start the swapped-in launcher and exit this one.
#[tauri::command]
pub fn restart_launcher(app: tauri::AppHandle, st: State<'_, Arc<AppState>>) -> Result<(), String> {
    selfupdate::relaunch(&st.paths, &["--post-update".to_string()]).map_err(|e| zh_message(&e))?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn verify_repair(st: State<'_, Arc<AppState>>) -> Result<(), String> {
    st.spawn(|me| {
        let cfg = me.config()?;
        let r = ops::verify(&cfg, Some(&DefaultTransport::new()), &me.progress)?;
        Ok(if r.bad.is_empty() {
            format!("校验完成：{} 个文件全部完好。", r.entries)
        } else {
            format!("已修复 {} 个损坏或缺失的文件。", r.repaired)
        })
    })
}

/// Shown while all files are checked or picture packs made again before a start.
const PREPARING: &str = "正在检查游戏文件，完成后自动开始游戏。点“取消”可以跳过。";

/// Off the window's own thread, so that the window goes on showing progress.
#[tauri::command(async)]
pub fn launch_game(st: State<'_, Arc<AppState>>) -> Result<String, String> {
    st.try_begin_launch()?;
    st.launch_progress.begin();
    let result = start_game(&st);
    st.inner.lock().unwrap().launching = false;
    result
}

fn start_game(st: &AppState) -> Result<String, String> {
    let (dir, locale) = {
        let settings = st.settings.lock().unwrap();
        (settings.install_dir.clone(), settings.locale.clone())
    };
    let options = LaunchOptions {
        extra_args: locale.map(|code| format!("--locale={code}")).into_iter().collect(),
        ..LaunchOptions::default()
    };
    match launch_with(&Layout::new(dir), &options, &st.launch_progress) {
        Ok(l) => {
            let msg = format!("游戏已启动（版本 {}）。", l.version);
            st.set_message(msg.clone(), false);
            Ok(msg)
        }
        Err(e) => Err(zh_message(&e)),
    }
}

#[tauri::command]
pub fn cancel(st: State<'_, Arc<AppState>>) {
    let launching = st.inner.lock().unwrap().launching;
    let progress = if launching { &st.launch_progress } else { &st.progress };
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_title_follows_the_launcher_language() {
        // Arrange
        let modes = [Mode::Setup, Mode::Normal];

        // Act
        let english: Vec<&str> = modes.iter().map(|&mode| window_title(mode, "en")).collect();
        let chinese: Vec<&str> = modes.iter().map(|&mode| window_title(mode, "zh")).collect();

        // Assert
        assert_eq!(english, ["Xian Lv Qi Yuan 2 Setup", "Xian Lv Qi Yuan 2 Launcher"]);
        assert_eq!(chinese, ["仙侣奇缘2 安装程序", "仙侣奇缘2 启动器"]);
    }

    fn test_state() -> Arc<AppState> {
        let root = std::env::temp_dir().join("xlqy-launcher-app-unit-test");
        AppState::new(root.join("settings.json"), Mode::Normal, InstallPaths::under(&root))
    }

    #[test]
    fn launch_is_refused_while_install_or_update_job_is_running() {
        let st = test_state();
        {
            let mut inner = st.inner.lock().unwrap();
            inner.busy = true;
            inner.checking = false;
        }
        assert!(st.try_begin_launch().is_err());
        assert!(!st.inner.lock().unwrap().launching);

        // A pointer check on a slow link still permits starting an installed game.
        st.inner.lock().unwrap().checking = true;
        assert!(st.try_begin_launch().is_ok());
        assert!(st.inner.lock().unwrap().launching);

        // A second concurrent launch attempt is refused.
        assert!(st.try_begin_launch().is_err());
    }

    #[test]
    fn launcher_update_claim_blocks_overlapping_runs() {
        let st = test_state();
        assert!(st.try_claim_launcher_update());
        assert!(!st.try_claim_launcher_update());
        st.launcher_updating.store(false, Ordering::Release);
        assert!(st.try_claim_launcher_update());
    }
}
