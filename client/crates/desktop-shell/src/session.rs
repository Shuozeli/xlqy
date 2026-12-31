//! One run of the desktop game: what `desktop/electron/main.js` sets up
//! before the window opens and tears down after it closes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{
    claim_instance, console_capture, free_port, locale_choice, log_directory, play_mode,
    relaunch_args, resolve_content, user_data_directory, Content, Environment, GameServer, InUse,
    Instance, Platform, PlayMode, RotatingLog, ServerSpec, SettingsStore, ShellError,
};

const READY_TIMEOUT: Duration = Duration::from_secs(60);

pub struct ShellSettings {
    /// Arguments without the program name.
    pub args: Vec<String>,
    pub environment: Environment,
    pub cwd: PathBuf,
    /// The packaged files: `bin/server`, and `data/` + `assets/` in an
    /// all-in-one package.
    pub resources: PathBuf,
    /// Data and log directory name (`TRIAL_NAME`, later `XLQY`).
    pub data_name: String,
    pub default_server_url: String,
    pub version: String,
    /// Take over this process's standard output for the log file.
    pub capture_output: bool,
}

/// The bundled server of offline play.
pub struct LocalServer {
    server: GameServer,
    stopping: Arc<Mutex<bool>>,
}

impl LocalServer {
    pub fn port(&self) -> u16 {
        self.server.port()
    }

    pub fn process_id(&self) -> u32 {
        self.server.process_id()
    }

    /// Blocks until the server answers; false when it never will.
    pub fn wait_ready(&self) -> bool {
        self.server.wait_ready(READY_TIMEOUT)
    }
}

pub struct DesktopShell {
    pub mode: PlayMode,
    pub content: Content,
    pub slot: usize,
    /// The launcher's language, when it chose one.
    pub locale: Option<String>,
    pub store: SettingsStore,
    pub log: Arc<RotatingLog>,
    pub local_server: Option<LocalServer>,
    args: Vec<String>,
    /// Locks, freed by [`DesktopShell::stop`] so a restarted game can take
    /// the same slot.
    held: Mutex<Option<(Instance, InUse)>>,
}

impl DesktopShell {
    /// `on_server_exit` runs when the local server ends without being asked.
    pub fn start(
        settings: ShellSettings,
        on_server_exit: impl FnOnce(&str) + Send + 'static,
    ) -> Result<Self, ShellError> {
        let environment = &settings.environment;
        let mode = play_mode(&settings.args, environment, &settings.default_server_url)?;
        let base = user_data_directory(Platform::CURRENT, environment, &settings.data_name)?;
        let own_save = environment.path("XLQY_SAVE_DIR").map(PathBuf::from);
        let instance = claim_instance(&base, mode.is_offline(), own_save.is_some())?;
        let log = Arc::new(RotatingLog::new(
            &log_directory(Platform::CURRENT, environment, &settings.data_name, &base),
            &instance.log_name,
        ));
        if settings.capture_output {
            let echo = environment.is_on("XLQY_LOG_CONSOLE");
            if let Err(error) = console_capture::install(Arc::clone(&log), echo) {
                log.write(&format!("[shell] output stays on the console: {error}"));
            }
        }
        log.write(&format!(
            "[shell] XLQY {} native pid {}; log {}",
            settings.version,
            std::process::id(),
            log.path().display()
        ));
        log.write(&format!(
            "[shell] instance slot {}; user data {}",
            instance.slot,
            instance.user_data.display()
        ));
        Self::open(
            settings,
            mode,
            instance,
            own_save.unwrap_or_else(|| base.join("save")),
            &log,
            on_server_exit,
        )
        .inspect_err(|error| log.write(&format!("[shell] startup failed: {error}")))
    }

    fn open(
        settings: ShellSettings,
        mode: PlayMode,
        instance: Instance,
        save: PathBuf,
        log: &Arc<RotatingLog>,
        on_server_exit: impl FnOnce(&str) + Send + 'static,
    ) -> Result<Self, ShellError> {
        let environment = &settings.environment;
        let in_use_log = Arc::clone(log);
        let in_use = InUse::hold(
            environment.path("XLQY_INUSE_FILE").map(PathBuf::from),
            instance.slot,
            move |line| in_use_log.write(&format!("[shell] {line}")),
        );
        let locale = locale_choice(&settings.args, environment)?;
        let content = resolve_content(
            &settings.args,
            environment,
            &settings.cwd,
            &settings.resources,
        )?;
        log.write(&format!("[shell] content: {}", content.root.display()));
        let local_server = if mode.is_offline() {
            Some(start_server(
                &settings,
                &content,
                save,
                &log,
                on_server_exit,
            )?)
        } else {
            None
        };
        log.write(&match &mode {
            PlayMode::Offline => "[shell] mode: offline (bundled server)".to_owned(),
            PlayMode::Online { ws_url, .. } => format!("[shell] mode: online {ws_url}"),
        });
        Ok(Self {
            mode,
            content,
            slot: instance.slot,
            locale,
            store: SettingsStore::new(&instance.user_data),
            log: Arc::clone(log),
            local_server,
            args: settings.args,
            held: Mutex::new(Some((instance, in_use))),
        })
    }

    /// Save and stop the local server, then free the window's slot. Safe to
    /// call again.
    pub fn stop(&self) {
        let Some(held) = self.held.lock().unwrap().take() else {
            return;
        };
        self.store.finish();
        if let Some(local) = &self.local_server {
            *local.stopping.lock().unwrap() = true;
            self.log
                .write("[shell] quitting: asking the game server to save and stop");
            let status = local.server.stop();
            self.log.write(&format!(
                "[shell] game server stopped ({})",
                status.as_deref().unwrap_or("did not exit")
            ));
        }
        drop(held);
    }

    /// Start the game again in the other mode (the login screen's
    /// 联网版/单机版 switch). Call after [`DesktopShell::stop`].
    pub fn relaunch(&self, offline: bool) -> std::io::Result<()> {
        self.log.write(&format!(
            "[shell] switching to {} mode",
            if offline { "offline" } else { "online" }
        ));
        std::process::Command::new(std::env::current_exe()?)
            .args(relaunch_args(&self.args, offline))
            .spawn()
            .map(drop)
    }
}

fn start_server(
    settings: &ShellSettings,
    content: &Content,
    save: PathBuf,
    log: &Arc<RotatingLog>,
    on_exit: impl FnOnce(&str) + Send + 'static,
) -> Result<LocalServer, ShellError> {
    let failed = |what: &str, error: std::io::Error| ShellError(format!("{what}：{error}"));
    let program = settings
        .environment
        .path("XLQY_SERVER_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let name = if cfg!(windows) {
                "server.exe"
            } else {
                "server"
            };
            settings.resources.join("bin").join(name)
        });
    if !program.is_file() {
        return Err(ShellError(format!(
            "程序文件缺失（server）：{}",
            program.display()
        )));
    }
    let mut directory = std::fs::DirBuilder::new();
    directory.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut directory, 0o700);
    directory
        .create(&save)
        .map_err(|error| failed("无法创建存档目录", error))?;
    let spec = ServerSpec {
        program,
        data: content.data.clone(),
        // 3.0 starts anew; the save of the version before stays as it was.
        save_file: save.join("save-3.0.sqlite3"),
        port: free_port().map_err(|error| failed("没有可用的本机端口", error))?,
    };
    let stopping = Arc::new(Mutex::new(false));
    let (asked, exit_log, line_log) = (Arc::clone(&stopping), Arc::clone(log), Arc::clone(log));
    let server = GameServer::start(
        &spec,
        Arc::new(move |line: &str| line_log.write(&format!("[server] {line}"))),
        move |status| {
            if !*asked.lock().unwrap() {
                exit_log.write(&format!(
                    "[shell] game server exited unexpectedly ({status})"
                ));
                on_exit(status);
            }
        },
    )
    .map_err(|error| failed("游戏服务无法启动", error))?;
    log.write(&format!(
        "[shell] game server pid {} on 127.0.0.1:{}",
        server.process_id(),
        spec.port
    ));
    Ok(LocalServer { server, stopping })
}

#[cfg(all(test, unix))]
#[path = "session_tests.rs"]
mod tests;
